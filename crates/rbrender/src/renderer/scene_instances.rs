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

/// Lane-guide beams (レーンガイド): a soft vertical pillar marking a judgement slot that has an
/// incoming object. The guides belong to the three top-object slots (the judgement zones above
/// the judgement line): sampled original gameplay shows them only under those slots, never at
/// positions along the judgement line itself, so only top objects (`note.top`) announce beams.
/// The fade curve is not established, so this uses a three-strip approximation (soft edge, mid
/// fill, bright core) — a hand-authored approximation, not a measured original fact. Objects
/// already past their target point (`c0 <= 0`) no longer announce themselves.
fn push_lane_guides(out: &mut Vec<Instance>, scene: &Scene, surface_srgb: bool) {
    // Keyed by screen half, not by the local flag: in dual play every object is local and the
    // guides must still split by the half the object actually flies in (`route_side` matches
    // the inverted local flag exactly in single play, so the two keyings are identical there).
    let mut lanes: HashMap<(u8, i32), f32> = HashMap::new();
    // Per-half approach list for the density rule below: every flying top object, regardless
    // of which judgement point it targets.
    let mut half_approaches: HashMap<u8, Vec<i32>> = HashMap::new();
    for note in &scene.notes {
        if !note.top || note.c0 <= 0 || note.head_done || note.target_x < 0 {
            continue;
        }
        half_approaches
            .entry(note.route_side)
            .or_default()
            .push(note.c0);
        let key = (note.route_side, note.target_x);
        let entry = lanes.entry(key).or_insert(note.c0 as f32);
        *entry = entry.min(note.c0 as f32);
    }
    // One-beat suppression (user decision): the assist exists to warn about lane targets in
    // sparse sections — when another object of the same half follows or precedes within one
    // beat, the approaching notes themselves are reminder enough and the pillar stays hidden.
    // The c0 deltas between notes are time-invariant, so a guide cannot flicker on and off.
    let beat_frames = (3600.0 / scene.bpm.max(1.0)).ceil() as i32;
    for (&(half, ring_x), &c0_min) in &lanes {
        let dense = half_approaches.get(&half).is_some_and(|approaches| {
            approaches
                .iter()
                .any(|&c| c != c0_min as i32 && (c - c0_min as i32).abs() <= beat_frames)
        });
        if dense {
            continue;
        }
        let lower = half == 1;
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
        let x = ring_x as f32;
        // Original TOP-object-assist style (measured on a user capture): a wide translucent
        // green pillar reaching the judgement-point ring, a solid green up/down chevron near
        // the judgement line, and a second smaller chevron below it. The green is the arcade's
        // own — guides do not follow the side palette.
        let green_soft = [0.25, 0.85, 0.25, 0.30];
        let green_solid = [0.30, 0.95, 0.20, 0.85];
        // Pillar: soft fill plus two bright edge lines.
        let center_y = (line + aux) / 2.0;
        push_rect(
            out,
            x,
            center_y,
            64.0,
            height,
            0.0,
            green_soft,
            surface_srgb,
        );
        for edge in [-32.0f32, 32.0] {
            push_rect(
                out,
                x + edge,
                center_y,
                2.0,
                height,
                0.0,
                [0.45, 1.0, 0.45, 0.5],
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
                        green_solid[3] * alpha,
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
            accelerated: false,
            route_speed: 0.0,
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
            frame: 0,
            time_s: 0.0,
            bpm: 120.0,
            speed: 1.0,
            geo: SceneGeo::default(),
            opponent_gauge: 0,
            opponent_reflect_active: false,
            notes,
        }
    }

    /// The lane guide belongs to the three top-object slots: an incoming top object announces
    /// one guide (pillar fill + two edge lines + two chevrons of two bars each), bottom-line
    /// objects and objects past their target do not. The judgement line itself never carries
    /// a guide.
    #[test]
    fn lane_guides_only_follow_incoming_top_objects() {
        let top_incoming = scene_note(true, 384, 40);
        let bottom_incoming = scene_note(false, 384, 40);
        let top_past = scene_note(true, 384, -5);

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![top_incoming]), false);
        assert_eq!(
            out.len(),
            7,
            "one incoming top object: pillar + edges + chevrons"
        );

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![bottom_incoming]), false);
        assert!(out.is_empty(), "bottom objects never announce a guide");

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![top_past]), false);
        assert!(out.is_empty(), "objects past their target never announce");
    }

    /// One-beat suppression: when another object of the same half approaches within a beat,
    /// the pillar stays hidden — the notes themselves are reminder enough (user decision).
    #[test]
    fn lane_guide_hidden_in_dense_sections() {
        let sparse = scene_note(true, 384, 40);
        let dense_a = scene_note(true, 128, 40);
        // bpm 120 → one beat = 30 frames; c0 delta 20 sits inside the window.
        let dense_b = scene_note(true, 640, 60);
        // Far enough to be sparse again.
        let far_b = scene_note(true, 640, 140);

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![dense_a, dense_b]), false);
        assert!(out.is_empty(), "two objects within a beat announce nothing");

        out.clear();
        push_lane_guides(&mut out, &scene_with(vec![sparse, far_b]), false);
        assert_eq!(out.len(), 14, "both sparse objects keep their guides");
    }

    /// Same-half density only: an object of the other half does not suppress the guide.
    #[test]
    fn lane_guide_density_is_per_half() {
        let mut lower = scene_note(true, 384, 40);
        lower.route_side = 1;
        let mut upper = scene_note(true, 384, 50);
        upper.route_side = 0;

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![lower, upper]), false);
        assert_eq!(out.len(), 14, "different halves do not suppress each other");
    }
}
