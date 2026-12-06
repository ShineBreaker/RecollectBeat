//! Scene-to-instance projection for the wgpu renderer.
//!
//! The renderer owns GPU resources and frame submission. This module owns the temporary indexes
//! needed to turn one playback scene into ordered draw instances, so scene interpretation does not
//! become renderer state.

use std::collections::HashMap;

use rbviewer_core::Scene;

use super::notes::{note_position, push_chain_links, push_note};
use super::primitives::{push_rect, push_rotated_rect};
use super::{Instance, Skin, VisualStyle};

pub(super) struct SceneInstanceBuilder {
    chain_positions: HashMap<u32, ((f32, f32), bool, bool)>,
    simultaneous_groups: HashMap<(u8, bool, i32), u32>,
}

impl SceneInstanceBuilder {
    pub(super) fn new() -> Self {
        Self {
            chain_positions: HashMap::new(),
            simultaneous_groups: HashMap::new(),
        }
    }

    pub(super) fn push_scene_instances(
        &mut self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        surface_srgb: bool,
        skin: Option<&Skin>,
        style: VisualStyle,
    ) {
        self.chain_positions.clear();
        self.chain_positions.extend(
            scene
                .notes
                .iter()
                .map(|note| (note.index, (note_position(note), note.local, note.top))),
        );
        if style.lane_guide {
            push_lane_guides(out, scene, surface_srgb);
        }
        push_chain_links(out, scene, surface_srgb, skin, &self.chain_positions);

        self.simultaneous_groups.clear();
        for note in &scene.notes {
            // Grouped by screen half, not the local flag: in dual play every object is local,
            // so `local` would merge both halves into one group and ring every simultaneous
            // pair across the whole field. `route_side` matches the inverted local flag exactly
            // in single play, keeping that behaviour unchanged.
            *self
                .simultaneous_groups
                .entry((note.route_side, note.top, scene.frame + note.c0))
                .or_insert(0) += 1;
        }
        // Connecting beams of the simultaneous-press effect: a project extension the original
        // does not have (user-verified), so it is opt-in with a configurable colour. Beam
        // segments link group members in x order at their current positions.
        let mut groups: HashMap<(u8, bool, i32), Vec<(f32, f32)>> = HashMap::new();
        for note in &scene.notes {
            let key = (note.route_side, note.top, scene.frame + note.c0);
            if self.simultaneous_groups.get(&key).copied().unwrap_or(0) > 1 {
                groups.entry(key).or_default().push(note_position(note));
            }
        }
        if let Some(beam_rgb) = style.beam_color {
            for positions in groups.values_mut() {
                positions
                    .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                for pair in positions.windows(2) {
                    let (x0, y0) = pair[0];
                    let (x1, y1) = pair[1];
                    push_beam(out, x0, y0, x1, y1, beam_rgb, surface_srgb);
                }
            }
        }
        for note in &scene.notes {
            let simultaneous = self
                .simultaneous_groups
                .get(&(note.route_side, note.top, scene.frame + note.c0))
                .copied()
                .unwrap_or(0)
                > 1;
            push_note(
                out,
                note,
                surface_srgb,
                skin,
                style.object_scale,
                simultaneous.then_some(style.multi_fx),
            );
        }
    }
}

/// Lane-guide beams (TOP オブジェクトアシスト): a soft green pillar announcing a judgement
/// point one beat before its object arrives, fading out over the beat after it passes (the
/// timing was measured on the original by the user). Only top objects announce guides; the
/// bottom fade toward the judgement line is a hand-authored stripe approximation.
///
/// Screen-y sign pointing from the judgement line toward the judgement-point ring of a half:
/// the lower half's ring is up (-1), the upper half's is down (+1).
fn toward_sign(lower: bool) -> f32 {
    if lower {
        -1.0
    } else {
        1.0
    }
}

fn push_lane_guides(out: &mut Vec<Instance>, scene: &Scene, surface_srgb: bool) {
    // Keyed by screen half, not by the local flag: in dual play every object is local and the
    // guides must still split by the half the object actually flies in (`route_side` matches
    // the inverted local flag exactly in single play, so the two keyings are identical there).
    //
    // Timeline anchored at the arrival frame (c0 = 0), measured on the original by the user:
    // the pillar pops in exactly one beat before arrival at full alpha and fades out linearly
    // over the beat after the object passes — it never rides the whole flight. Objects that
    // are still mid-approach more than a beat out contribute nothing; already-passed objects
    // keep driving the fade-out tail. Because scene actors linger briefly after the line, the
    // passed note remains in `scene.notes` for most of its fade-out window; once it drops out
    // the alpha would be zero anyway at -beat.
    let beat_frames = (3600.0 / scene.bpm.max(1.0)).ceil() as i32;
    let mut lanes: HashMap<(u8, i32), Vec<i32>> = HashMap::new();
    for note in &scene.notes {
        if !note.top || note.target_x < 0 {
            continue;
        }
        lanes
            .entry((note.route_side, note.target_x))
            .or_default()
            .push(note.c0);
    }
    for ((half, ring_x), c0s) in &lanes {
        // Envelope from the nearest relevant c0: the closest upcoming (or just passed) object.
        // c0 positive = still approaching; negative = passed. Inside one beat before arrival
        // the alpha is full; after the line it falls linearly to zero at -beat.
        let Some(&c0) = c0s.iter().min_by_key(|&&c| {
            if c >= 0 {
                c // upcoming: nearest first
            } else {
                -c + beat_frames * 2 // passed objects sort after all upcoming ones
            }
        }) else {
            continue;
        };
        let alpha_env = if c0 > beat_frames {
            continue; // more than a beat out: nothing to announce yet
        } else if c0 >= 0 {
            // Fade in over the first third of the pre-beat window instead of popping in.
            let since_appearance = (beat_frames - c0) as f32;
            let ramp = (beat_frames as f32 / 3.0).max(4.0);
            (since_appearance / ramp).min(1.0)
        } else {
            (1.0 + c0 as f32 / beat_frames as f32).max(0.0)
        };
        if alpha_env <= 0.01 {
            continue;
        }
        let lower = *half == 1;
        let line = if lower {
            scene.geo.line_local as f32
        } else {
            scene.geo.line_opponent as f32
        };
        // The beam runs from the judgement line to the nearer auxiliary line of the same half.
        let aux = if lower {
            scene.geo.aux_local as f32
        } else {
            scene.geo.aux_opponent as f32
        };
        let height = (line - aux).abs();
        if height < 4.0 {
            continue;
        }
        let x = *ring_x as f32;
        // Original TOP-object-assist style (measured on a user capture): a wide translucent
        // green pillar reaching the judgement-point ring, a solid green up/down chevron near
        // the judgement line, and a second smaller chevron below it. The green is the arcade's
        // own — guides do not follow the side palette.
        let green_soft = [0.25, 0.85, 0.25, 0.22 * alpha_env];
        let green_solid = [0.30, 0.95, 0.20, 0.85];
        // Pillar: soft fill that fades out toward the judgement line (the tail the object
        // flies away from), approximated with six slices of decreasing alpha since the
        // pipeline only draws flat quads; bright edge lines full-height.
        const SLICES: usize = 6;
        let slice_h = height / SLICES as f32;
        for i in 0..SLICES {
            // Slice 0 sits at the judgement-line end (transparent), the last at the ring end.
            let frac = i as f32 / (SLICES - 1) as f32;
            let slice_alpha = green_soft[3] * (0.15 + 0.85 * frac * frac);
            let center = line + toward_sign(lower) * slice_h * (i as f32 + 0.5);
            push_rect(
                out,
                x,
                center,
                64.0,
                slice_h + 1.0,
                0.0,
                [green_soft[0], green_soft[1], green_soft[2], slice_alpha],
                surface_srgb,
            );
        }
        for edge in [-32.0f32, 32.0] {
            push_rect(
                out,
                x + edge,
                (line + aux) / 2.0,
                2.0,
                height,
                0.0,
                [0.45, 1.0, 0.45, 0.35 * alpha_env],
                surface_srgb,
            );
        }
        // Chevrons pointing toward the ring — the direction the note flies (up on the lower
        // half, down on the upper half). Each caret is two rotated bars from the tip down-out
        // to the arm ends; the caret is mirror-symmetric, so the rotation sign convention does
        // not affect its shape. `toward_ring` is the screen-y sign of the ring direction.
        let toward_ring = if lower { -1.0f32 } else { 1.0 };
        // Chevrons climb the pillar toward the judgement-point ring instead of hugging the
        // line: the big one a quarter of the way up, the small one past the middle. The arms
        // spread wider than they drop so the tip reads sharp.
        for (size, frac, alpha) in [(56.0f32, 0.26f32, 0.9), (38.0, 0.56, 0.65)] {
            let cy = line + toward_ring * height * frac;
            let tip_y = cy + toward_ring * size * 0.36;
            let base_y = cy - toward_ring * size * 0.24;
            for sign in [-1.0f32, 1.0] {
                let x0 = x;
                let y0 = tip_y;
                let x1 = x + sign * size * 0.62;
                let y1 = base_y;
                let cx = (x0 + x1) * 0.5;
                let ccy = (y0 + y1) * 0.5;
                let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                let rot = (x1 - x0).atan2(y1 - y0);
                push_rotated_rect(
                    out,
                    cx,
                    ccy,
                    size * 0.20,
                    len,
                    size * 0.10,
                    [
                        green_solid[0],
                        green_solid[1],
                        green_solid[2],
                        green_solid[3] * alpha * alpha_env,
                    ],
                    surface_srgb,
                    rot,
                );
            }
        }
    }
}

/// One segment of the simultaneous-press connecting beam: a hot pink core over a wider soft
/// glow, both rotated rects between the two object centres. Colours are a self-drawn
/// approximation of the arcade's pink beam (the exact glow curve is not sampled).
fn push_beam(
    out: &mut Vec<Instance>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rgb: [f32; 3],
    surface_srgb: bool,
) {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
    if len < 1.0 {
        return;
    }
    let rot = (x1 - x0).atan2(y1 - y0);
    push_rotated_rect(
        out,
        cx,
        cy,
        7.0,
        len,
        3.5,
        [rgb[0], rgb[1], rgb[2], 0.35],
        surface_srgb,
        rot,
    );
    push_rotated_rect(
        out,
        cx,
        cy,
        2.6,
        len,
        1.3,
        [
            (rgb[0] + 0.35).min(1.0),
            (rgb[1] + 0.30).min(1.0),
            (rgb[2] + 0.30).min(1.0),
            0.85,
        ],
        surface_srgb,
        rot,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbviewer_core::scene::{Scene, SceneGeo};
    use rbviewer_core::SceneNote;

    fn scene_note(top: bool, target_x: i32, c0: i32) -> SceneNote {
        SceneNote {
            index: 0,
            kind: 0,
            isset: 0,
            top,
            local: true,
            route_side: 1,
            red: true,
            x: target_x as f32,
            y: 700.0,
            target_x,
            c0,
            counter: 0,
            waiting: false,
            head_done: false,
            source: -1,
            chain_next: -1,
            gold: false,
            head_kind: rbviewer_core::scene::Kind::Tap,
            age: 0,
            collection_head: None,
            collection_points: Vec::new(),
            slide_variant: -1,
            simultaneous_ring: false,
            diagonal_ring: false,
            switch_rings: Vec::new(),
            light_age: None,
            switch_on_age: None,
            switch_off_age: 0,
            tail_angle: 0.,
            switch_on: false,
            body_steps: 0,
            body_px: 0.0,
            body_visible_px: 0.0,
            tail_pos: None,
            body_window_steps: 0.0,
            switch_points: Vec::new(),
            switch_chain: Vec::new(),
            switch_marks: Vec::new(),
            switch_point_kept: Vec::new(),
            head_kept: None,
            hold_beat_steps: 0.0,
            body_failed: false,
            body_angle: 0.0,
        }
    }

    fn scene_with(notes: Vec<SceneNote>) -> Scene {
        Scene {
            difficulty: rbviewer_core::Difficulty::Basic,
            frame: 0,
            time_s: 0.0,
            bpm: 120.0,
            beat_pulse: 1.0,
            judge_line_glow_percent: 100,
            judge_line_center_percent: 100,
            speed: 1.0,
            geo: SceneGeo::default(),
            opponent_gauge: 0,
            display_gauges: None,
            score_readouts: [None; 2],
            clear_display: 0,
            judge_counts: [0; 5],
            achievement_tenths: 0,
            opponent_reflect_active: false,
            notes,
            impacts: Vec::new(),
            stage_damage: [None; 2],
            reflec_flights: Vec::new(),
            reflec_particles: Vec::new(),
            ready_tick: None,
            stage_tick: 0,
            background_change_tick: None,
            background_alpha_percent: 100,
            no_miss: [None; 2],
            wall_reflections: Vec::new(),
            top_assists: Vec::new(),
            captions: Vec::new(),
        }
    }

    /// The lane guide belongs to the three top-object slots and runs on a one-beat timeline
    /// anchored at arrival: invisible more than a beat out, full alpha within the final beat,
    /// linear fade-out for one beat after passing. A guide is 6 pillar slices + 2 edge lines
    /// + 4 chevron bars = 12 instances.
    #[test]
    fn lane_guides_follow_the_arrival_beat() {
        // bpm 120 → one beat = 30 frames.
        let far = scene_note(true, 384, 40); // more than a beat out: nothing yet
        let near = scene_note(true, 384, 10); // inside the beat: pillar drawn (alpha ramps)
        let passed_half = scene_note(true, 384, -15); // half a beat past: fading, still drawn
        let passed_gone = scene_note(true, 384, -31); // past the fade-out: gone

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![far]), false);
        assert!(out.is_empty(), "more than a beat out announces nothing");

        out.clear();
        push_lane_guides(&mut out, &scene_with(vec![near]), false);
        assert_eq!(out.len(), 12, "one beat out: full pillar with chevrons");

        out.clear();
        push_lane_guides(&mut out, &scene_with(vec![passed_half]), false);
        assert_eq!(out.len(), 12, "fading tail still draws the full pillar");

        out.clear();
        push_lane_guides(&mut out, &scene_with(vec![passed_gone]), false);
        assert!(out.is_empty(), "the fade-out ends one beat after passing");

        // Bottom objects never announce anything, no matter the timing.
        let bottom = scene_note(false, 384, 10);
        out.clear();
        push_lane_guides(&mut out, &scene_with(vec![bottom]), false);
        assert!(out.is_empty(), "bottom objects never announce a guide");
    }

    /// Dense sections keep their guides — the assist repeats deliberately: a stream of close
    /// notes fades each guide out into the next one's window, so the pillar effectively stays
    /// lit as long as notes keep coming to that lane.
    #[test]
    fn lane_guides_overlap_in_dense_sections() {
        let first = scene_note(true, 128, 10);
        let second = scene_note(true, 128, 25);
        let other_lane = scene_note(true, 640, 20);

        let mut out = Vec::new();
        push_lane_guides(
            &mut out,
            &scene_with(vec![first, second, other_lane]),
            false,
        );
        // Same-lane pair merges into one guide (12), the other lane adds its own (12).
        assert_eq!(out.len(), 24, "merged same-lane guide plus the other lane");
    }

    /// Both halves drive their own guides independently.
    #[test]
    fn lane_guides_split_by_half() {
        let mut lower = scene_note(true, 384, 10);
        lower.route_side = 1;
        let mut upper = scene_note(true, 384, 12);
        upper.route_side = 0;

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![lower, upper]), false);
        assert_eq!(out.len(), 24, "each half gets its own guide");
    }
}
