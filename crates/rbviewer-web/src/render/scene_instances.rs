//! Scene-to-instance projection for the wgpu renderer.
//!
//! The renderer owns GPU resources and frame submission. This module owns the temporary indexes
//! needed to turn one playback scene into ordered draw instances, so scene interpretation does not
//! become renderer state.

use std::collections::HashMap;

use rbviewer_core::Scene;

use super::notes::{note_position, push_chain_links, push_note};
use super::{Instance, MultiFx, Skin};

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
        object_scale: f32,
        multi_fx: MultiFx,
    ) {
        self.chain_positions.clear();
        self.chain_positions.extend(
            scene
                .notes
                .iter()
                .map(|note| (note.index, (note_position(note), note.local, note.top))),
        );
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
                object_scale,
                simultaneous.then_some(multi_fx),
            );
        }
    }
}
