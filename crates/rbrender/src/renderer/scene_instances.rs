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
    simultaneous_groups: HashMap<(bool, bool, i32), u32>,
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
            *self
                .simultaneous_groups
                .entry((note.local, note.top, scene.frame + note.c0))
                .or_insert(0) += 1;
        }
        for note in &scene.notes {
            let simultaneous = self
                .simultaneous_groups
                .get(&(note.local, note.top, scene.frame + note.c0))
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
    let mut lanes: HashMap<(bool, i32), f32> = HashMap::new();
    for note in &scene.notes {
        if !note.top || note.c0 <= 0 || note.head_done || note.target_x < 0 {
            continue;
        }
        let key = (note.local, note.target_x);
        let entry = lanes.entry(key).or_insert(note.c0 as f32);
        *entry = entry.min(note.c0 as f32);
    }
    for &(local, ring_x) in lanes.keys() {
        let line = if local {
            scene.geo.line_local as f32
        } else {
            scene.geo.line_opponent as f32
        };
        // The beam runs from the judgement line to the nearer auxiliary line of the same half.
        let aux = if local {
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
        // Pink for the local player, a dimmer cyan for the opponent, mirroring the judgement
        // line colours.
        let rgb = if local {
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
