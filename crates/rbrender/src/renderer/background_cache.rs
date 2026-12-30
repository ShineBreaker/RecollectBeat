//! Cached background instances and their GPU upload state.

use std::collections::BTreeMap;

use crate::animation::Role::{self, *};
use rbviewer_core::layout::{PLAY_H, PLAY_W};
use rbviewer_core::{Scene, SceneGeo};

use super::animation::AnimationLayer;
use super::background::build_background;
use super::instance_buffer::{pack_instances, GpuInstance, BUFFER_SLOTS};
use super::{ColorSpace, Instance};

pub(super) struct BackgroundMovie {
    role: Role,
    size: [f32; 2],
    pub(super) tick: i32,
    percent: u8,
    mode: u32,
}

impl BackgroundMovie {
    pub fn select(
        scene: &Scene,
        style: u32,
        layers: &BTreeMap<u32, AnimationLayer>,
        studio: Option<&super::style::Studio>,
    ) -> Option<Self> {
        // `u32::MAX` is the picker's plain default (no background movie at all);
        // the clients only offer numbered styles whose animation is present.
        if style == u32::MAX {
            return None;
        }
        // selects a pair of movies from the same package.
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
                mode: studio.map_or(Some(super::PROJ_PLANAR), |s| s.movie(role))?,
                size: layers.get(&(role as u32))?.size,
                role,
                percent: scene.background_alpha_percent,
            })
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct BackgroundKey {
    show_opponent: crate::OpponentVisibility,
    geo: [i32; 4],
    skin_enabled: crate::FeatureState,
    surface_srgb: ColorSpace,
    has_movie: bool,
    decor: crate::FeatureState,
    is_perspective: bool,
    far_horizon_y: f32,
    stage_panel_opacity: Option<f32>,
}

impl BackgroundKey {
    #[allow(
        clippy::too_many_arguments,
        reason = "Cache key mirrors the independent background build inputs."
    )]
    fn new(
        show_opponent: crate::OpponentVisibility,
        geo: SceneGeo,
        skin_enabled: crate::FeatureState,
        surface_srgb: ColorSpace,
        movie: Option<&BackgroundMovie>,
        decor: crate::FeatureState,
        is_perspective: bool,
        far_horizon_y: f32,
        stage_panel_opacity: Option<f32>,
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
            has_movie: movie.is_some(),
            decor,
            is_perspective,
            far_horizon_y,
            stage_panel_opacity,
        }
    }
}

pub(super) struct BackgroundCache {
    instances: Vec<Instance>,
    gpu_instances: Vec<GpuInstance>,
    key: Option<BackgroundKey>,
    uploaded_key: [Option<BackgroundKey>; BUFFER_SLOTS],
    dirty: [bool; BUFFER_SLOTS],
}

impl BackgroundCache {
    pub(super) fn new() -> Self {
        Self {
            instances: Vec::with_capacity(64),
            gpu_instances: Vec::with_capacity(64),
            key: None,
            uploaded_key: [None; BUFFER_SLOTS],
            dirty: [true; BUFFER_SLOTS],
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Background preparation receives independent scene and projection inputs."
    )]
    pub(super) fn prepare(
        &mut self,
        show_opponent: crate::OpponentVisibility,
        geo: SceneGeo,
        surface_srgb: ColorSpace,
        skin_enabled: crate::FeatureState,
        decor: crate::FeatureState,
        movie: Option<BackgroundMovie>,
        is_perspective: bool,
        far_horizon_y: f32,
        stage_panel_opacity: Option<f32>,
    ) {
        let key = BackgroundKey::new(
            show_opponent,
            geo,
            skin_enabled,
            surface_srgb,
            movie.as_ref(),
            decor,
            is_perspective,
            far_horizon_y,
            stage_panel_opacity,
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
                is_perspective,
                far_horizon_y,
            );
            if movie.is_some() {
                // draws a black full-field backdrop behind the translucent movie; the imported
                // panel keeps its authored dimensions at the field centre.
                let mut panel = self.instances[0];
                panel.center = [PLAY_W * 0.5, PLAY_H * 0.5];
                panel.half = [PLAY_W * 0.5, PLAY_H * 0.5];
                self.instances[0] = panel;
                self.instances[0].color = [0.0, 0.0, 0.0, 1.0];
                self.instances.insert(1, panel);
            } else if let Some(alpha) = stage_panel_opacity {
                // Black semi-transparent stage panel lets the fullscreen cover show through.
                self.instances[0].color = [0.0, 0.0, 0.0, alpha];
            }
            self.key = Some(key);
            self.dirty = [true; BUFFER_SLOTS];
        }
        if let Some(movie) = movie {
            self.set_panel(movie);
        }
    }

    pub(super) fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// The imported panel keeps its authored dimensions at the field centre.
    fn set_panel(&mut self, movie: BackgroundMovie) {
        let half = movie.size.map(|extent| extent * 0.5);
        let alpha = f32::from(movie.percent) / 100.0;
        let panel = &mut self.instances[1];
        // Role and tick select the draw on the CPU. Only geometry and opacity
        // are vertex inputs and require an upload.
        panel.animation_id = movie.role as u32;
        panel.animation_tick = movie.tick;
        if panel.half != half || panel.color[3] != alpha || panel.proj_mode != movie.mode {
            panel.proj_mode = movie.mode;
            panel.half = half;
            panel.color[3] = alpha;
            self.dirty = [true; BUFFER_SLOTS];
        }
    }

    pub(super) fn len(&self) -> usize {
        self.instances.len()
    }

    pub(super) fn invalidate_upload(&mut self) {
        self.uploaded_key = [None; BUFFER_SLOTS];
        self.dirty = [true; BUFFER_SLOTS];
    }

    pub(super) fn invalidate(&mut self) {
        self.key = None;
        self.invalidate_upload();
    }

    pub(super) fn upload_if_changed(
        &mut self,
        queue: &wgpu::Queue,
        buffer: &wgpu::Buffer,
        slot: usize,
    ) {
        if self.dirty[slot] || self.uploaded_key[slot] != self.key {
            pack_instances(&self.instances, &mut self.gpu_instances);
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&self.gpu_instances));
            self.uploaded_key[slot] = self.key;
            self.dirty[slot] = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbviewer_core::layout::{BORDER_BOTTOM, BORDER_TOP};

    #[test]
    fn perspective_and_far_horizon_are_part_of_the_cache_key() {
        let mut cache = BackgroundCache::new();
        let geo = SceneGeo::default();
        let call = |cache: &mut BackgroundCache, persp: bool, far_y: f32| {
            cache.prepare(
                crate::OpponentVisibility::Hidden,
                geo,
                ColorSpace::Linear,
                crate::FeatureState::Disabled,
                crate::FeatureState::Enabled,
                None,
                persp,
                far_y,
                None,
            );
        };

        call(&mut cache, false, BORDER_TOP);
        let flat = cache.instances().to_vec();
        call(&mut cache, false, -500.0);
        assert_eq!(cache.instances(), &flat[..]);

        call(&mut cache, true, -500.0);
        assert_ne!(cache.instances(), &flat[..]);
        assert_eq!(
            cache.instances()[0].center[1] - cache.instances()[0].half[1],
            -500.0
        );

        call(&mut cache, true, -900.0);
        assert_eq!(
            cache.instances()[0].center[1] - cache.instances()[0].half[1],
            -900.0
        );
    }

    #[test]
    fn stage_panel_opacity_recolors_only_the_stage_panel() {
        let mut cache = BackgroundCache::new();
        let geo = SceneGeo::default();
        cache.prepare(
            crate::OpponentVisibility::Hidden,
            geo,
            ColorSpace::Linear,
            crate::FeatureState::Disabled,
            crate::FeatureState::Enabled,
            None,
            false,
            BORDER_TOP,
            Some(0.55),
        );
        assert_eq!(cache.instances()[0].color, [0.0, 0.0, 0.0, 0.55]);
        // Lane guides and hairlines keep their authored colours.
        assert!(cache.instances()[1..].iter().any(|i| i.color[3] < 0.2));

        // None restores the built-in opaque panel colour on rebuild.
        cache.prepare(
            crate::OpponentVisibility::Hidden,
            geo,
            ColorSpace::Linear,
            crate::FeatureState::Disabled,
            crate::FeatureState::Enabled,
            None,
            false,
            BORDER_TOP,
            None,
        );
        assert_eq!(cache.instances()[0].color, [0.063, 0.082, 0.157, 1.0]);
    }

    #[test]
    fn stage_panel_covers_only_the_playable_interior() {
        let mut cache = BackgroundCache::new();
        let geo = SceneGeo::default();
        cache.prepare(
            crate::OpponentVisibility::Hidden,
            geo,
            ColorSpace::Linear,
            crate::FeatureState::Disabled,
            crate::FeatureState::Enabled,
            None,
            false,
            BORDER_TOP,
            Some(0.55),
        );
        let panel = &cache.instances()[0];
        assert_eq!(
            panel.center,
            [PLAY_W * 0.5, (BORDER_TOP + BORDER_BOTTOM) * 0.5]
        );
        assert_eq!(
            panel.half,
            [PLAY_W * 0.5, (BORDER_BOTTOM - BORDER_TOP) * 0.5]
        );
        assert_eq!(panel.center[1] - panel.half[1], BORDER_TOP);
        assert_eq!(panel.center[1] + panel.half[1], BORDER_BOTTOM);
        assert_eq!(panel.color, [0.0, 0.0, 0.0, 0.55]);
    }
}
