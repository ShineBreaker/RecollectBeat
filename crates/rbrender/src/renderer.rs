//! wgpu renderer: one instanced quad pipeline for the whole playfield.
//!
//! Instances are either solid rounded rectangles (lane guides, borders, fallback notes) or textured
//! quads from an optional skin atlas. The skin is exported from the installed arcade game into a
//! directory **outside this repository** by `viewer/scripts/export_skin.py`; the repository contains
//! no arcade art. Without a skin the renderer falls back to labelled geometry.
//!
//! The web build selects wgpu's WebGL2 backend because it is available in every current browser;
//! the same shader, pipeline layout and instance data serve the Android player with a Vulkan/GLES
//! surface. Platform shells create the [`wgpu::Instance`] and the [`wgpu::Surface`]; everything
//! after that is shared.

use std::mem::size_of;

use bytemuck::{Pod, Zeroable};
use rbviewer_core::layout::{
    field_effect_rect_between_fit, playfield_rect_fit, view_transform_fit, Fit, PLAY_H, PLAY_W,
};
use rbviewer_core::Scene;

use crate::RenderInitError;

use wgpu::util::DeviceExt;

mod animation;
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
mod slide_hit;
mod switch;
use background_cache::{BackgroundCache, BackgroundMovie};
use diagnostics::DiagnosticsHandle;
use instance_buffer::InstanceBuffer;
use primitives::clear_color;
use scene_instances::SceneInstanceBuilder;
use skin::{Skin, SkinManifest, Sprite};

const CLAMP_SPRITE_EDGES: u32 = 4096;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Globals {
    scale: [f32; 2],
    offset: [f32; 2],
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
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
    animation_id: u32,
    animation_tick: i32,
    // Projected atlas quads store their two numerator axes in half and the
    // rotation pair. These coefficients give the depth change along each axis.
    perspective: [f32; 2],
}

const INSTANCE_ATTRS: [wgpu::VertexAttribute; 10] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 0,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 8,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: 16,
        shader_location: 2,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32,
        offset: 32,
        shader_location: 3,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 36,
        shader_location: 4,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 44,
        shader_location: 5,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint32,
        offset: 52,
        shader_location: 6,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32,
        offset: 56,
        shader_location: 7,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32,
        offset: 60,
        shader_location: 8,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: std::mem::offset_of!(Instance, perspective) as u64,
        shader_location: 9,
    },
];

/// Visual-style bundle handed to the scene instance builder every frame: the user's customize
/// choices that affect drawing but never judgement.
#[derive(Clone, Copy)]
pub(super) struct VisualStyle {
    pub frame_style: u32,
    pub object_scale: f32,
    pub caption_layout: Option<(f32, f32)>,
    pub multi_fx: MultiFx,
    /// Hit pack selection for the lower and upper playfields (0x10164a10).
    pub alternate_hits: [bool; 2],
    pub lane_guide: bool,
    /// Outline every hittable object's judgement rectangle (`SceneNote::judge_rect`).
    pub judge_area_overlay: bool,
    /// Simultaneous-press connecting beam color, `None` hides the beam entirely. The arcade
    /// draws no such beam — it is a project extension — so it is opt-in, defaulting to gold
    /// (the user-facing default; pink matches the original chain-link palette).
    pub beam_color: Option<[f32; 3]>,
}

/// Simultaneous-hit ring style (同時押しエフェクト): the arcade customize menu offers the flat
/// gold ring (スタンダード) and the radiating flare ring (クラシック).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MultiFx {
    Standard,
    Classic,
}

/// DANGER visibility state (0x1014c2a0 / 0x1014c120 / LAB_1014cce0).
///
/// The check callback switches to the show callback when the HARD life reaches 30% of the
/// maximum. The show callback ramps the `danger` layer in over 20 steps (FUN_10006d60 with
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
    fn advance(&mut self, tick: i32, wanted: bool) -> (f32, f32) {
        if self.last_tick == Some(tick) {
            return self.alpha();
        }
        if self.last_tick.is_some_and(|last| tick < last) {
            // A new song rewinds the stage clock; drop the previous run's state.
            *self = DangerState::default();
        }
        self.last_tick = Some(tick);
        if wanted {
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
    /// `gmbase_01` body shake, used when the gauge rule is HARD (K211).
    hard_hud_swing: crate::animation::HudSwing,
    /// The versus HP bar follows its own authored sample list inside `gmbase_01`.
    hard_bar_swing: crate::animation::HudSwing,
    /// Switch of the bigbang HUD shake: off keeps every HUD child at rest.
    bigbang_shake: bool,
    /// DANGER layer state (0x1014c2a0 / 0x1014c120 / 0x1014cce0).
    danger: DangerState,
    preview: Option<result::PreviewLayer>,
    animation_pipelines: Option<animation::Pipelines>,
    animations_enabled: bool,
    bind_group: wgpu::BindGroup,
    ready_letters: wgpu::BindGroup,
    lettering: wgpu::TextureView,
    bind_group_layout: wgpu::BindGroupLayout,
    globals: wgpu::Buffer,
    sampler: wgpu::Sampler,
    instance_buffer: InstanceBuffer,
    background_cache: BackgroundCache,
    scene_instances: SceneInstanceBuilder,
    skin: Option<Skin>,
    skin_enabled: bool,
    surface_srgb: bool,
    surface_format: String,
    backend: String,
    object_scale: f32,
    caption_layout: Option<(f32, f32)>,
    multi_fx: MultiFx,
    alternate_hits: [bool; 2],
    background_style: u32,
    frame_style: u32,
    lane_guide: bool,
    /// Procedural playfield decor (lane dividers, outer border, hit-zone tint, entry
    /// lines); the base panel stays because it is the background itself, not decor.
    playfield_decor: bool,
    /// Draw each hittable object's judgement rectangle. Kept separate from `playfield_decor`
    /// here so the web viewer can leave it off; the Android shell drives it from the decor
    /// switch. Defaults to off.
    judge_area_overlay: bool,
    fit: Fit,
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

impl Renderer {
    /// Web entry point: the browser has no blocking device request, so the adapter and device are
    /// requested asynchronously before the shared set-up runs. WebGL2 downlevel limits.
    #[cfg(target_arch = "wasm32")]
    pub async fn new_web(
        instance: &wgpu::Instance,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Renderer, RenderInitError> {
        let adapter = request_adapter(instance, &surface).await.map_err(|e| {
            RenderInitError::NoAdapter(format!(
                "no WebGL2 adapter ({e}); enable hardware acceleration or try another browser"
            ))
        })?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("rbrender"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .map_err(|e| RenderInitError::Device(format!("device request: {e}")))?;
        Renderer::from_device(device, queue, surface, &adapter, width, height)
    }

    /// Native entry point (Android player, desktop tools): blocking adapter/device request with
    /// GLES3-class downlevel limits, so one pipeline description runs on Vulkan and GLES alike.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(
        instance: &wgpu::Instance,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Renderer, RenderInitError> {
        let adapter = pollster::block_on(request_adapter(instance, &surface)).map_err(|e| {
            RenderInitError::NoAdapter(format!("no Vulkan/GLES adapter for this surface ({e})"))
        })?;
        // The adapter's own limits: `downlevel_defaults` pins textures to 2048px, which is
        // smaller than flagship phone screens (2712px) and the arcade atlas height (8192px) —
        // surface configure then fails validation and the renderer aborts. GLES3 hardware
        // universally exposes at least 4096-16384, so the device limits stay compatible with
        // the single pipeline description either way.
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("rbrender"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| RenderInitError::Device(format!("device request: {e}")))?;
        Renderer::from_device(device, queue, surface, &adapter, width, height)
    }

    /// Shared set-up once a device exists; synchronous on every platform.
    fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        width: u32,
        height: u32,
    ) -> Result<Renderer, RenderInitError> {
        let width = width.max(1);
        let height = height.max(1);
        let info = adapter.get_info();
        let backend = format!("{:?} / {}", info.backend, info.name);
        let diagnostics = DiagnosticsHandle::new(&device);

        let mut config = surface
            .get_default_config(adapter, width, height)
            .ok_or_else(|| RenderInitError::Surface("no usable configuration".into()))?;
        config.desired_maximum_frame_latency = 2;
        // The cabinet blends its 8-bit texture and vertex colors directly. A
        // linear UNORM attachment preserves that arithmetic (K112). Some
        // presenters expose only an sRGB attachment.
        let unorm = config.format.remove_srgb_suffix();
        if surface.get_capabilities(adapter).formats.contains(&unorm) {
            config.format = unorm;
        }
        surface.configure(&device, &config);
        let surface_srgb = config.format.is_srgb();
        let surface_format = format!("{:?}", config.format);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rbviewer quads"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("shader.wgsl"),
                    "\n",
                    include_str!("reflec.wgsl")
                )
                .into(),
            ),
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rbviewer globals"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rbviewer pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rbviewer quads"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &INSTANCE_ATTRS,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rbviewer globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rbviewer atlas sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let white = create_white_texture(&device, &queue);
        let white_view = white.create_view(&wgpu::TextureViewDescriptor::default());
        let lettering = lettering_view(
            &device,
            &queue,
            surface_srgb,
            "gameplay lettering",
            include_bytes!("../assets/lettering.png"),
            lettering::SHEET_SIZE,
        );
        let bind_group = create_bind_group(
            &device,
            &bind_group_layout,
            &globals,
            &sampler,
            &white_view,
            &lettering,
        );
        let ready_view = lettering_view(
            &device,
            &queue,
            surface_srgb,
            "READY lettering",
            include_bytes!("../assets/ready.png"),
            [448, 512],
        );
        let ready_letters = create_bind_group(
            &device,
            &bind_group_layout,
            &globals,
            &sampler,
            &ready_view,
            &lettering,
        );
        let instance_buffer = InstanceBuffer::new(&device, 1024);

        Ok(Renderer {
            surface,
            adapter: adapter.clone(),
            device,
            queue,
            config,
            pipeline,
            animations: Default::default(),
            hud_swing: crate::animation::HudSwing::builtin(),
            hard_hud_swing: crate::animation::HudSwing::builtin_hard(),
            hard_bar_swing: crate::animation::HudSwing::builtin_hard_bar(),
            bigbang_shake: true,
            danger: DangerState::default(),
            preview: None,
            animation_pipelines: None,
            animations_enabled: true,
            ready_letters,
            lettering,
            bind_group,
            bind_group_layout,
            globals,
            sampler,
            instance_buffer,
            background_cache: BackgroundCache::new(),
            scene_instances: SceneInstanceBuilder::new(),
            skin: None,
            skin_enabled: false,
            surface_srgb,
            surface_format,
            backend,
            object_scale: 1.0,
            caption_layout: None,
            multi_fx: MultiFx::Standard,
            alternate_hits: [false; 2],
            background_style: 0,
            frame_style: 0,
            lane_guide: true,
            playfield_decor: true,
            judge_area_overlay: false,
            fit: Fit::default(),
            ring_xs: vec![128.0, 384.0, 640.0],
            half_red: (false, true),
            beam_color: Some([1.0, 0.78, 0.20]),
            diagnostics,
        })
    }

    /// Object size factor from the customize slider. The arcade slider runs -3 (MINI) to +1
    /// (MAX); the exact curve is not documented, the viewer uses a linear 10% per step.
    pub fn set_object_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.1 {
            self.object_scale = scale;
        }
    }

    pub fn set_hit_styles(&mut self, alternate_lower: bool, alternate_upper: bool) {
        self.alternate_hits = [alternate_lower, alternate_upper];
    }

    pub fn set_background_style(&mut self, style: u32) {
        self.background_style = style;
    }

    pub fn set_frame_style(&mut self, style: u32) {
        self.frame_style = style;
    }

    pub fn set_multi_fx_classic(&mut self, classic: bool) {
        self.multi_fx = if classic {
            MultiFx::Classic
        } else {
            MultiFx::Standard
        };
    }

    /// How the logical field fits the surface. The web viewer keeps the default letterbox;
    /// the Android player switches to width-first so the field always spans the phone width
    /// and only the dead vertical margin crops on wider screens.
    pub fn set_fit(&mut self, fit: Fit) {
        self.fit = fit;
    }

    pub fn fit(&self) -> Fit {
        self.fit
    }

    /// Judgement-point ring x positions; see the `ring_xs` field docs.
    pub fn set_ring_xs(&mut self, xs: Vec<f32>) {
        if !xs.is_empty() {
            self.ring_xs = xs;
        }
    }

    pub fn ring_xs(&self) -> &[f32] {
        &self.ring_xs
    }

    /// The lower half is local in single play and chart side 1 in dual play.
    pub fn set_player_side(&mut self, player_side: u8) {
        let lower_side = if player_side == 2 { 1 } else { player_side };
        let lower_red = rbviewer_core::scene::is_red_chart_side(lower_side);
        self.set_half_red(!lower_red, lower_red);
    }

    /// Select the chart palette shown on each screen half.
    pub fn set_half_red(&mut self, upper_red: bool, lower_red: bool) {
        self.half_red = (upper_red, lower_red);
    }

    /// Simultaneous-beam color; `None` hides the beam. See `VisualStyle::beam_color`.
    pub fn set_beam_color(&mut self, color: Option<[f32; 3]>) {
        self.beam_color = color;
    }

    pub fn set_lane_guide(&mut self, enabled: bool) {
        self.lane_guide = enabled;
    }

    pub fn set_playfield_decor(&mut self, enabled: bool) {
        self.playfield_decor = enabled;
    }

    /// Show the judgement rectangle of every hittable object (product extension).
    pub fn set_judge_area_overlay(&mut self, enabled: bool) {
        self.judge_area_overlay = enabled;
    }

    /// Switch of the bigbang HUD shake, the arcade's customize page 4 option.
    pub fn set_bigbang_shake(&mut self, enabled: bool) {
        self.bigbang_shake = enabled;
    }

    /// Player caption scale and fraction from the line towards the ring. The
    /// viewer uses the cabinet placements until a client requests its own layout.
    pub fn set_caption_layout(&mut self, scale: f32, fraction: f32) {
        self.caption_layout = Some((scale.clamp(0.5, 2.0), fraction.clamp(0.2, 0.8)));
    }

    /// Imported or built-in lettering covers each ordinary judgement slot.
    pub fn draws_caption(&self, grade: rbviewer_core::scene::Grade) -> bool {
        use rbviewer_core::scene::Grade;
        matches!(
            grade,
            Grade::Just | Grade::Great | Grade::Good | Grade::Keep | Grade::Miss
        )
    }

    /// Android supplies text when the active atlas lacks the five labels or digit set.
    pub fn draws_judge_counts(&self) -> bool {
        self.skin_enabled && self.skin.as_ref().is_some_and(|skin| skin.has_counter_row)
    }

    /// Local score and combo rows supplied by the active atlas.
    pub fn score_rows(&self, unbroken: bool) -> (bool, bool) {
        self.skin
            .as_ref()
            .filter(|_| self.skin_enabled)
            .map_or((false, false), |skin| {
                skin.score_panel.local_rows(self.half_red.1, unbroken)
            })
    }

    pub fn backend(&self) -> &str {
        &self.backend
    }

    /// Negotiated surface format (`Bgra8UnormSrgb` etc.): sRGB conversion in the shader depends
    /// on it, so a mismatch shows up as washed-out or crushed colours.
    pub fn surface_format(&self) -> &str {
        &self.surface_format
    }

    /// Size of the letterboxed surface in physical pixels.
    pub fn surface_size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Install a skin atlas. The pixel buffer is RGBA8 with rows top-to-bottom; the manifest was
    /// written by `scripts/export_skin.py`.
    pub fn set_skin(
        &mut self,
        manifest_json: &str,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<String, String> {
        let manifest: SkinManifest =
            serde_json::from_str(manifest_json).map_err(|e| format!("skin manifest: {e}"))?;
        if manifest.atlas.width != width || manifest.atlas.height != height {
            return Err(format!(
                "skin atlas mismatch: manifest {}x{}, image {}x{}",
                manifest.atlas.width, manifest.atlas.height, width, height
            ));
        }
        let expected = width as usize * height as usize * 4;
        if pixels.len() < expected {
            return Err(format!(
                "skin pixels too short: {} < {}",
                pixels.len(),
                expected
            ));
        }

        let format = if self.surface_srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rbviewer skin atlas"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels[..expected],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            extent,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.bind_group = create_bind_group(
            &self.device,
            &self.bind_group_layout,
            &self.globals,
            &self.sampler,
            &view,
            &self.lettering,
        );

        let sprite_count = manifest.sprites.len();
        let role_count = manifest.roles.len();
        self.background_cache.invalidate();
        let mut skin = Skin {
            score_panel: Default::default(),
            has_counter_row: false,
            sprites: manifest.sprites,
            roles: manifest.roles,
            atlas_w: width,
            atlas_h: height,
        };
        skin.score_panel = score::ScorePanel::load(&skin);
        skin.has_counter_row = gauges::has_counter_row(&skin);
        self.skin = Some(skin);
        self.skin_enabled = true;
        Ok(serde_json::json!({
            "sprites": sprite_count,
            "roles": role_count,
            "atlas": { "width": width, "height": height },
        })
        .to_string())
    }

    pub fn set_skin_enabled(&mut self, enabled: bool) {
        if self.skin.is_some() && self.skin_enabled != enabled {
            self.skin_enabled = enabled;
            self.background_cache.invalidate_upload();
        }
    }

    pub fn set_animations(
        &mut self,
        assets: &crate::animation::AnimationAssets,
    ) -> Result<(), String> {
        self.set_animation_layers(assets, |_| true)
    }

    /// Menu surfaces upload only their own artwork; the field owns its separate GPU cache.
    pub fn set_animation_layers(
        &mut self,
        assets: &crate::animation::AnimationAssets,
        include: impl Fn(crate::animation::Role) -> bool,
    ) -> Result<(), String> {
        let layers = animation::upload_layers(self, assets, include)?;
        if let Some(swing) = &assets.hud_swing {
            self.hud_swing = swing.clone();
        }
        if let Some(swing) = &assets.hard_hud_swing {
            self.hard_hud_swing = swing.clone();
        }
        if let Some(swing) = &assets.hard_bar_swing {
            self.hard_bar_swing = swing.clone();
        }
        if !layers.is_empty() && self.animation_pipelines.is_none() {
            self.animation_pipelines = Some(animation::pipelines(self));
        }
        self.animations = layers;
        Ok(())
    }

    pub fn set_animations_enabled(&mut self, enabled: bool) {
        self.animations_enabled = enabled;
    }

    pub fn ready_frames(&self) -> i32 {
        self.animations
            .get(&(crate::animation::Role::Ready as u32))
            .filter(|_| self.animations_enabled)
            .map_or(rbviewer_core::playback::BUILTIN_READY_FRAMES, |layer| {
                layer.duration() as i32
            })
    }

    /// Swapchain depth (frames the presenter may queue). The default is 2; a latency-sensitive
    /// player may lower it to 1 where the platform allows. Reconfigures the surface.
    pub fn set_maximum_frame_latency(&mut self, frames: u32) {
        let frames = frames.clamp(1, 3);
        if self.config.desired_maximum_frame_latency != frames {
            self.config.desired_maximum_frame_latency = frames;
            self.surface.configure(&self.device, &self.config);
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        if width == self.config.width && height == self.config.height {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    pub fn has_animation(&self, role: crate::animation::Role) -> bool {
        self.animations_enabled && self.animations.contains_key(&(role as u32))
    }

    pub fn animation_frames(&self, role: crate::animation::Role) -> usize {
        self.animations
            .get(&(role as u32))
            .filter(|_| self.animations_enabled)
            .map_or(0, animation::AnimationLayer::duration)
    }

    /// Draw one scene. `show_opponent` controls the upper-half guide lines; the scene itself has
    /// already been filtered by the playback layer.
    pub fn render(&mut self, scene: Option<&Scene>, show_opponent: bool) -> bool {
        let (scale, offset) = view_transform_fit(self.config.width, self.config.height, self.fit);
        self.instance_buffer.clear();
        let mut ready_range = 0..0;
        {
            let instances = self.instance_buffer.data_mut();
            let skin = self.skin.as_ref().filter(|_| self.skin_enabled);
            let geo = scene.map(|scene| scene.geo).unwrap_or_default();
            let background = scene
                .filter(|_| self.animations_enabled)
                .and_then(|s| BackgroundMovie::select(s, self.background_style, &self.animations));
            self.background_cache.prepare(
                show_opponent,
                geo,
                self.surface_srgb,
                skin.is_some(),
                self.playfield_decor,
                background,
            );
            instances.extend_from_slice(self.background_cache.instances());
            let line_alpha = scene.map_or([1.0; 2], |s| {
                [s.judge_line_center_percent, s.judge_line_glow_percent]
                    .map(|p| f32::from(p) / 100.0)
            });
            background::draw_judge_line(
                instances,
                skin,
                geo.line_local as f32,
                self.half_red.1,
                line_alpha,
                self.surface_srgb,
            );
            if show_opponent {
                background::draw_judge_line(
                    instances,
                    skin,
                    geo.line_opponent as f32,
                    self.half_red.0,
                    line_alpha,
                    self.surface_srgb,
                );
            }
            let clips = note_animation::NoteClips(
                self.animations_enabled
                    .then_some(&self.animations)
                    .filter(|_| scene.is_some()),
            );
            // K128: the six glows advance with the stage background even during READY.
            let tick = scene.map_or(0, |s| s.stage_tick);
            // The HUD shake counts from the latest local bigbang hit, never from the stage
            // clock: a disabled switch reads as no shake at all.
            let shake = shake_tick(self.bigbang_shake, scene.and_then(|s| s.bigbang_hit_age));
            let hard = scene.is_some_and(|s| s.gauge_mode.is_hard());
            let hud_x = if hard {
                self.hard_hud_swing.at(shake)
            } else {
                self.hud_swing.at(shake)
            };
            let bar_x = self.hard_bar_swing.at(shake);
            if let Some(scene) = scene {
                if hard {
                    clips.hard_hud(
                        instances,
                        scene,
                        skin,
                        self.half_red,
                        show_opponent && scene.score_readouts[1].is_some(),
                        hud_x,
                        bar_x,
                        self.surface_srgb,
                    );
                } else {
                    if let Some(sk) = skin {
                        sk.score_panel.draw(
                            instances,
                            scene,
                            sk,
                            self.half_red,
                            hud_x,
                            self.surface_srgb,
                        );
                    }
                    clips.gauges(
                        instances,
                        scene,
                        skin,
                        self.half_red,
                        show_opponent && scene.score_readouts[1].is_some(),
                        hud_x,
                        self.surface_srgb,
                    );
                }
                let wanted = hard && scene.life[0].danger();
                let (alpha, effect_alpha) = self.danger.advance(tick, wanted);
                if alpha > 0.0 {
                    let drawn = clips.sprite(
                        instances,
                        crate::animation::Role::Danger,
                        (PLAY_W / 2.0, PLAY_H / 2.0),
                        tick,
                        1.0,
                        0.0,
                        alpha,
                    );
                    if !drawn {
                        clips.danger_bands(instances, skin, tick, alpha, self.surface_srgb);
                    }
                }
                if effect_alpha > 0.0
                    && !clips.sprite(
                        instances,
                        crate::animation::Role::DangerEff,
                        (PLAY_W / 2.0, PLAY_H / 2.0),
                        tick,
                        1.0,
                        0.0,
                        effect_alpha,
                    )
                {
                    clips.danger_wash(instances, effect_alpha, self.surface_srgb);
                }
            }
            let pulse = scene.map_or(1.0, |s| s.beat_pulse);
            for (upper, y, red) in [
                (false, geo.aux_local, self.half_red.1),
                (true, geo.aux_opponent, self.half_red.0),
            ] {
                if upper && !show_opponent {
                    continue;
                }
                rings::RingRow {
                    upper,
                    y: y as f32,
                    red,
                    scale: self.object_scale,
                    entry_alpha: line_alpha[0],
                }
                .draw(
                    instances,
                    &self.ring_xs,
                    skin,
                    clips,
                    tick,
                    pulse,
                    self.surface_srgb,
                );
            }
            if let Some(scene) = scene {
                ready_range = self.scene_instances.push_scene_instances(
                    instances,
                    scene,
                    self.surface_srgb,
                    skin,
                    clips,
                    VisualStyle {
                        frame_style: self.frame_style,
                        object_scale: self.object_scale,
                        caption_layout: self.caption_layout,
                        multi_fx: self.multi_fx,
                        alternate_hits: self.alternate_hits,
                        lane_guide: self.lane_guide,
                        judge_area_overlay: self.judge_area_overlay,
                        beam_color: self.beam_color,
                    },
                );
                // The failed shutter covers the field, notes and captions (CStageFailedShutter).
                if let Some(age) = scene.failed_age {
                    clips.failed_shutter(instances, age, self.surface_srgb);
                }
            }
        }

        if self.instance_buffer.ensure_capacity(&self.device) {
            self.background_cache.invalidate_upload();
        }
        self.background_cache
            .upload_if_changed(&self.queue, self.instance_buffer.buffer());
        self.instance_buffer
            .upload_dynamic(&self.queue, self.background_cache.len());

        let globals = Globals { scale, offset };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.record_surface_error("surface needs reconfiguration");
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            wgpu::CurrentSurfaceTexture::Timeout => {
                self.record_surface_error("surface acquisition timed out");
                return false;
            }
            wgpu::CurrentSurfaceTexture::Occluded => {
                self.record_surface_error("surface is occluded");
                return false;
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                self.record_surface_error("surface validation failed");
                return false;
            }
        };
        let view = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rbviewer frame"),
            });
        {
            let attachment = Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear_color(self.surface_srgb)),
                    store: wgpu::StoreOp::Store,
                },
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rbviewer frame"),
                color_attachments: &[attachment],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let (sx, sy, sw, sh) =
                playfield_rect_fit(self.config.width, self.config.height, self.fit);
            pass.set_scissor_rect(sx, sy, sw, sh);
            let mut first = 0;
            if let (Some(scene), Some(pipelines)) = (
                scene.filter(|_| self.animations_enabled),
                &self.animation_pipelines,
            ) {
                for (i, instance) in self.instance_buffer.instances().iter().enumerate() {
                    let id = instance.animation_id;
                    let Some(layer) = self.animations.get(&id) else {
                        continue;
                    };
                    let tick = instance.animation_tick;
                    if first < i as u32 {
                        self.draw_quads(&mut pass, first..i as u32, &ready_range);
                    }
                    let offset = (i * size_of::<Instance>()) as u64;
                    pass.set_vertex_buffer(1, self.instance_buffer.buffer().slice(offset..));
                    if id == crate::animation::Role::Damage as u32 {
                        // The cabinet frame covers the portion of a border flash outside
                        // gameplay. Clip in screen space, for either anchor (K99, K126).
                        // The semantic border used by 0x1015ecd0 follows HI-SPEED (K206).
                        let (x, y, w, h) = field_effect_rect_between_fit(
                            self.config.width,
                            self.config.height,
                            self.fit,
                            scene.geo.border_opponent as f32,
                            scene.geo.border_local as f32,
                        );
                        if h > 0 {
                            pass.set_scissor_rect(x, y, w, h);
                            layer.draw(&mut pass, pipelines, tick, self.half_red, scene.difficulty);
                            pass.set_scissor_rect(sx, sy, sw, sh);
                        }
                    } else {
                        layer.draw(&mut pass, pipelines, tick, self.half_red, scene.difficulty);
                    }
                    first = i as u32 + 1;
                }
            }
            if !self.instance_buffer.is_empty() {
                self.draw_quads(
                    &mut pass,
                    first..self.instance_buffer.len() as u32,
                    &ready_range,
                );
            }
        }
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(texture);
        true
    }

    fn draw_quads(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        range: std::ops::Range<u32>,
        ready: &std::ops::Range<u32>,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.instance_buffer.buffer().slice(..));
        let overlap = range.start.max(ready.start)..range.end.min(ready.end);
        if overlap.is_empty() {
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..6, range);
            return;
        }
        // READY is between the playfield and cabinet frame (K134). A partial skin
        // can replace either of those neighbours without supplying its own lettering.
        for (span, texture) in [
            (range.start..overlap.start, &self.bind_group),
            (overlap.clone(), &self.ready_letters),
            (overlap.end..range.end, &self.bind_group),
        ] {
            if !span.is_empty() {
                pass.set_bind_group(0, texture, &[]);
                pass.draw(0..6, span);
            }
        }
    }

    fn record_surface_error(&self, message: &str) {
        self.diagnostics.record_surface_error(message);
    }

    pub fn diagnostics_json(&self) -> String {
        self.diagnostics.json()
    }
}

async fn request_adapter(
    instance: &wgpu::Instance,
    surface: &wgpu::Surface<'_>,
) -> Result<wgpu::Adapter, wgpu::RequestAdapterError> {
    instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(surface),
            force_fallback_adapter: false,
            ..Default::default()
        })
        .await
}

fn create_white_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Texture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rbviewer white"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[255u8, 255, 255, 255],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    texture
}

/// Independent letter sheets remain addressable when a partial skin replaces the playfield atlas.
fn lettering_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    srgb: bool,
    label: &str,
    png: &[u8],
    [width, height]: [u32; 2],
) -> wgpu::TextureView {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .expect(label);
    let mut pixels = vec![0; (width * height * 4) as usize];
    let info = reader.next_frame(&mut pixels).expect(label);
    assert_eq!(
        (info.width, info.height, info.buffer_size()),
        (width, height, pixels.len())
    );
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: if srgb {
                    wgpu::TextureFormat::Rgba8UnormSrgb
                } else {
                    wgpu::TextureFormat::Rgba8Unorm
                },
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &pixels,
        )
        .create_view(&Default::default())
}

fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    texture_view: &wgpu::TextureView,
    lettering: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rbviewer globals"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(lettering),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// Steps since the bigbang hit that drives the HUD shake. Negative when the switch is
/// off or no local bigbang was hit yet, which `HudSwing::at` reads as the rest pose.
fn shake_tick(enabled: bool, hit_age: Option<i32>) -> i32 {
    hit_age.filter(|_| enabled).unwrap_or(-1)
}

#[cfg(test)]
mod shake_tests {
    use super::shake_tick;
    use crate::animation::HudSwing;

    #[test]
    fn a_disabled_switch_keeps_the_hud_at_rest_whatever_the_scene_reports() {
        assert_eq!(shake_tick(true, Some(4)), 4);
        assert_eq!(shake_tick(false, Some(4)), -1);
        assert_eq!(shake_tick(true, None), -1);
        assert_eq!(shake_tick(false, None), -1);
        assert_eq!(HudSwing::builtin().at(shake_tick(false, Some(4))), 384.0);
        assert_eq!(HudSwing::builtin().at(shake_tick(true, Some(4))), 344.0);
    }
}

#[cfg(test)]
mod danger_tests {
    use super::DangerState;

    #[test]
    fn danger_ramps_in_and_out_over_twenty_stage_ticks() {
        let mut state = DangerState::default();
        assert_eq!(state.advance(0, false), (0.0, 0.0));
        // HP reaches 30%: the show callback starts at step 0, the effect layer is full.
        assert_eq!(state.advance(1, true), (0.0, 1.0));
        assert_eq!(state.advance(2, true), (0.05, 1.0));
        for tick in 3..=21 {
            state.advance(tick, true);
        }
        assert_eq!(state.advance(22, true), (1.0, 1.0));
        // HP recovers: the hide callback ramps both layers over 20 steps.
        assert_eq!(state.advance(23, false), (1.0, 1.0));
        assert_eq!(state.advance(24, false), (0.95, 0.95));
        for tick in 25..=43 {
            state.advance(tick, false);
        }
        assert_eq!(state.advance(44, false), (0.0, 0.0));
        // Repeated render calls for the same stage tick never advance the ramp.
        let shown = state.advance(50, true);
        assert_eq!(state.advance(50, true), shown);
        assert_eq!(shown, (0.0, 1.0));
    }

    #[test]
    fn danger_restarts_the_ramp_when_the_life_drops_again() {
        let mut state = DangerState::default();
        for tick in 0..=25 {
            state.advance(tick, true);
        }
        assert_eq!(state.alpha(), (1.0, 1.0));
        for tick in 26..=30 {
            state.advance(tick, false);
        }
        assert!(state.alpha().0 < 1.0);
        assert_eq!(state.advance(31, true), (0.0, 1.0));
    }
}
