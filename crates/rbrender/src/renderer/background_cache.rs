//! Cached background instances and their GPU upload state.

use std::collections::BTreeMap;

use crate::animation::Role::{self, *};
use rbviewer_core::{Scene, SceneGeo};

use super::animation::AnimationLayer;
use super::background::build_background;
use super::Instance;

pub(super) struct BackgroundMovie {
    role: Role,
    size: [f32; 2],
    tick: i32,
    percent: u8,
}

impl BackgroundMovie {
    pub fn select(
        scene: &Scene,
        style: u32,
        layers: &BTreeMap<u32, AnimationLayer>,
    ) -> Option<Self> {
        // 0x10152210 selects a pair of movies from the same package.
        let [base, clear] = match style {
            1 => [Background2, Background2Clear],
            2 => [Background3, Background3Clear],
            _ => [Background, BackgroundClear],
        };
        let changed = scene.background_change_tick;
        // Keep the selected base running if its companion is missing. An absent
        // family falls back to the default pair, including its own clear movie.
        [
            (clear, changed),
            (base, Some(scene.stage_tick)),
            (BackgroundClear, changed),
            (Background, Some(scene.stage_tick)),
        ]
        .into_iter()
        .find_map(|(role, tick)| {
            Some(Self {
                tick: tick?,
                size: layers.get(&(role as u32))?.size,
                role,
                percent: scene.background_alpha_percent,
            })
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct BackgroundKey {
    show_opponent: bool,
    geo: [i32; 4],
    skin_enabled: bool,
    surface_srgb: bool,
    has_movie: bool,
    decor: bool,
}

impl BackgroundKey {
    fn new(
        show_opponent: bool,
        geo: SceneGeo,
        skin_enabled: bool,
        surface_srgb: bool,
        has_movie: bool,
        decor: bool,
    ) -> Self {
        Self {
            show_opponent,
            geo: [
                geo.line_local,
                geo.line_opponent,
                geo.entry_local,
                geo.entry_opponent,
            ],
            skin_enabled,
            surface_srgb,
            has_movie,
            decor,
        }
    }
}

pub(super) struct BackgroundCache {
    instances: Vec<Instance>,
    key: Option<BackgroundKey>,
    uploaded_key: Option<BackgroundKey>,
    panel_dirty: bool,
}

impl BackgroundCache {
    pub(super) fn new() -> Self {
        Self {
            instances: Vec::with_capacity(64),
            key: None,
            uploaded_key: None,
            panel_dirty: false,
        }
    }

    pub(super) fn prepare(
        &mut self,
        show_opponent: bool,
        geo: SceneGeo,
        surface_srgb: bool,
        skin_enabled: bool,
        decor: bool,
        movie: Option<BackgroundMovie>,
    ) {
        let key = BackgroundKey::new(
            show_opponent,
            geo,
            skin_enabled,
            surface_srgb,
            movie.is_some(),
            decor,
        );
        if self.key != Some(key) {
            self.instances.clear();
            build_background(
                &mut self.instances,
                show_opponent,
                geo,
                surface_srgb,
                skin_enabled,
                decor,
            );
            if movie.is_some() {
                // 0x101520d0 draws a black field behind the translucent movie.
                let panel = self.instances[0];
                self.instances[0].color = [0.0, 0.0, 0.0, 1.0];
                self.instances.insert(1, panel);
            }
            self.key = Some(key);
        }
        if let Some(movie) = movie {
            self.set_panel(movie);
        }
    }

    pub(super) fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// The imported panel keeps its authored dimensions at the field centre (0x10151ef0).
    fn set_panel(&mut self, movie: BackgroundMovie) {
        let half = movie.size.map(|extent| extent * 0.5);
        let alpha = f32::from(movie.percent) / 100.0;
        let panel = &mut self.instances[1];
        // Role and tick select the draw on the CPU. Only geometry and opacity
        // are vertex inputs and require an upload.
        panel.animation_id = movie.role as u32;
        panel.animation_tick = movie.tick;
        if panel.half != half || panel.color[3] != alpha {
            panel.half = half;
            panel.color[3] = alpha;
            self.panel_dirty = true;
        }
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
        if self.uploaded_key != self.key {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&self.instances));
            self.uploaded_key = self.key;
        } else if self.panel_dirty {
            queue.write_buffer(
                buffer,
                size_of::<Instance>() as u64,
                bytemuck::bytes_of(&self.instances[1]),
            );
        }
        self.panel_dirty = false;
    }
}
