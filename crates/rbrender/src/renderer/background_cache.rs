//! Cached background instances and their GPU upload state.

use rbviewer_core::SceneGeo;

use super::background::build_background;
use super::{Instance, Skin};

#[derive(Debug, Clone, Copy, PartialEq)]
struct BackgroundKey {
    show_opponent: bool,
    geo: [i32; 6],
    skin_enabled: bool,
    surface_srgb: bool,
    ring_xs: [f32; 3],
    ring_count: usize,
    ring_scale: f32,
    half_red: (bool, bool),
}

impl BackgroundKey {
    fn new(
        show_opponent: bool,
        geo: SceneGeo,
        skin: Option<&Skin>,
        surface_srgb: bool,
        ring_xs: &[f32],
        ring_scale: f32,
        half_red: (bool, bool),
    ) -> Self {
        let mut padded = [0.0f32; 3];
        let count = ring_xs.len().min(3);
        padded[..count].copy_from_slice(&ring_xs[..count]);
        Self {
            show_opponent,
            geo: [
                geo.line_local,
                geo.line_opponent,
                geo.aux_local,
                geo.aux_opponent,
                geo.entry_local,
                geo.entry_opponent,
            ],
            skin_enabled: skin.is_some(),
            surface_srgb,
            ring_xs: padded,
            ring_count: count,
            ring_scale,
            half_red,
        }
    }
}

pub(super) struct BackgroundCache {
    instances: Vec<Instance>,
    key: Option<BackgroundKey>,
    uploaded_key: Option<BackgroundKey>,
}

impl BackgroundCache {
    pub(super) fn new() -> Self {
        Self {
            instances: Vec::with_capacity(64),
            key: None,
            uploaded_key: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare(
        &mut self,
        show_opponent: bool,
        geo: SceneGeo,
        surface_srgb: bool,
        skin: Option<&Skin>,
        ring_xs: &[f32],
        ring_scale: f32,
        half_red: (bool, bool),
    ) {
        let key = BackgroundKey::new(
            show_opponent,
            geo,
            skin,
            surface_srgb,
            ring_xs,
            ring_scale,
            half_red,
        );
        if self.key == Some(key) {
            return;
        }
        self.instances.clear();
        build_background(
            &mut self.instances,
            show_opponent,
            geo,
            surface_srgb,
            skin,
            ring_xs,
            ring_scale,
            half_red,
        );
        self.key = Some(key);
    }

    pub(super) fn instances(&self) -> &[Instance] {
        &self.instances
    }

    pub(super) fn len(&self) -> usize {
        self.instances.len()
    }

    pub(super) fn invalidate_upload(&mut self) {
        self.uploaded_key = None;
    }

    pub(super) fn invalidate(&mut self) {
        self.key = None;
        self.uploaded_key = None;
    }

    pub(super) fn upload_if_changed(&mut self, queue: &wgpu::Queue, buffer: &wgpu::Buffer) {
        if self.uploaded_key == self.key {
            return;
        }
        queue.write_buffer(buffer, 0, bytemuck::cast_slice(&self.instances));
        self.uploaded_key = self.key;
    }
}
