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

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::size_of;
use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use rbviewer_core::layout::{playfield_rect, view_transform, PLAY_H, PLAY_W};
use rbviewer_core::{Scene, SceneGeo, SceneNote};
use serde::Deserialize;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;

use crate::app::js_error;

const BORDER_TOP: f32 = 80.0;
const BORDER_BOTTOM: f32 = 1222.0;
const BORDER_X: f32 = 36.0;
// The hit-window top edge as an offset above the local judgement line (1098 - 976 = 122 at
// hi-speed 1). The judgement windows scale with the geometry, so the tint does too.
const HIT_ZONE_INSET: f32 = 122.0;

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
}

const INSTANCE_ATTRS: [wgpu::VertexAttribute; 9] = [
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

/// Simultaneous-hit ring style (同時押しエフェクト): the arcade customize menu offers the flat
/// gold ring (スタンダード) and the radiating flare ring (クラシック).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MultiFx {
    Standard,
    Classic,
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
    instance_data: Vec<Instance>,
    background_instances: Vec<Instance>,
    background_key: Option<BackgroundKey>,
    uploaded_background_key: Option<BackgroundKey>,
    chain_positions: HashMap<u32, ((f32, f32), bool, bool)>,
    simultaneous_groups: HashMap<(bool, bool, i32), u32>,
    skin: Option<Skin>,
    surface_srgb: bool,
    backend: String,
    object_scale: f32,
    multi_fx: MultiFx,
    diagnostics: Arc<Mutex<Diagnostics>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BackgroundKey {
    show_opponent: bool,
    geo: [i32; 6],
    skin_enabled: bool,
    surface_srgb: bool,
}

#[derive(Debug, Default)]
struct Diagnostics {
    render_errors: u32,
    last_surface_error: Option<String>,
    uncaptured_errors: u32,
    last_uncaptured_error: Option<String>,
    device_lost: bool,
    device_lost_message: Option<String>,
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
        let diagnostics = Arc::new(Mutex::new(Diagnostics::default()));
        let error_diagnostics = Arc::clone(&diagnostics);
        device.on_uncaptured_error(Arc::new(move |error| {
            if let Ok(mut diagnostics) = error_diagnostics.lock() {
                diagnostics.uncaptured_errors = diagnostics.uncaptured_errors.saturating_add(1);
                diagnostics.last_uncaptured_error = Some(error.to_string());
            }
            web_sys::console::error_1(&JsValue::from_str(&format!(
                "wgpu uncaptured error: {error}"
            )));
        }));
        let lost_diagnostics = Arc::clone(&diagnostics);
        device.set_device_lost_callback(move |reason, message| {
            if let Ok(mut diagnostics) = lost_diagnostics.lock() {
                diagnostics.device_lost = true;
                diagnostics.device_lost_message = Some(format!("{reason:?}: {message}"));
            }
            web_sys::console::error_1(&JsValue::from_str(&format!(
                "wgpu device lost ({reason:?}): {message}"
            )));
        });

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
            instance_data: Vec::with_capacity(instance_capacity),
            background_instances: Vec::with_capacity(64),
            background_key: None,
            uploaded_background_key: None,
            chain_positions: HashMap::new(),
            simultaneous_groups: HashMap::new(),
            skin: None,
            surface_srgb,
            backend,
            object_scale: 1.0,
            multi_fx: MultiFx::Standard,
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

    pub fn set_multi_fx_classic(&mut self, classic: bool) {
        self.multi_fx = if classic {
            MultiFx::Classic
        } else {
            MultiFx::Standard
        };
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
        self.background_key = None;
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
            if skin.enabled != enabled {
                skin.enabled = enabled;
                self.background_key = None;
            }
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
    pub fn render(&mut self, scene: Option<&Scene>, show_opponent: bool) -> bool {
        self.instance_data.clear();
        let instances = &mut self.instance_data;
        let skin = self.skin.as_ref().filter(|skin| skin.enabled);
        let geo = scene.map(|scene| scene.geo).unwrap_or_default();
        let background_key = BackgroundKey {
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
            surface_srgb: self.surface_srgb,
        };
        if self.background_key != Some(background_key) {
            self.background_instances.clear();
            build_background(
                &mut self.background_instances,
                show_opponent,
                geo,
                self.surface_srgb,
                skin,
            );
            self.background_key = Some(background_key);
        }
        instances.extend_from_slice(&self.background_instances);
        if let Some(scene) = scene {
            self.chain_positions.clear();
            for note in &scene.notes {
                self.chain_positions
                    .insert(note.index, (note_position(note), note.local, note.top));
            }
            push_chain_links(
                instances,
                scene,
                self.surface_srgb,
                skin,
                &self.chain_positions,
            );
            // Simultaneous-hit groups (同時押し): same side, same top/bottom lane layer and the
            // same head-arrival frame (`frame + c0` is the step the object reaches the line).
            // Groups of two or more get the gold ring overlay.
            self.simultaneous_groups.clear();
            for note in &scene.notes {
                *self
                    .simultaneous_groups
                    .entry((note.local, note.top, scene.frame + note.c0))
                    .or_insert(0) += 1;
            }
            for note in &scene.notes {
                let simul = self
                    .simultaneous_groups
                    .get(&(note.local, note.top, scene.frame + note.c0))
                    .copied()
                    .unwrap_or(0)
                    > 1;
                push_note(
                    instances,
                    note,
                    self.surface_srgb,
                    skin,
                    self.object_scale,
                    if simul { Some(self.multi_fx) } else { None },
                );
            }
        }

        if instances.len() > self.instance_capacity {
            self.instance_capacity = instances.len().next_power_of_two();
            self.instances = create_instance_buffer(&self.device, self.instance_capacity);
            self.uploaded_background_key = None;
        }
        if self.uploaded_background_key != self.background_key {
            self.queue.write_buffer(
                &self.instances,
                0,
                bytemuck::cast_slice(&self.background_instances),
            );
            self.uploaded_background_key = self.background_key;
        }
        self.queue.write_buffer(
            &self.instances,
            (self.background_instances.len() * size_of::<Instance>()) as u64,
            bytemuck::cast_slice(&instances[self.background_instances.len()..]),
        );

        let (scale, offset) = view_transform(self.config.width, self.config.height);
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
        true
    }

    fn record_surface_error(&self, message: &str) {
        let mut should_log = false;
        if let Ok(mut diagnostics) = self.diagnostics.lock() {
            should_log = diagnostics.last_surface_error.as_deref() != Some(message);
            diagnostics.render_errors = diagnostics.render_errors.saturating_add(1);
            diagnostics.last_surface_error = Some(message.to_owned());
        }
        if should_log {
            web_sys::console::warn_1(&JsValue::from_str(&format!("wgpu surface: {message}")));
        }
    }

    pub fn diagnostics_json(&self) -> String {
        let Ok(diagnostics) = self.diagnostics.lock() else {
            return serde_json::json!({"error": "diagnostics lock poisoned"}).to_string();
        };
        serde_json::json!({
            "render_errors": diagnostics.render_errors,
            "last_surface_error": diagnostics.last_surface_error,
            "uncaptured_errors": diagnostics.uncaptured_errors,
            "last_uncaptured_error": diagnostics.last_uncaptured_error,
            "device_lost": diagnostics.device_lost,
            "device_lost_message": diagnostics.device_lost_message,
        })
        .to_string()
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

thread_local! {
    static SRGB_CACHE: RefCell<Vec<([f32; 3], [f32; 3])>> = const { RefCell::new(Vec::new()) };
}

fn encode(color: [f32; 4], surface_srgb: bool) -> [f32; 4] {
    if !surface_srgb {
        return color;
    }
    let rgb = [color[0], color[1], color[2]];
    let linear = SRGB_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((_, value)) = cache.iter().find(|(key, _)| *key == rgb) {
            return *value;
        }
        let value = [
            srgb_to_linear(rgb[0]),
            srgb_to_linear(rgb[1]),
            srgb_to_linear(rgb[2]),
        ];
        if cache.len() >= 32 {
            cache.remove(0);
        }
        cache.push((rgb, value));
        value
    });
    [linear[0], linear[1], linear[2], color[3]]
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
        rotation_sin: 0.0,
        rotation_cos: 1.0,
    });
}

#[allow(clippy::too_many_arguments)]
fn push_rotated_rect(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [f32; 4],
    surface_srgb: bool,
    rotation: f32,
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
        rotation_sin: rotation.sin(),
        rotation_cos: rotation.cos(),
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
    push_sprite_rotated(
        out,
        x,
        y,
        w,
        h,
        sprite,
        atlas_w,
        atlas_h,
        color,
        surface_srgb,
        0.0,
    );
}

#[allow(clippy::too_many_arguments)]
fn push_sprite_rotated(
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
    rotation: f32,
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
        rotation_sin: rotation.sin(),
        rotation_cos: rotation.cos(),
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
    geo: SceneGeo,
    surface_srgb: bool,
    skin: Option<&Skin>,
) {
    // Every gameplay line comes from the scene's HI-SPEED geometry: the in-field lines are the
    // fixed arcade constants at every factor, only the entry bands recede with the speed.
    let line_local = geo.line_local as f32;
    let line_opponent = geo.line_opponent as f32;
    let aux_local = geo.aux_local as f32;
    let aux_opponent = geo.aux_opponent as f32;
    let entry_local = geo.entry_local as f32;
    let entry_opponent = geo.entry_opponent as f32;
    let hit_zone_top = line_local - HIT_ZONE_INSET;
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

    let opponent_line = line_opponent;
    if let Some(skin) = skin {
        draw_judge_line(
            out,
            skin,
            line_local,
            "judge_bg_local",
            "judge_line_local",
            surface_srgb,
        );
        if show_opponent {
            draw_judge_line(
                out,
                skin,
                opponent_line,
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
            (hit_zone_top + line_local) / 2.0,
            PLAY_W - 2.0 * BORDER_X,
            line_local - hit_zone_top,
            0.0,
            [0.98, 0.35, 0.56, 0.045],
            surface_srgb,
        );
        push_rect(
            out,
            PLAY_W / 2.0,
            line_local,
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
        aux_local,
        PLAY_W - 2.0 * BORDER_X,
        1.5,
        0.0,
        [0.30, 0.85, 0.95, 0.42],
        surface_srgb,
    );
    push_rect(
        out,
        PLAY_W / 2.0,
        entry_local,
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
            aux_local,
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
                opponent_line,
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
            aux_opponent,
            PLAY_W - 2.0 * BORDER_X,
            1.5,
            0.0,
            [0.55, 0.75, 1.0, 0.30],
            surface_srgb,
        );
        push_rect(
            out,
            PLAY_W / 2.0,
            entry_opponent,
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
                aux_opponent,
                12.0,
                12.0,
                4.0,
                [0.55, 0.75, 1.0, 0.38],
                surface_srgb,
            );
        }
    }
}

fn push_chain_links(
    out: &mut Vec<Instance>,
    scene: &Scene,
    surface_srgb: bool,
    skin: Option<&Skin>,
    positions: &HashMap<u32, ((f32, f32), bool, bool)>,
) {
    for note in &scene.notes {
        if note.chain_next < 0 || note.chain_next as u32 <= note.index {
            continue;
        }
        let Some(&((next_x, next_y), next_local, next_top)) =
            positions.get(&(note.chain_next as u32))
        else {
            continue;
        };
        if next_local != note.local || next_top != note.top {
            continue;
        }
        let (note_x, note_y) = note_position(note);
        let dx = next_x - note_x;
        let dy = next_y - note_y;
        let length = (dx.hypot(dy) - 72.0).max(10.0);
        let color = {
            let mut color = note_color(3, note.top, note.local);
            color[3] = if note.local { 0.68 } else { 0.42 };
            color
        };
        let rotation = dx.atan2(dy);
        if let Some((sprite, atlas_w, atlas_h)) = skin.and_then(|skin| {
            let role = if note.local {
                "chain_local"
            } else {
                "chain_opponent"
            };
            skin.role(role)
                .map(|sprite| (sprite, skin.atlas_w, skin.atlas_h))
        }) {
            push_sprite_rotated(
                out,
                (note_x + next_x) * 0.5,
                (note_y + next_y) * 0.5,
                sprite.w as f32,
                length,
                sprite,
                atlas_w,
                atlas_h,
                [1.0, 1.0, 1.0, if note.local { 0.68 } else { 0.42 }],
                surface_srgb,
                rotation,
            );
        } else {
            push_rotated_rect(
                out,
                (note_x + next_x) * 0.5,
                (note_y + next_y) * 0.5,
                14.0,
                length,
                6.0,
                color,
                surface_srgb,
                rotation,
            );
        }
    }
}

fn push_textured_note(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: &Skin,
    surface_srgb: bool,
    scale: f32,
) -> bool {
    let (note_x, note_y) = note_position(note);
    let side = side_name(note.local);
    let colour = colour_name(note.local);
    let alpha = if note.waiting { 0.72 } else { 1.0 };
    let tint = [1.0, 1.0, 1.0, alpha];

    match note.kind {
        0 | 3 => {
            // `isset` is the arcade's wide-note judgement width, not a sprite selector: in the
            // original footage the wide ("bigbang") tap/slide objects fly as ordinary round
            // notes. The `obj_bigbang_*` capsules only show up as the hit effect of a struck
            // wide note, never as an object in flight.
            let (role, fallback) = if note.gold {
                (format!("gold_{side}"), format!("obj_gold_{colour}"))
            } else if note.top {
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
                note_x,
                note_y,
                sprite.w as f32 * scale,
                sprite.h as f32 * scale,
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
                let (role, fallback) = if note.switch_on {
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
                let (role, fallback) = if note.switch_on {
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
            let (tail_role, tail_fallback, tail_bg_role, tail_bg_fallback) = if is_switch {
                if note.top {
                    (
                        "switch_tail_top".to_string(),
                        "long_tail_switch".to_string(),
                        "switch_tail_bg_top".to_string(),
                        "long_tail_bg_switch".to_string(),
                    )
                } else {
                    (
                        format!("switch_tail_{side}"),
                        "long_tail_switch".to_string(),
                        format!("switch_tail_bg_{side}"),
                        "long_tail_bg_switch".to_string(),
                    )
                }
            } else if note.top {
                (
                    "long_tail_top".to_string(),
                    "long_tail_top".to_string(),
                    "long_tail_bg_top".to_string(),
                    "long_tail_bg_top".to_string(),
                )
            } else {
                (
                    format!("long_tail_{side}"),
                    format!("long_tail_{colour}"),
                    format!("long_tail_bg_{side}"),
                    format!("long_tail_bg_{colour}"),
                )
            };

            let Some(head) = skin.role_or(&head_role, &head_fallback) else {
                return false;
            };
            let body = skin.role_or(&body_role, &body_fallback);
            let tail = skin.role_or(&tail_role, &tail_fallback);
            let tail_bg = skin.role_or(&tail_bg_role, &tail_bg_fallback);
            if is_switch {
                // The body routine also draws the tail-end treatment: a semicircle cap when
                // the final segment is on, the boundary circle otherwise.
                push_switch_body(out, note, skin, surface_srgb, scale);
            } else if let Some(body) = body {
                push_body_sprite(out, note, body, skin, surface_srgb, body_alpha(note), scale);
                push_tail_end(out, note, tail, tail_bg, skin, surface_srgb, scale);
            }
            // Every long hold carries a semicircle cap at its head end too, underneath the
            // head sprite: the body sprite (92 px) is wider than the head circle (72 px), so
            // the body's leading edge would otherwise show square corners. The cap is scaled
            // to the body width and rotated PI past the chord angle — the sprite's dome
            // points up at rotation zero, and the chord angle already aligns sprite-up with
            // the tail-to-head direction, so the extra half turn faces the dome forward,
            // out of the body, exactly like the tail cap faces backwards at the other end.
            if note.body_visible_px > 1.0 {
                let (_, angle) = body_chord(note, (note_x, note_y));
                let tint = [1.0, 1.0, 1.0, body_alpha(note)];
                for cap in [tail_bg, tail].into_iter().flatten() {
                    let cap_scale = 92.0 * scale / cap.w as f32;
                    push_sprite_rotated(
                        out,
                        note_x,
                        note_y,
                        cap.w as f32 * cap_scale,
                        cap.h as f32 * cap_scale,
                        cap,
                        skin.atlas_w,
                        skin.atlas_h,
                        tint,
                        surface_srgb,
                        angle + std::f32::consts::PI,
                    );
                }
            }
            // Long-note heads carry a directional lower arc.  The atlas stores that arc in
            // local +Y, alongside the body texture, so the head must use the same chord angle
            // as the body.  Leaving it axis-aligned makes diagonal holds look detached and
            // changes which side of the head the arc is drawn on.
            if note.kind == 1 && note.isset == 0 {
                let (_, angle) = body_chord(note, (note_x, note_y));
                push_sprite_rotated(
                    out,
                    note_x,
                    note_y,
                    head.w as f32 * scale,
                    head.h as f32 * scale,
                    head,
                    skin.atlas_w,
                    skin.atlas_h,
                    tint,
                    surface_srgb,
                    angle,
                );
            } else {
                push_sprite(
                    out,
                    note_x,
                    note_y,
                    head.w as f32 * scale,
                    head.h as f32 * scale,
                    head,
                    skin.atlas_w,
                    skin.atlas_h,
                    tint,
                    surface_srgb,
                );
            }
            true
        }
        _ => false,
    }
}

/// Simultaneous-hit ring overlay (同時押しエフェクト) for one object. With a skin the arcade
/// ring sprites draw at their native size scaled by the object-size factor: スタンダード is the
/// flat gold ring, クラシック the radiating flare ring (exported with luminance-as-alpha). The
/// geometry fallback fakes the ring with a translucent gold halo disc; classic adds a second,
/// larger and dimmer halo standing in for the flare.
fn push_douji_ring(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: Option<&Skin>,
    surface_srgb: bool,
    scale: f32,
    simul: Option<MultiFx>,
) {
    let Some(style) = simul else { return };
    let (x, y) = note_position(note);
    if let Some(skin) = skin {
        let role = if style == MultiFx::Classic {
            "douji_ring_classic"
        } else {
            "douji_ring"
        };
        let fallback = if style == MultiFx::Classic {
            "eff_douji_classic"
        } else {
            "eff_douji_normal"
        };
        if let Some(sprite) = skin.role_or(role, fallback) {
            push_sprite(
                out,
                x,
                y,
                sprite.w as f32 * scale,
                sprite.h as f32 * scale,
                sprite,
                skin.atlas_w,
                skin.atlas_h,
                [1.0, 1.0, 1.0, if note.waiting { 0.72 } else { 1.0 }],
                surface_srgb,
            );
            return;
        }
    }
    let head = 72.0 * scale * if note.top { 0.88 } else { 1.0 };
    if style == MultiFx::Classic {
        push_rect(
            out,
            x,
            y,
            head * 1.75,
            head * 1.75,
            head * 0.88,
            [1.0, 0.9, 0.45, 0.14],
            surface_srgb,
        );
    }
    push_rect(
        out,
        x,
        y,
        head * 1.32,
        head * 1.32,
        head * 0.66,
        [1.0, 0.82, 0.25, 0.34],
        surface_srgb,
    );
}

fn body_axis(note: &SceneNote) -> (f32, f32) {
    (note.body_angle.sin(), note.body_angle.cos())
}

fn note_position(note: &SceneNote) -> (f32, f32) {
    if note.accelerated && !note.waiting {
        let extra = note.route_speed * 0.75;
        (
            note.x + note.body_angle.sin() * extra,
            note.y + note.body_angle.cos() * extra,
        )
    } else {
        (note.x, note.y)
    }
}

/// The body chord: unit vector pointing from the tail end to the head and its angle, falling
/// back to the head-segment direction when the tail has not separated yet.
fn body_chord(note: &SceneNote, head: (f32, f32)) -> ((f32, f32), f32) {
    if let Some((tx, ty)) = note.tail_pos {
        let dx = head.0 - tx;
        let dy = head.1 - ty;
        let len = dx.hypot(dy);
        if len > 0.5 {
            let ux = dx / len;
            let uy = dy / len;
            return ((ux, uy), ux.atan2(uy));
        }
    }
    let (dx, dy) = body_axis(note);
    ((dx, dy), note.body_angle)
}

/// Tail-end cap sprites, attached at the body's *clamped* tail end: when the trail gap is
/// longer than the one-beat body window the cap must sit at the body quad's end, not at the
/// raw trail position, otherwise it detaches and floats as a phantom object.
fn clamped_tail_end(note: &SceneNote, head: (f32, f32)) -> Option<(f32, f32)> {
    let (tx, ty) = note.tail_pos?;
    let dx = head.0 - tx;
    let dy = head.1 - ty;
    let len = dx.hypot(dy);
    if len <= 0.5 {
        return None;
    }
    let width = len.min(note.body_visible_px);
    Some((head.0 - dx / len * width, head.1 - dy / len * width))
}

fn push_tail_end(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    tail: Option<&Sprite>,
    tail_bg: Option<&Sprite>,
    skin: &Skin,
    surface_srgb: bool,
    scale: f32,
) {
    let Some(tail) = tail else { return };
    if note.body_visible_px <= 1.0 {
        return;
    }
    let (note_x, note_y) = note_position(note);
    let Some((tx, ty)) = clamped_tail_end(note, (note_x, note_y)) else {
        return;
    };
    let (_, angle) = body_chord(note, (note_x, note_y));
    if let Some(tail_bg) = tail_bg {
        push_sprite_rotated(
            out,
            tx,
            ty,
            tail_bg.w as f32 * scale,
            tail_bg.h as f32 * scale,
            tail_bg,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, body_alpha(note)],
            surface_srgb,
            angle,
        );
    }
    push_sprite_rotated(
        out,
        tx,
        ty,
        tail.w as f32 * scale,
        tail.h as f32 * scale,
        tail,
        skin.atlas_w,
        skin.atlas_h,
        [1.0, 1.0, 1.0, body_alpha(note)],
        surface_srgb,
        angle,
    );
}

fn push_body_sprite(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    sprite: &Sprite,
    skin: &Skin,
    surface_srgb: bool,
    alpha: f32,
    scale: f32,
) {
    if note.body_visible_px <= 1.0 {
        return;
    }
    let (note_x, note_y) = note_position(note);
    let ((ux, uy), angle) = body_chord(note, (note_x, note_y));
    let Some((tx, ty)) = clamped_tail_end(note, (note_x, note_y)) else {
        return;
    };
    // The quad spans the chord from the tail end to the head: it grows out of the entry point
    // while the object flies and retracts towards the head during the hold.
    let width = ((note_x - tx).hypot(note_y - ty)).min(note.body_visible_px);
    if width <= 1.0 {
        return;
    }
    push_sprite_rotated(
        out,
        (note_x + tx) * 0.5,
        (note_y + ty) * 0.5,
        sprite.w as f32 * scale,
        width,
        sprite,
        skin.atlas_w,
        skin.atlas_h,
        [1.0, 1.0, 1.0, alpha],
        surface_srgb,
        angle,
    );
    let _ = (ux, uy);
}

/// Draw a straight body piece between two screen points, rotated onto the piece's direction.
/// The striped body textures are uniform along their long axis, so stretching keeps the
/// stripes intact no matter how long the piece is. Only the across-track width follows the
/// object-size factor; the length is a time measure.
#[allow(clippy::too_many_arguments)]
fn push_body_piece(
    out: &mut Vec<Instance>,
    from: (f32, f32),
    to: (f32, f32),
    sprite: &Sprite,
    skin: &Skin,
    surface_srgb: bool,
    alpha: f32,
    scale: f32,
) {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let length = dx.hypot(dy);
    if length <= 1.0 {
        return;
    }
    push_sprite_rotated(
        out,
        (from.0 + to.0) * 0.5,
        (from.1 + to.1) * 0.5,
        sprite.w as f32 * scale,
        length,
        sprite,
        skin.atlas_w,
        skin.atlas_h,
        [1.0, 1.0, 1.0, alpha],
        surface_srgb,
        dx.atan2(dy),
    );
}

/// Switch-long body: the head plus the milestone chain along its own trail. Segments between
/// consecutive chain positions alternate on/off starting from on at the head; each segment is
/// its own rotated quad, so the purple off parts show exactly where the arcade shows them and
/// the body can bend through sway points. Every visible boundary circle is drawn on top of
/// its joint: the circle at switch point `i` displays the state of the segment it enters —
/// off (X) for even indices, on for odd ones. Circles still pinned at the entry overlap the
/// leading circle and are skipped.
///
/// The last milestone is the tail end. When the final segment is on (an odd number of switch
/// points, so the player is still holding when the note ends) the tail needs no release
/// marker: the arcade draws the yellow semicircle cap there instead of a boundary circle.
/// When the final segment is off the tail end is a re-press moment and keeps its on circle.
fn push_switch_body(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: &Skin,
    surface_srgb: bool,
    scale: f32,
) {
    let Some(on) = skin
        .role("switch_body_on")
        .or_else(|| skin.sprites.get("swich_long_body_on"))
    else {
        return;
    };
    let Some(off) = skin
        .role("switch_body_off")
        .or_else(|| skin.sprites.get("swich_long_body_off"))
    else {
        return;
    };
    let Some(on_circle) = skin
        .role("switch_head_on")
        .or_else(|| skin.sprites.get("swich_on"))
    else {
        return;
    };
    let Some(off_circle) = skin
        .role("switch_head_off")
        .or_else(|| skin.sprites.get("swich_off_00"))
    else {
        return;
    };
    let alpha = body_alpha(note);
    let head = note_position(note);
    let mut chain: Vec<(f32, f32)> = vec![head];
    chain.extend(note.switch_chain.iter().copied());
    // The gold/purple stripes are structural and present from the moment the body exists;
    // alpha carries the judgement state. Unjudged segments draw translucent, a kept action
    // lights them up, and the lighting cascades: a failed re-press means the player was not
    // holding at all, so every later release is failed as well and the rest of the body
    // never lights. (User-verified arcade behaviour, 2026-11-27.)
    let mut lit = note.head_kept;
    let mut piece_alphas: Vec<f32> = Vec::new();
    for i in 0..chain.len().saturating_sub(1) {
        let state = if i == 0 {
            lit
        } else {
            match note.switch_point_kept.get(i - 1).copied().flatten() {
                Some(true) => {
                    lit = Some(true);
                    lit
                }
                Some(false) => {
                    lit = Some(false);
                    lit
                }
                None => lit,
            }
        };
        let factor = match state {
            Some(true) => 1.0,
            Some(false) => 0.31,
            None => 0.57,
        };
        piece_alphas.push(alpha * factor);
    }
    for (i, pair) in chain.windows(2).enumerate() {
        let sprite = if i.is_multiple_of(2) { on } else { off };
        push_body_piece(
            out,
            pair[0],
            pair[1],
            sprite,
            skin,
            surface_srgb,
            piece_alphas.get(i).copied().unwrap_or(alpha),
            scale,
        );
    }
    let tail_index = note.switch_marks.len().saturating_sub(1);
    let on_final = !note.switch_points.is_empty() && note.switch_points.len() % 2 == 1;
    if on_final {
        let tail_alpha = piece_alphas.last().copied().unwrap_or(alpha);
        push_switch_tail_cap(out, note, head, skin, surface_srgb, tail_alpha, scale);
    }
    let head_tint = if note.waiting { 0.72 } else { 1.0 };
    let mut last_drawn: Option<(f32, f32)> = None;
    for (i, mark) in note.switch_marks.iter().enumerate() {
        // The on-final tail end carries the semicircle cap instead of a circle.
        if on_final && i == tail_index {
            continue;
        }
        let Some((mx, my)) = mark else { continue };
        // Unspawned points sit exactly on the leading entry-clamped circle; draw only the
        // first circle of a coincident run. The head sprite is drawn after this body, so a
        // circle overlapping the head hides underneath and needs no skip of its own.
        if let Some((px, py)) = last_drawn {
            if (px - mx).hypot(py - my) <= 1.0 {
                continue;
            }
        }
        last_drawn = Some((*mx, *my));
        let sprite = if i.is_multiple_of(2) {
            off_circle
        } else {
            on_circle
        };
        push_sprite(
            out,
            *mx,
            *my,
            sprite.w as f32 * scale,
            sprite.h as f32 * scale,
            sprite,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, head_tint],
            surface_srgb,
        );
    }
}

/// The semicircle cap closing an on-final switch-long body: the same `long_tail_switch` sprite
/// pair the arcade draws at the tail end of a held switch note, rotated onto the final
/// segment's direction. The tail end of a switch long is the last milestone, which coincides
/// with the body's clamped tail end.
fn push_switch_tail_cap(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    head: (f32, f32),
    skin: &Skin,
    surface_srgb: bool,
    alpha: f32,
    scale: f32,
) {
    if note.body_visible_px <= 1.0 {
        return;
    }
    let Some(&(tx, ty)) = note.switch_chain.last() else {
        return;
    };
    let tail_role = if note.top {
        "switch_tail_top"
    } else if note.local {
        "switch_tail_local"
    } else {
        "switch_tail_opponent"
    };
    let bg_role = if note.top {
        "switch_tail_bg_top"
    } else if note.local {
        "switch_tail_bg_local"
    } else {
        "switch_tail_bg_opponent"
    };
    let tail = skin
        .role(tail_role)
        .or_else(|| skin.sprites.get("long_tail_switch"));
    let tail_bg = skin
        .role(bg_role)
        .or_else(|| skin.sprites.get("long_tail_bg_switch"));
    // The cap dome faces out of the body, along the final segment direction (previous
    // milestone towards the tail). The rotation that faces the dome along a direction
    // (dx, dy) is atan2(-dx, -dy): sprite-up (0, -1) maps to (-sin, -cos) in the shader's
    // rotation matrix, so the plain direction atan2 would face the dome back into the
    // body. Falls back to the overall chord when the milestones have not separated yet;
    // the chord points tail-to-head, which already is the correct tail-cap angle.
    let angle = if note.switch_chain.len() >= 2 {
        let &(px, py) = &note.switch_chain[note.switch_chain.len() - 2];
        let dx = tx - px;
        let dy = ty - py;
        if dx.hypot(dy) > 1.0 {
            (-dx).atan2(-dy)
        } else {
            body_chord(note, head).1
        }
    } else {
        body_chord(note, head).1
    };
    let tint = [1.0, 1.0, 1.0, alpha];
    if let Some(bg) = tail_bg {
        push_sprite_rotated(
            out,
            tx,
            ty,
            bg.w as f32 * scale,
            bg.h as f32 * scale,
            bg,
            skin.atlas_w,
            skin.atlas_h,
            tint,
            surface_srgb,
            angle,
        );
    }
    if let Some(cap) = tail {
        push_sprite_rotated(
            out,
            tx,
            ty,
            cap.w as f32 * scale,
            cap.h as f32 * scale,
            cap,
            skin.atlas_w,
            skin.atlas_h,
            tint,
            surface_srgb,
            angle,
        );
    }
}

fn body_alpha(note: &SceneNote) -> f32 {
    if note.waiting {
        0.72
    } else if note.body_failed {
        0.42
    } else {
        0.96
    }
}

fn push_note(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    surface_srgb: bool,
    skin: Option<&Skin>,
    scale: f32,
    simul: Option<MultiFx>,
) {
    let mut textured = false;
    if let Some(skin) = skin {
        textured = push_textured_note(out, note, skin, surface_srgb, scale);
    }
    if textured {
        push_douji_ring(out, note, skin, surface_srgb, scale, simul);
        return;
    }

    let mut color = note_color(note.kind, note.top, note.local);
    if note.waiting {
        color[3] *= 0.72;
    }
    if note.body_steps > 0 && note.body_visible_px > 1.0 {
        let mut body = color;
        body[0] *= 0.62;
        body[1] *= 0.62;
        body[2] *= 0.62;
        body[3] *= 0.42;
        // The body width follows the object size; the length is a time measure and never scales.
        let width = 92.0 * scale;
        let (note_x, note_y) = note_position(note);
        // The body's head end is capped underneath the head circle, like the skin sprites.
        push_rect(
            out,
            note_x,
            note_y,
            width,
            width,
            width / 2.0,
            [color[0], color[1], color[2], body_alpha(note) * 0.62],
            surface_srgb,
        );
        if note.kind == 4 {
            // Geometric twin of `push_switch_body`: alternating segments along the milestone
            // chain, boundary circles as solid dots at the visible joints. An on-final tail
            // end drops its dot and closes the last segment with a rounded cap instead. The
            // alpha cascade mirrors the textured path: unjudged translucent, kept lit,
            // failed dark.
            let on_final = !note.switch_points.is_empty() && note.switch_points.len() % 2 == 1;
            let tail_index = note.switch_marks.len().saturating_sub(1);
            let mut chain: Vec<(f32, f32)> = vec![(note_x, note_y)];
            chain.extend(note.switch_chain.iter().copied());
            let mut lit = note.head_kept;
            for (i, pair) in chain.windows(2).enumerate() {
                let dx = pair[1].0 - pair[0].0;
                let dy = pair[1].1 - pair[0].1;
                let length = dx.hypot(dy);
                if length <= 1.0 {
                    continue;
                }
                if i >= 1 {
                    if let Some(kept) = note.switch_point_kept.get(i - 1).copied().flatten() {
                        lit = Some(kept);
                    }
                }
                let factor = match lit {
                    Some(true) => 1.0,
                    Some(false) => 0.31,
                    None => 0.57,
                };
                let mut segment = body;
                if !i.is_multiple_of(2) {
                    segment[0] *= 0.58;
                    segment[1] *= 0.58;
                    segment[2] *= 0.58;
                }
                segment[3] = body_alpha(note) * factor;
                let cap = if on_final && i + 2 == chain.len() {
                    width / 2.0
                } else {
                    10.0
                };
                push_rotated_rect(
                    out,
                    (pair[0].0 + pair[1].0) * 0.5,
                    (pair[0].1 + pair[1].1) * 0.5,
                    width,
                    length,
                    cap,
                    segment,
                    surface_srgb,
                    dx.atan2(dy),
                );
            }
            let mut last_drawn: Option<(f32, f32)> = None;
            for (i, mark) in note.switch_marks.iter().enumerate() {
                if on_final && i == tail_index {
                    continue;
                }
                let Some(mark) = mark else { continue };
                if let Some((px, py)) = last_drawn {
                    if (px - mark.0).hypot(py - mark.1) <= 1.0 {
                        continue;
                    }
                }
                last_drawn = Some(*mark);
                push_rect(
                    out,
                    mark.0,
                    mark.1,
                    56.0 * scale,
                    56.0 * scale,
                    28.0 * scale,
                    [color[0], color[1], color[2], body_alpha(note)],
                    surface_srgb,
                );
            }
        } else if let Some((tx, ty)) = clamped_tail_end(note, (note_x, note_y)) {
            let dx = note_x - tx;
            let dy = note_y - ty;
            let length = dx.hypot(dy);
            if length > 1.0 {
                push_rotated_rect(
                    out,
                    (note_x + tx) * 0.5,
                    (note_y + ty) * 0.5,
                    width,
                    length,
                    10.0,
                    body,
                    surface_srgb,
                    dx.atan2(dy),
                );
                push_rotated_rect(
                    out,
                    tx,
                    ty,
                    64.0 * scale,
                    32.0 * scale,
                    14.0 * scale,
                    [
                        body[0] * 0.86,
                        body[1] * 0.86,
                        body[2] * 0.86,
                        body_alpha(note),
                    ],
                    surface_srgb,
                    dx.atan2(dy),
                );
            }
        }
    }
    // The exported arcade heads are 72x72 for taps, slides, long notes and switch notes. The
    // slide's wider judgement rectangle is an input rule, so it does not widen the sprite;
    // neither does `isset` — wide notes fly as ordinary round notes in the original game.
    let (w, h, r) = match note.kind {
        1 | 3 | 4 => (72.0, 72.0, 20.0),
        _ => (72.0, 72.0, 16.0),
    };
    let head_scale = scale * if note.top { 0.88 } else { 1.0 };
    push_rect(
        out,
        note_position(note).0,
        note_position(note).1,
        w * head_scale,
        h * head_scale,
        r * head_scale,
        color,
        surface_srgb,
    );
    // A small bright core makes simultaneous notes readable at a glance.
    let core = if note.gold {
        [1.0, 0.82, 0.18, 0.95]
    } else {
        [1.0, 1.0, 1.0, if note.local { 0.55 } else { 0.18 }]
    };
    push_rect(
        out,
        note_position(note).0,
        note_position(note).1,
        w * head_scale * 0.22,
        h.min(w) * head_scale * 0.22,
        4.0,
        core,
        surface_srgb,
    );
    push_douji_ring(out, note, None, surface_srgb, scale, simul);
}
