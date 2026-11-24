//! wgpu renderer: one instanced quad pipeline for the whole playfield.
//!
//! Instances are either solid rounded rectangles (lane guides, borders, fallback notes) or textured
//! quads from an optional skin atlas. The skin is exported from the installed arcade game into a
//! directory **outside this repository** by `scripts/export_skin.py`; the repository contains no
//! arcade art. Without a skin the viewer falls back to labelled geometry.
//!
//! The web build selects wgpu's WebGL2 backend because it is available in every current browser;
//! the same shader, pipeline layout and instance data are what the Android game will use with a
//! Vulkan/GLES surface.

use std::collections::HashMap;
use std::mem::size_of;

use bytemuck::{Pod, Zeroable};
use rbviewer_core::layout::{playfield_rect, view_transform, PLAY_H, PLAY_W};
use rbviewer_core::{Scene, SceneNote};
use serde::Deserialize;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;

use crate::app::js_error;

const BORDER_TOP: f32 = 80.0;
const BORDER_BOTTOM: f32 = 1222.0;
const BORDER_X: f32 = 36.0;
const LINE_LOCAL: f32 = 1098.0;
const AUX_LOCAL: f32 = 871.0;
const LINE_OPPONENT: f32 = 204.0;
const AUX_OPPONENT: f32 = 431.0;
const HIT_ZONE_TOP: f32 = 976.0;
const ENTRY_LOCAL: f32 = 276.0;
const ENTRY_OPPONENT: f32 = 1026.0;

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
    _pad: [f32; 2],
}

const INSTANCE_ATTRS: [wgpu::VertexAttribute; 7] = [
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
];

#[derive(Debug, Clone, Copy, Deserialize)]
struct Sprite {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

#[derive(Debug, Deserialize)]
struct AtlasSize {
    width: u32,
    height: u32,
}

#[derive(Debug, Deserialize)]
struct SkinManifest {
    atlas: AtlasSize,
    sprites: HashMap<String, Sprite>,
    #[serde(default)]
    roles: HashMap<String, String>,
}

struct Skin {
    sprites: HashMap<String, Sprite>,
    roles: HashMap<String, String>,
    atlas_w: u32,
    atlas_h: u32,
    enabled: bool,
}

impl Skin {
    fn role(&self, role: &str) -> Option<&Sprite> {
        self.roles
            .get(role)
            .and_then(|name| self.sprites.get(name.as_str()))
    }

    fn role_or(&self, role: &str, fallback_name: &str) -> Option<&Sprite> {
        self.role(role).or_else(|| self.sprites.get(fallback_name))
    }
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    bind_group_layout: wgpu::BindGroupLayout,
    globals: wgpu::Buffer,
    sampler: wgpu::Sampler,
    instances: wgpu::Buffer,
    instance_capacity: usize,
    skin: Option<Skin>,
    surface_srgb: bool,
    backend: String,
}

impl Renderer {
    pub async fn new(canvas: HtmlCanvasElement) -> Result<Renderer, JsValue> {
        let width = canvas.width().max(1);
        let height = canvas.height().max(1);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| js_error(format!("canvas surface: {e}")))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                ..Default::default()
            })
            .await
            .map_err(|e| {
                js_error(format!(
                    "no WebGL2 adapter ({e}); enable hardware acceleration or try another browser"
                ))
            })?;
        let info = adapter.get_info();
        let backend = format!("{:?} / {}", info.backend, info.name);

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("rbviewer"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults(),
                ..Default::default()
            })
            .await
            .map_err(|e| js_error(format!("device request: {e}")))?;

        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| js_error("surface has no usable configuration"))?;
        config.desired_maximum_frame_latency = 2;
        surface.configure(&device, &config);
        let surface_srgb = config.format.is_srgb();

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rbviewer quads"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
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
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbviewer globals"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&white_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let instance_capacity = 1024;
        let instances = create_instance_buffer(&device, instance_capacity);

        Ok(Renderer {
            surface,
            device,
            queue,
            config,
            pipeline,
            bind_group,
            bind_group_layout,
            globals,
            sampler,
            instances,
            instance_capacity,
            skin: None,
            surface_srgb,
            backend,
        })
    }

    pub fn backend(&self) -> &str {
        &self.backend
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
        self.bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbviewer globals"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        let sprite_count = manifest.sprites.len();
        let role_count = manifest.roles.len();
        self.skin = Some(Skin {
            sprites: manifest.sprites,
            roles: manifest.roles,
            atlas_w: width,
            atlas_h: height,
            enabled: true,
        });
        Ok(serde_json::json!({
            "sprites": sprite_count,
            "roles": role_count,
            "atlas": { "width": width, "height": height },
        })
        .to_string())
    }

    pub fn set_skin_enabled(&mut self, enabled: bool) {
        if let Some(skin) = &mut self.skin {
            skin.enabled = enabled;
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

    /// Draw one scene. `show_opponent` controls the upper-half guide lines; the scene itself has
    /// already been filtered by the playback layer.
    pub fn render(&mut self, scene: Option<&Scene>, show_opponent: bool) {
        let mut instances = Vec::with_capacity(256 + scene.map(|s| s.notes.len()).unwrap_or(0) * 2);
        let skin = self.skin.as_ref().filter(|skin| skin.enabled);
        build_background(&mut instances, show_opponent, self.surface_srgb, skin);
        if let Some(scene) = scene {
            for note in &scene.notes {
                push_note(&mut instances, note, self.surface_srgb, skin);
            }
        }

        if instances.len() > self.instance_capacity {
            self.instance_capacity = instances.len().next_power_of_two();
            self.instances = create_instance_buffer(&self.device, self.instance_capacity);
        }
        self.queue
            .write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));

        let (scale, offset) = view_transform(self.config.width, self.config.height);
        let globals = Globals { scale, offset };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => return,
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
            let (sx, sy, sw, sh) = playfield_rect(self.config.width, self.config.height);
            pass.set_scissor_rect(sx, sy, sw, sh);
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            if !instances.is_empty() {
                pass.draw(0..6, 0..instances.len() as u32);
            }
        }
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(texture);
    }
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

fn create_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rbviewer instances"),
        size: (capacity * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn encode(color: [f32; 4], surface_srgb: bool) -> [f32; 4] {
    if surface_srgb {
        [
            srgb_to_linear(color[0]),
            srgb_to_linear(color[1]),
            srgb_to_linear(color[2]),
            color[3],
        ]
    } else {
        color
    }
}

fn clear_color(surface_srgb: bool) -> wgpu::Color {
    let c = encode([0.035, 0.04, 0.06, 1.0], surface_srgb);
    wgpu::Color {
        r: f64::from(c[0]),
        g: f64::from(c[1]),
        b: f64::from(c[2]),
        a: 1.0,
    }
}

#[allow(clippy::too_many_arguments)]
fn push_rect(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [f32; 4],
    surface_srgb: bool,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    out.push(Instance {
        center: [x, y],
        half: [w * 0.5, h * 0.5],
        color: encode(color, surface_srgb),
        radius,
        uv_min: [0.0; 2],
        uv_max: [0.0; 2],
        flags: 0,
        _pad: [0.0; 2],
    });
}

#[allow(clippy::too_many_arguments)]
fn push_sprite(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    sprite: &Sprite,
    atlas_w: u32,
    atlas_h: u32,
    color: [f32; 4],
    surface_srgb: bool,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let u0 = sprite.x as f32 / atlas_w as f32;
    let v0 = sprite.y as f32 / atlas_h as f32;
    let u1 = (sprite.x + sprite.w) as f32 / atlas_w as f32;
    let v1 = (sprite.y + sprite.h) as f32 / atlas_h as f32;
    out.push(Instance {
        center: [x, y],
        half: [w * 0.5, h * 0.5],
        color: encode(color, surface_srgb),
        radius: 0.0,
        uv_min: [u0, v0],
        uv_max: [u1, v1],
        flags: 1,
        _pad: [0.0; 2],
    });
}

fn mix_white(c: [f32; 4], amount: f32) -> [f32; 4] {
    [
        c[0] + (1.0 - c[0]) * amount,
        c[1] + (1.0 - c[1]) * amount,
        c[2] + (1.0 - c[2]) * amount,
        c[3],
    ]
}

fn note_color(kind: u8, top: bool, local: bool) -> [f32; 4] {
    if !local {
        return match kind {
            1 | 4 => [0.55, 0.48, 0.52, 0.30],
            3 => [0.30, 0.48, 0.58, 0.30],
            _ => [0.45, 0.50, 0.62, 0.28],
        };
    }
    let c = match kind {
        1 => [1.0, 0.62, 0.22, 1.0],
        3 => [0.18, 0.80, 0.95, 1.0],
        4 => [0.68, 0.50, 1.0, 1.0],
        _ => [0.98, 0.35, 0.56, 1.0],
    };
    if top {
        mix_white(c, 0.22)
    } else {
        c
    }
}

fn colour_name(local: bool) -> &'static str {
    if local {
        "red"
    } else {
        "blue"
    }
}

fn side_name(local: bool) -> &'static str {
    if local {
        "local"
    } else {
        "opponent"
    }
}

fn draw_judge_line(
    out: &mut Vec<Instance>,
    skin: &Skin,
    y: f32,
    bg_role: &str,
    line_role: &str,
    surface_srgb: bool,
) {
    if let Some(bg) = skin.role(bg_role) {
        push_sprite(
            out,
            PLAY_W / 2.0,
            y,
            bg.w as f32,
            bg.h as f32,
            bg,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, 0.92],
            surface_srgb,
        );
    }
    if let Some(line) = skin.role(line_role) {
        push_sprite(
            out,
            PLAY_W / 2.0,
            y,
            line.w as f32,
            line.h as f32,
            line,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, 1.0],
            surface_srgb,
        );
    }
}

fn build_background(
    out: &mut Vec<Instance>,
    show_opponent: bool,
    surface_srgb: bool,
    skin: Option<&Skin>,
) {
    let panel = [0.065, 0.075, 0.105, 1.0];
    push_rect(
        out,
        PLAY_W / 2.0,
        PLAY_H / 2.0,
        PLAY_W,
        PLAY_H,
        0.0,
        panel,
        surface_srgb,
    );

    // Lane guides: seven 96 px lanes from x=96 to x=672.
    for k in 0..=7 {
        let x = 96.0 + 96.0 * k as f32;
        push_rect(
            out,
            x,
            (BORDER_TOP + BORDER_BOTTOM) / 2.0,
            1.5,
            BORDER_BOTTOM - BORDER_TOP,
            0.0,
            [0.35, 0.42, 0.55, 0.16],
            surface_srgb,
        );
    }
    // Outer border.
    for (x, y, w, h) in [
        (PLAY_W / 2.0, BORDER_TOP, PLAY_W - 2.0 * BORDER_X, 2.0),
        (PLAY_W / 2.0, BORDER_BOTTOM, PLAY_W - 2.0 * BORDER_X, 2.0),
        (BORDER_X, PLAY_H / 2.0, 2.0, BORDER_BOTTOM - BORDER_TOP),
        (
            PLAY_W - BORDER_X,
            PLAY_H / 2.0,
            2.0,
            BORDER_BOTTOM - BORDER_TOP,
        ),
    ] {
        push_rect(out, x, y, w, h, 0.0, [0.45, 0.52, 0.66, 0.38], surface_srgb);
    }

    if let Some(skin) = skin {
        draw_judge_line(
            out,
            skin,
            LINE_LOCAL,
            "judge_bg_local",
            "judge_line_local",
            surface_srgb,
        );
        if show_opponent {
            draw_judge_line(
                out,
                skin,
                LINE_OPPONENT,
                "judge_bg_opponent",
                "judge_line_opponent",
                surface_srgb,
            );
        }
    } else {
        // Local judgement area and entry line.
        push_rect(
            out,
            PLAY_W / 2.0,
            (HIT_ZONE_TOP + LINE_LOCAL) / 2.0,
            PLAY_W - 2.0 * BORDER_X,
            LINE_LOCAL - HIT_ZONE_TOP,
            0.0,
            [0.98, 0.35, 0.56, 0.045],
            surface_srgb,
        );
        push_rect(
            out,
            PLAY_W / 2.0,
            LINE_LOCAL,
            PLAY_W - 2.0 * BORDER_X,
            3.0,
            0.0,
            [1.0, 0.85, 0.35, 0.92],
            surface_srgb,
        );
    }

    // Auxiliary and entry lines, and the top slot markers.
    push_rect(
        out,
        PLAY_W / 2.0,
        AUX_LOCAL,
        PLAY_W - 2.0 * BORDER_X,
        1.5,
        0.0,
        [0.30, 0.85, 0.95, 0.42],
        surface_srgb,
    );
    push_rect(
        out,
        PLAY_W / 2.0,
        ENTRY_LOCAL,
        PLAY_W - 2.0 * BORDER_X,
        1.0,
        0.0,
        [0.55, 0.62, 0.78, 0.12],
        surface_srgb,
    );
    for x in [128.0, 384.0, 640.0] {
        push_rect(
            out,
            x,
            AUX_LOCAL,
            14.0,
            14.0,
            4.0,
            [0.30, 0.85, 0.95, 0.45],
            surface_srgb,
        );
    }

    if show_opponent {
        if skin.is_none() {
            push_rect(
                out,
                PLAY_W / 2.0,
                LINE_OPPONENT,
                PLAY_W - 2.0 * BORDER_X,
                2.0,
                0.0,
                [0.55, 0.75, 1.0, 0.55],
                surface_srgb,
            );
        }
        push_rect(
            out,
            PLAY_W / 2.0,
            AUX_OPPONENT,
            PLAY_W - 2.0 * BORDER_X,
            1.5,
            0.0,
            [0.55, 0.75, 1.0, 0.30],
            surface_srgb,
        );
        push_rect(
            out,
            PLAY_W / 2.0,
            ENTRY_OPPONENT,
            PLAY_W - 2.0 * BORDER_X,
            1.0,
            0.0,
            [0.55, 0.62, 0.78, 0.10],
            surface_srgb,
        );
        for x in [128.0, 384.0, 640.0] {
            push_rect(
                out,
                x,
                AUX_OPPONENT,
                12.0,
                12.0,
                4.0,
                [0.55, 0.75, 1.0, 0.38],
                surface_srgb,
            );
        }
    }
}

fn push_textured_note(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: &Skin,
    surface_srgb: bool,
) -> bool {
    let side = side_name(note.local);
    let colour = colour_name(note.local);
    let alpha = if note.waiting { 0.72 } else { 1.0 };
    let tint = [1.0, 1.0, 1.0, alpha];

    match note.kind {
        0 | 3 => {
            let (role, fallback) = if note.top {
                (format!("top_{side}"), format!("obj_top_{colour}"))
            } else if note.kind == 3 {
                (format!("slide_{side}"), format!("obj_normal_{colour}"))
            } else {
                (format!("tap_{side}"), format!("obj_normal_{colour}"))
            };
            let Some(sprite) = skin.role_or(&role, &fallback) else {
                return false;
            };
            push_sprite(
                out,
                note.x,
                note.y,
                sprite.w as f32,
                sprite.h as f32,
                sprite,
                skin.atlas_w,
                skin.atlas_h,
                tint,
                surface_srgb,
            );
            true
        }
        1 | 4 => {
            let is_switch = note.kind == 4;
            let (head_role, head_fallback) = if is_switch {
                let (role, fallback) = if note.head_done {
                    ("switch_head_on", "swich_on")
                } else {
                    ("switch_head_off", "swich_off_00")
                };
                (role.to_string(), fallback.to_string())
            } else if note.top {
                (
                    format!("long_head_top_{side}"),
                    format!("long_head_top_{colour}"),
                )
            } else {
                (format!("long_head_{side}"), format!("long_head_{colour}"))
            };
            let (body_role, body_fallback) = if is_switch {
                let (role, fallback) = if note.head_done {
                    ("switch_body_on", "swich_long_body_on")
                } else {
                    ("switch_body_off", "swich_long_body_off")
                };
                (role.to_string(), fallback.to_string())
            } else if note.top {
                ("long_body_top".to_string(), "long_body_top".to_string())
            } else {
                (format!("long_body_{side}"), format!("long_body_{colour}"))
            };
            let (tail_role, tail_fallback) = if is_switch {
                (body_role.clone(), body_fallback.clone())
            } else if note.top {
                ("long_tail_top".to_string(), "long_tail_top".to_string())
            } else {
                (format!("long_tail_{side}"), format!("long_tail_{colour}"))
            };

            let Some(head) = skin.role_or(&head_role, &head_fallback) else {
                return false;
            };
            let body = skin.role_or(&body_role, &body_fallback);
            let tail = skin.role_or(&tail_role, &tail_fallback);
            if note.body_px > 1.0 {
                if let Some(body) = body {
                    let center_y = note.y - note.body_dir * note.body_px * 0.5;
                    push_sprite(
                        out,
                        note.x,
                        center_y,
                        body.w as f32,
                        note.body_px,
                        body,
                        skin.atlas_w,
                        skin.atlas_h,
                        [1.0, 1.0, 1.0, 0.96],
                        surface_srgb,
                    );
                }
                if !is_switch {
                    if let Some(tail) = tail {
                        let center_y =
                            note.y - note.body_dir * (note.body_px + tail.h as f32 * 0.5 - 8.0);
                        push_sprite(
                            out,
                            note.x,
                            center_y,
                            tail.w as f32,
                            tail.h as f32,
                            tail,
                            skin.atlas_w,
                            skin.atlas_h,
                            [1.0, 1.0, 1.0, 0.96],
                            surface_srgb,
                        );
                    }
                }
            }
            push_sprite(
                out,
                note.x,
                note.y,
                head.w as f32,
                head.h as f32,
                head,
                skin.atlas_w,
                skin.atlas_h,
                tint,
                surface_srgb,
            );
            true
        }
        _ => false,
    }
}

fn push_note(out: &mut Vec<Instance>, note: &SceneNote, surface_srgb: bool, skin: Option<&Skin>) {
    if let Some(skin) = skin {
        if push_textured_note(out, note, skin, surface_srgb) {
            return;
        }
    }

    let mut color = note_color(note.kind, note.top, note.local);
    if note.waiting {
        color[3] *= 0.72;
    }
    if note.body_steps > 0 && note.body_px > 1.0 {
        let mut body = color;
        body[0] *= 0.62;
        body[1] *= 0.62;
        body[2] *= 0.62;
        body[3] *= 0.42;
        let width = if note.kind == 4 { 34.0 } else { 46.0 };
        let center_y = note.y - note.body_dir * note.body_px * 0.5;
        push_rect(
            out,
            note.x,
            center_y,
            width,
            note.body_px,
            10.0,
            body,
            surface_srgb,
        );
    }
    let (w, h, r) = match note.kind {
        1 => (74.0, 104.0, 22.0),
        3 => (142.0, 54.0, 26.0),
        4 => (74.0, 104.0, 22.0),
        _ => (76.0, 76.0, 16.0),
    };
    let scale = if note.top { 0.88 } else { 1.0 };
    push_rect(
        out,
        note.x,
        note.y,
        w * scale,
        h * scale,
        r * scale,
        color,
        surface_srgb,
    );
    // A small bright core makes simultaneous notes readable at a glance.
    let core = [1.0, 1.0, 1.0, if note.local { 0.55 } else { 0.18 }];
    push_rect(
        out,
        note.x,
        note.y,
        w * scale * 0.22,
        h.min(w) * scale * 0.22,
        4.0,
        core,
        surface_srgb,
    );
}
