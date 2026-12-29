//! wgpu renderer: one instanced quad pipeline for the whole playfield.
//!
//! Instances are either solid rounded rectangles (lane guides, borders, fallback notes) or textured
//! quads from an optional skin atlas. The skin is supplied by the player at runtime from a
//! directory **outside this repository** (an imported skin pack); the repository contains
//! only its own self-drawn art. Without a skin the renderer falls back to labelled geometry.
//!
//! The web build selects wgpu's WebGL2 backend because it is available in every current browser;
//! the same shader, pipeline layout and instance data serve the Android player with a Vulkan/GLES
//! surface. Platform shells create the [`wgpu::Instance`] and the [`wgpu::Surface`]; everything
//! after that is shared.

use std::cell::Cell;
use std::collections::HashMap;
use std::mem::size_of;

use bytemuck::{Pod, Zeroable};
use rbviewer_core::layout::{
    field_effect_rect_between_fit, view_transform_fit, Fit, PlayfieldPerspective,
    PlayfieldProjection, PlayfieldView, BORDER_TOP, PLAY_H, PLAY_W,
};
use rbviewer_core::Scene;

use crate::{FeatureState, HitStyle, OpponentVisibility, Palette, RenderInitError, UnbrokenState};

use wgpu::util::{DeviceExt, StagingBelt};

mod animation;
mod batch;
mod config;
mod device;
mod frame;
use device::{create_bind_group, create_white_texture};
mod background;
mod background_cache;
mod damage;
mod diagnostics;
mod finish;
mod finish_burst;
mod finish_text;
mod gauges;
mod hit;
mod hold;
mod instance_buffer;
mod judgement;
mod lettering;
mod note_animation;
mod notes;
mod primitives;
mod ready;
mod reflec;
mod result;
pub use result::MovieSurface;
mod rings;
mod scene_instances;
mod score;
mod skin;
pub use skin::validate_skin_manifest;
mod slide_hit;
mod slider;
mod stage_frame;
mod switch;
use background_cache::{BackgroundCache, BackgroundMovie};
use diagnostics::{DiagnosticsHandle, FrameDiagnostics};
use instance_buffer::{pack_instances, GpuInstance, InstanceBuffer};
use primitives::clear_color;
use scene_instances::SceneInstanceBuilder;
use skin::{BoundSprite, Skin, Sprite};

const CLAMP_SPRITE_EDGES: u32 = 4096;
const FALLBACK_ATLAS: u32 = 8192;
const FLASHLIGHT_MASK: u32 = 16384;
const LUMA_TINT: u32 = 32768;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, PartialEq, Zeroable)]
struct Globals {
    /// Homography row 0: [h00, h01, h02, upright_squash_y]
    row0: [f32; 4],
    /// Homography row 1: [h10, h11, h12, horizon_top_y]
    row1: [f32; 4],
    /// Homography row 2: [h20, h21, h22, lane_cover_y]
    row2: [f32; 4],
    /// [aspect (W/H), is_perspective (0.0 or 1.0), runway_fade_top_y, lane_cover_active]
    screen_info: [f32; 4],
}

pub(super) const PROJ_PLANAR: u32 = 0;
pub(super) const PROJ_UPRIGHT: u32 = 1;
pub(super) const PROJ_SCREEN_ORTHO: u32 = 2;
pub(super) const PROJ_UPRIGHT_TEXT: u32 = 3;
pub(super) const PROJ_NO_HORIZON_FADE: u32 = 1 << 8;
pub(super) const PROJ_RUNWAY_FADE: u32 = 1 << 9;
pub(super) const PROJ_LANE_COVER_CLIP: u32 = 1 << 10;
pub(super) const PROJ_MODE_MASK: u32 = 0xff;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum ColorSpace {
    Srgb,
    Linear,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Half {
    Upper,
    Lower,
}

impl Half {
    pub(super) const fn is_upper(self) -> bool {
        matches!(self, Self::Upper)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CoverMode {
    Cover,
    Contain,
}

impl ColorSpace {
    const fn is_srgb(self) -> bool {
        matches!(self, Self::Srgb)
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Instance {
    center: [f32; 2],
    half: [f32; 2],
    color: [f32; 4],
    radius: f32,
    uv_min: [f32; 2],
    uv_max: [f32; 2],
    flags: u32,
    rotation_sin: f32,
    rotation_cos: f32,
    // Projected atlas quads store their two numerator axes in half and the
    // rotation pair. These coefficients give the depth change along each axis.
    perspective: [f32; 2],
    animation_id: u32,
    animation_tick: i32,
    /// Projection mode and horizon-fade flags packed into `GpuInstance.radius_transform[3]`.
    proj_mode: u32,
}

const _: () = assert!(PROJ_NO_HORIZON_FADE & PROJ_MODE_MASK == 0);
const _: () = assert!(PROJ_RUNWAY_FADE & PROJ_MODE_MASK == 0);
const _: () = assert!(PROJ_LANE_COVER_CLIP & PROJ_MODE_MASK == 0);
const _: () = assert!(PROJ_RUNWAY_FADE & PROJ_NO_HORIZON_FADE == 0);
const _: () = assert!(PROJ_LANE_COVER_CLIP & PROJ_NO_HORIZON_FADE == 0);
const _: () = assert!(PROJ_LANE_COVER_CLIP & PROJ_RUNWAY_FADE == 0);

const INSTANCE_ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Uint32x4, 2 => Uint32x4
];

const INITIAL_INSTANCE_CAPACITY: usize = 2048;
const STAGING_CHUNK_SIZE: u64 = 128 * 1024;
const BATCH_BUFFER_SLOTS: usize = 8;
const INITIAL_BATCH_VERTEX_CAPACITY: usize = 16 * 1024;

/// One frame-coherent animation draw bucket: every instance of a role samples the same authored
/// subdraw group, so their transformed vertices can share one non-instanced draw.
struct BatchBucket {
    vertices: Vec<crate::animation::Vertex>,
}

type BatchKey = (u32, u32, u16, crate::animation::Blend);

/// Which vertex buffer a coalesced ordinary-quad range reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum QuadSource {
    /// The frame's original instance buffer, used when a draw range stands alone.
    Instances,
    /// The compact staging buffer that removes gaps left by folded animation instances.
    Staged,
}

/// One ordered unit of the playfield draw list. Ordinary quads keep their original ranges;
/// animation vertices are folded into frame-coherent buckets.
enum RenderOp {
    Quads {
        order: u32,
        source: QuadSource,
        ready: bool,
        start: u32,
        end: u32,
    },
    Batch {
        order: u32,
        rank: u32,
        role: u32,
        group: u16,
        blend: crate::animation::Blend,
        vertices: std::ops::Range<u32>,
    },
    Fallback {
        order: u32,
        rank: u32,
        role: u32,
        sampled: (usize, usize),
        start: u32,
        end: u32,
    },
}

impl RenderOp {
    fn key(&self) -> (u32, u32, u32, u16, u8) {
        match self {
            RenderOp::Quads { order, .. } => (*order, 0, 0, 0, 0),
            RenderOp::Batch {
                order,
                rank,
                group,
                blend,
                ..
            } => (*order, 1, *rank, *group, *blend as u8),
            RenderOp::Fallback { order, rank, .. } => (*order, 1, *rank, 0, 0),
        }
    }
}

#[derive(Default)]
struct BatchStats {
    draws: usize,
    vertices: usize,
    runs: usize,
    single_runs: usize,
    instances: usize,
}

/// Visual-style bundle handed to the scene instance builder every frame: the user's customize
/// choices that affect drawing but never judgement.
#[derive(Clone, Copy)]
pub(super) struct VisualStyle {
    pub frame_style: u32,
    pub object_scale: f32,
    pub object_scale_base: f32,
    pub caption_layout: Option<(f32, f32)>,
    pub multi_fx: MultiFx,
    /// Hit pack selection for the lower and upper playfields.
    pub alternate_hits: [HitStyle; 2],
    pub lane_guide: bool,
    /// Draw the fixed touch-judgement zones (`Scene::judge_zones`).
    pub judge_area_overlay: bool,
    /// Simultaneous-press connecting beam color, `None` hides the beam entirely. The arcade
    /// draws no such beam — it is a project extension — so it is opt-in, defaulting to gold
    /// (the user-facing default; pink matches the original chain-link palette).
    pub beam_color: Option<[f32; 3]>,
    pub half_red: (bool, bool),
    pub show_opponent: OpponentVisibility,
}

/// Simultaneous-hit ring style (同時押しエフェクト): the arcade customize menu offers the flat
/// gold ring (スタンダード) and the radiating flare ring (クラシック).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MultiFx {
    Standard,
    Classic,
}

/// DANGER visibility state (/ / LAB_1014cce0).
///
/// The check callback switches to the show callback when the HARD life reaches 30% of the
/// maximum. The show callback ramps the `danger` layer in over 20 steps (with
/// 0..1) and keeps `danger_eff` at full alpha; the hide callback ramps both back to zero and
/// then returns to the check callback.
#[derive(Default)]
struct DangerState {
    visible: bool,
    hiding: bool,
    step: i32,
    last_tick: Option<i32>,
}

impl DangerState {
    /// Advance once per stage tick and return `(danger_alpha, effect_alpha)`.
    fn advance(&mut self, tick: i32, wanted: FeatureState) -> (f32, f32) {
        if self.last_tick == Some(tick) {
            return self.alpha();
        }
        if self.last_tick.is_some_and(|last| tick < last) {
            // A new song rewinds the stage clock; drop the previous run's state.
            *self = DangerState::default();
        }
        self.last_tick = Some(tick);
        if wanted.is_enabled() {
            if !self.visible || self.hiding {
                self.visible = true;
                self.hiding = false;
                self.step = 0;
            } else {
                self.step = (self.step + 1).min(20);
            }
        } else if self.visible {
            if !self.hiding {
                self.hiding = true;
                self.step = 0;
            } else if self.step + 1 >= 20 {
                self.visible = false;
                self.hiding = false;
                self.step = 0;
            } else {
                self.step += 1;
            }
        }
        self.alpha()
    }

    fn alpha(&self) -> (f32, f32) {
        if !self.visible {
            return (0.0, 0.0);
        }
        let ramp = (self.step as f32 / 20.0).clamp(0.0, 1.0);
        if self.hiding {
            (1.0 - ramp, 1.0 - ramp)
        } else {
            (ramp, 1.0)
        }
    }
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    animations: std::collections::BTreeMap<u32, animation::AnimationLayer>,
    hud_swing: crate::animation::HudSwing,
    /// `gmbase_01` body shake, used when the gauge rule is HARD.
    hard_hud_swing: crate::animation::HudSwing,
    /// The versus HP bar follows its own authored sample list inside `gmbase_01`.
    hard_bar_swing: crate::animation::HudSwing,
    /// Switch of the bigbang HUD shake: off keeps every HUD child at rest.
    bigbang_shake: FeatureState,
    /// DANGER layer state (/ / ).
    danger: DangerState,
    preview: Option<result::PreviewLayer>,
    animation_pipelines: Option<animation::Pipelines>,
    animations_enabled: bool,
    bind_group: wgpu::BindGroup,
    ready_letters: wgpu::BindGroup,
    lettering: wgpu::TextureView,
    white_view: wgpu::TextureView,
    primary_atlas_view: Option<wgpu::TextureView>,
    fallback_atlas_view: Option<wgpu::TextureView>,
    bind_group_layout: wgpu::BindGroupLayout,
    globals: wgpu::Buffer,
    uploaded_globals: Cell<Option<Globals>>,
    sampler: wgpu::Sampler,
    instance_buffer: InstanceBuffer,
    outer_frame_instances: Vec<Instance>,
    outer_frame_gpu_instances: Vec<GpuInstance>,
    outer_frame_buffer: wgpu::Buffer,
    cover_instance_buffer: wgpu::Buffer,
    cover_texture: Option<wgpu::Texture>,
    cover_bind_group: Option<wgpu::BindGroup>,
    cover_size: [u32; 2],
    background_brightness: f32,
    /// Stage panel alpha override in `[0, 1]` (`None` keeps the built-in panel colour).
    stage_panel_opacity: Option<f32>,
    /// Suppress the in-field score/combo/gauge HUD; the client draws its own HUD instead.
    hide_field_hud: bool,
    staging_belt: StagingBelt,
    batch_buckets: HashMap<BatchKey, BatchBucket>,
    batch_vertices: Vec<crate::animation::Vertex>,
    batch_vertex_buffers: [wgpu::Buffer; BATCH_BUFFER_SLOTS],
    batch_vertex_slot: usize,
    batch_vertex_capacity: usize,
    identity_instance: wgpu::Buffer,
    warmup_vertices: wgpu::Buffer,
    warmup_target: Option<wgpu::Texture>,
    render_ops: Vec<RenderOp>,
    coalesced_ops: Vec<RenderOp>,
    staged_instances: Vec<Instance>,
    staged_gpu_instances: Vec<GpuInstance>,
    staged_instance_buffers: [wgpu::Buffer; BATCH_BUFFER_SLOTS],
    staged_instance_slot: usize,
    staged_instance_capacity: usize,
    role_ranks: Vec<(u32, u32)>,
    peak_frame_instances: usize,
    frame_diagnostics: FrameDiagnostics,
    background_cache: BackgroundCache,
    scene_instances: SceneInstanceBuilder,
    skin: Option<Skin>,
    primary_skin: Option<std::sync::Arc<Skin>>,
    fallback_skin: Option<std::sync::Arc<Skin>>,
    skin_enabled: bool,
    surface_srgb: ColorSpace,
    surface_format: String,
    backend: String,
    object_scale: f32,
    object_scale_base: f32,
    caption_layout: Option<(f32, f32)>,
    multi_fx: MultiFx,
    alternate_hits: [HitStyle; 2],
    background_style: u32,
    frame_style: u32,
    lane_guide: bool,
    /// Procedural playfield furniture (lane dividers, outer border, hit-zone tint, entry
    /// lines); the base panel stays because it is the background itself. Both clients keep
    /// this on permanently — the player-facing switch is the judgement-zone overlay below.
    playfield_decor: FeatureState,
    /// Draw the fixed touch-judgement zones as faint corner brackets. Separate from
    /// `playfield_decor`: a player option in both clients ("判定区域显示"), default off.
    judge_area_overlay: bool,
    fit: Fit,
    perspective: PlayfieldPerspective,
    dual_play: bool,
    /// X positions of the judgement-point rings on the auxiliary line. BASIC/MEDIUM use the
    /// two outer slots, HARD/WHITE HARD all three (measured on the original, docs/ui-design.md);
    /// the caller derives the count from the difficulty key, since community charts carry no
    /// reliable per-difficulty ring metadata.
    ring_xs: Vec<f32>,
    /// Judgement-line palette per screen half `(upper_red, lower_red)`.
    /// The initial palette matches single play on the red side.
    half_red: (bool, bool),
    beam_color: Option<[f32; 3]>,
    diagnostics: DiagnosticsHandle,
}

fn create_batch_vertex_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rbviewer batch vertices"),
        size: (capacity * size_of::<crate::animation::Vertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_instance_staging_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rbviewer staged instances"),
        size: (capacity * size_of::<GpuInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Steps since the bigbang hit that drives the HUD shake. Negative when the switch is
/// off or no local bigbang was hit yet, which `HudSwing::at` reads as the rest pose.
fn shake_tick(enabled: FeatureState, hit_age: Option<i32>) -> i32 {
    hit_age.filter(|_| enabled.is_enabled()).unwrap_or(-1)
}

pub(super) fn resolve_effective_perspective(
    perspective: PlayfieldPerspective,
    dual_play: bool,
) -> PlayfieldPerspective {
    if dual_play {
        PlayfieldPerspective {
            enabled: false,
            ..perspective
        }
    } else {
        perspective
    }
}

pub(super) fn projection_for(
    width: u32,
    height: u32,
    fit: Fit,
    perspective: PlayfieldPerspective,
    dual_play: bool,
) -> PlayfieldProjection {
    PlayfieldView {
        width,
        height,
        fit,
        perspective: resolve_effective_perspective(perspective, dual_play),
    }
    .projection()
}

fn globals_for_projection(
    proj: &PlayfieldProjection,
    width: u32,
    height: u32,
    lane_cover_y: Option<f32>,
) -> Globals {
    let m = &proj.homography;
    let runway_top_y = if proj.is_perspective {
        proj.far_horizon_logical_y.min(BORDER_TOP - 240.0)
    } else {
        0.0
    };
    let (cover_y, cover_active) = match lane_cover_y {
        Some(y) => (y, 1.0),
        None => (0.0, 0.0),
    };
    Globals {
        row0: [m[0][0], m[0][1], m[0][2], proj.upright_squash_y],
        row1: [
            m[1][0],
            m[1][1],
            m[1][2],
            if proj.is_perspective { BORDER_TOP } else { 0.0 },
        ],
        row2: [m[2][0], m[2][1], m[2][2], cover_y],
        screen_info: [
            width.max(1) as f32 / height.max(1) as f32,
            if proj.is_perspective { 1.0 } else { 0.0 },
            runway_top_y,
            cover_active,
        ],
    }
}

#[cfg(test)]
mod perspective_tests {
    use super::*;
    use rbviewer_core::layout::playfield_rect_fit;

    #[test]
    fn globals_layout_is_64_bytes() {
        assert_eq!(size_of::<Globals>(), 64);
        assert_eq!(std::mem::offset_of!(Globals, row0), 0);
        assert_eq!(std::mem::offset_of!(Globals, row1), 16);
        assert_eq!(std::mem::offset_of!(Globals, row2), 32);
        assert_eq!(std::mem::offset_of!(Globals, screen_info), 48);
    }

    #[test]
    fn default_perspective_keeps_ortho_globals_and_scissor_identical() {
        for (w, h, fit) in [
            (1080, 2400, Fit::WidthFirst),
            (1080, 2400, Fit::Letterbox),
            (1920, 1080, Fit::WidthFirst),
            (1920, 1080, Fit::Letterbox),
        ] {
            let proj = projection_for(w, h, fit, PlayfieldPerspective::default(), false);
            assert!(!proj.is_perspective);
            let g = globals_for_projection(&proj, w, h, None);
            let m = &proj.homography;
            assert_eq!(g.row0, [m[0][0], 0.0, m[0][2], 1.0]);
            assert_eq!(g.row1, [0.0, m[1][1], m[1][2], 0.0]);
            assert_eq!(g.row2, [0.0, 0.0, 1.0, 0.0]);
            assert_eq!(g.screen_info, [w as f32 / h as f32, 0.0, 0.0, 0.0]);
            let expected_fit = if w > h { Fit::Letterbox } else { fit };
            assert_eq!(proj.scissor_rect(), playfield_rect_fit(w, h, expected_fit));
        }
    }

    #[test]
    fn set_perspective_sanitizes_and_dual_play_falls_back_to_2d() {
        let raw = PlayfieldPerspective {
            enabled: true,
            tilt_deg: 95.0,
            lane_cover: 0.25,
            scene_scale: 3.0,
        };
        // Renderer::set_perspective stores `perspective.sanitized()`.
        let stored = raw.sanitized();
        assert_eq!(stored.tilt_deg, 60.0);
        assert_eq!(stored.scene_scale, 1.25);

        let tilted = projection_for(1920, 1080, Fit::WidthFirst, stored, false);
        assert!(tilted.is_perspective);
        assert_eq!(tilted.scissor_rect(), (0, 0, 1920, 1080));
        let cover_y = stored.cover_bottom_y();
        let g3d = globals_for_projection(&tilted, 1920, 1080, cover_y);
        assert_eq!(
            g3d.screen_info,
            [
                1920.0 / 1080.0,
                1.0,
                tilted.far_horizon_logical_y.min(BORDER_TOP - 240.0),
                1.0,
            ]
        );
        // A small tilt puts the horizon above the 240 px runway clamp.
        let shallow = PlayfieldPerspective {
            enabled: true,
            tilt_deg: 1.0,
            ..PlayfieldPerspective::default()
        };
        let shallow_proj = projection_for(1600, 720, Fit::WidthFirst, shallow, false);
        assert!(shallow_proj.is_perspective);
        assert!(shallow_proj.far_horizon_logical_y > BORDER_TOP - 240.0);
        let shallow_globals =
            globals_for_projection(&shallow_proj, 1600, 720, shallow.cover_bottom_y());
        assert_eq!(shallow_globals.screen_info[2], BORDER_TOP - 240.0);
        assert_eq!(shallow_globals.screen_info[3], 0.0);
        assert_eq!(shallow_globals.row2[3], 0.0);
        assert_eq!(g3d.row1[3], BORDER_TOP);
        assert_eq!(g3d.row2[3], cover_y.unwrap());
        assert_eq!(g3d.screen_info[3], 1.0);
        assert_eq!(g3d.row0[3], tilted.upright_squash_y);

        for player_side in [0u8, 1, 2, 3] {
            // Same rule as Renderer::set_player_side.
            let dual_play = player_side == 2;
            let eff = resolve_effective_perspective(stored, dual_play);
            assert_eq!(eff.enabled, !dual_play);
            assert_eq!(eff.lane_cover, 0.25);
            let proj = projection_for(1920, 1080, Fit::WidthFirst, stored, dual_play);
            assert_eq!(proj.is_perspective, !dual_play);
            if dual_play {
                assert_eq!(
                    proj,
                    PlayfieldView {
                        width: 1920,
                        height: 1080,
                        fit: Fit::WidthFirst,
                        perspective: eff,
                    }
                    .projection()
                );
                assert!(!proj.is_perspective);
            }
        }
    }

    #[test]
    fn lane_cover_globals_use_the_cover_edge_in_both_projections() {
        let flat = PlayfieldPerspective {
            enabled: false,
            lane_cover: 0.25,
            ..PlayfieldPerspective::default()
        };
        let flat_proj = projection_for(1920, 1080, Fit::WidthFirst, flat, false);
        assert!(!flat_proj.is_perspective);
        let flat_y = flat.cover_bottom_y().unwrap();
        let covered = globals_for_projection(&flat_proj, 1920, 1080, flat.cover_bottom_y());
        assert_eq!(covered.row1[3], 0.0);
        assert_eq!(covered.screen_info[2], 0.0);
        assert_eq!(covered.row2[3], flat_y);
        assert_eq!(covered.screen_info[3], 1.0);

        let tilted = PlayfieldPerspective {
            enabled: true,
            lane_cover: 0.4,
            ..PlayfieldPerspective::default()
        };
        let tilted_proj = projection_for(1920, 1080, Fit::WidthFirst, tilted, false);
        let tilted_y = tilted.cover_bottom_y().unwrap();
        let covered = globals_for_projection(&tilted_proj, 1920, 1080, tilted.cover_bottom_y());
        assert_eq!(covered.row1[3], BORDER_TOP);
        assert_eq!(covered.row2[3], tilted_y);
        assert_eq!(covered.screen_info[3], 1.0);

        let closed = PlayfieldPerspective {
            lane_cover: 0.0,
            ..tilted
        };
        let closed_proj = projection_for(1920, 1080, Fit::WidthFirst, closed, false);
        let clear = globals_for_projection(&closed_proj, 1920, 1080, closed.cover_bottom_y());
        assert_eq!(clear.row2[3], 0.0);
        assert_eq!(clear.screen_info[3], 0.0);
    }
}

#[cfg(test)]
mod shake_tests {
    use super::shake_tick;
    use crate::animation::HudSwing;

    #[test]
    fn a_disabled_switch_keeps_the_hud_at_rest_whatever_the_scene_reports() {
        assert_eq!(shake_tick(crate::FeatureState::Enabled, Some(4)), 4);
        assert_eq!(shake_tick(crate::FeatureState::Disabled, Some(4)), -1);
        assert_eq!(shake_tick(crate::FeatureState::Enabled, None), -1);
        assert_eq!(shake_tick(crate::FeatureState::Disabled, None), -1);
        assert_eq!(
            HudSwing::builtin().at(shake_tick(crate::FeatureState::Disabled, Some(4))),
            384.0
        );
        assert_eq!(
            HudSwing::builtin().at(shake_tick(crate::FeatureState::Enabled, Some(4))),
            344.0
        );
    }
}

#[cfg(test)]
mod danger_tests {
    use super::DangerState;

    #[test]
    fn danger_ramps_in_and_out_over_twenty_stage_ticks() {
        let mut state = DangerState::default();
        assert_eq!(state.advance(0, crate::FeatureState::Disabled), (0.0, 0.0));
        // HP reaches 30%: the show callback starts at step 0, the effect layer is full.
        assert_eq!(state.advance(1, crate::FeatureState::Enabled), (0.0, 1.0));
        assert_eq!(state.advance(2, crate::FeatureState::Enabled), (0.05, 1.0));
        for tick in 3..=21 {
            state.advance(tick, crate::FeatureState::Enabled);
        }
        assert_eq!(state.advance(22, crate::FeatureState::Enabled), (1.0, 1.0));
        // HP recovers: the hide callback ramps both layers over 20 steps.
        assert_eq!(state.advance(23, crate::FeatureState::Disabled), (1.0, 1.0));
        assert_eq!(
            state.advance(24, crate::FeatureState::Disabled),
            (0.95, 0.95)
        );
        for tick in 25..=43 {
            state.advance(tick, crate::FeatureState::Disabled);
        }
        assert_eq!(state.advance(44, crate::FeatureState::Disabled), (0.0, 0.0));
        // Repeated render calls for the same stage tick never advance the ramp.
        let shown = state.advance(50, crate::FeatureState::Enabled);
        assert_eq!(state.advance(50, crate::FeatureState::Enabled), shown);
        assert_eq!(shown, (0.0, 1.0));
    }

    #[test]
    fn danger_restarts_the_ramp_when_the_life_drops_again() {
        let mut state = DangerState::default();
        for tick in 0..=25 {
            state.advance(tick, crate::FeatureState::Enabled);
        }
        assert_eq!(state.alpha(), (1.0, 1.0));
        for tick in 26..=30 {
            state.advance(tick, crate::FeatureState::Disabled);
        }
        assert!(state.alpha().0 < 1.0);
        assert_eq!(state.advance(31, crate::FeatureState::Enabled), (0.0, 1.0));
    }
}
