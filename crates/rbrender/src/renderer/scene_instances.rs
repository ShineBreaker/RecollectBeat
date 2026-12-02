//! Scene-to-instance projection for the wgpu renderer.
//!
//! The renderer owns GPU resources and frame submission. This module owns the temporary indexes
//! needed to turn one playback scene into ordered draw instances, so scene interpretation does not
//! become renderer state.

use std::collections::HashMap;

use rbviewer_core::Scene;

use super::notes::{note_position, push_chain_links, push_note};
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
    use super::primitives::push_rect;
    // Keyed by screen half, not by the local flag: in dual play every object is local and the
    // guides must still split by the half the object actually flies in (`route_side` matches
    // the inverted local flag exactly in single play, so the two keyings are identical there).
    let mut lanes: HashMap<(u8, i32), f32> = HashMap::new();
    for note in &scene.notes {
        if !note.top || note.c0 <= 0 || note.head_done || note.target_x < 0 {
            continue;
        }
        let key = (note.route_side, note.target_x);
        let entry = lanes.entry(key).or_insert(note.c0 as f32);
        *entry = entry.min(note.c0 as f32);
    }
    for &(half, ring_x) in lanes.keys() {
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
        let center_y = (line + aux) / 2.0;
        let x = ring_x as f32;
        // Pink on the lower judgement line, a dimmer cyan on the upper one, mirroring the
        // judgement line colours. In dual play both halves are touchable, but the guides still
        // follow the line colour of their own half.
        let rgb = if lower {
            [1.0, 0.35, 0.6]
        } else {
            [0.45, 0.7, 1.0]
        };
        for (width, alpha) in [(14.0, 0.09), (8.0, 0.16), (3.0, 0.38)] {
            push_rect(
                out,
                x,
                center_y,
                width,
                height,
                width * 0.5,
                [rgb[0], rgb[1], rgb[2], alpha],
                surface_srgb,
            );
        }
    }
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
    /// one beam (three stacked strips), bottom-line objects and objects past their target do
    /// not. The judgement line itself never carries a guide.
    #[test]
    fn lane_guides_only_follow_incoming_top_objects() {
        let top_incoming = scene_note(true, 384, 40);
        let bottom_incoming = scene_note(false, 384, 40);
        let top_past = scene_note(true, 384, -5);

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![top_incoming]), false);
        assert_eq!(out.len(), 3, "one incoming top object, three strips");

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![bottom_incoming]), false);
        assert!(out.is_empty(), "bottom objects never announce a guide");

        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene_with(vec![top_past]), false);
        assert!(out.is_empty(), "objects past their target never announce");
    }
}
