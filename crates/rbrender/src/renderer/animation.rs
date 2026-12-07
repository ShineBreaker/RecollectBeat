use crate::animation::{AnimationAssets, AnimationFrames, AnimationImage, Blend, Draw, Vertex};
use std::collections::{hash_map::Entry, BTreeMap, HashMap};
use std::sync::Arc;
use wgpu::util::DeviceExt;

// The discriminants of the drawable modes index this table.
const MODES: [Blend; 8] = [
    Blend::Normal,
    Blend::Add,
    Blend::Multiply,
    Blend::DoubleProduct,
    Blend::ReverseSubtract,
    Blend::Lighten,
    Blend::Darken,
    Blend::Exclusion,
];
pub(super) type Pipelines = [wgpu::RenderPipeline; MODES.len()];

pub(super) struct AnimationLayer {
    frame_textures: BTreeMap<crate::animation::FrameSlot, Vec<usize>>,
    pub origin: [f32; 2],
    textures: Vec<wgpu::BindGroup>,
    vertices: wgpu::Buffer,
    draws: Vec<Draw>,
    pub(super) frames: AnimationFrames,
    pub size: [f32; 2],
}

// The importers share each decoded image across clips in the same archive.
// Hold the corresponding GPU binding once per image during this upload. The
// assets keep every Arc alive until the cache is dropped, also on failure.
pub(super) fn upload_layers(
    renderer: &super::Renderer,
    assets: &AnimationAssets,
    include: impl Fn(crate::animation::Role) -> bool,
) -> Result<BTreeMap<u32, AnimationLayer>, String> {
    let mut layers = BTreeMap::new();
    if assets.is_empty() {
        return Ok(layers);
    }
    let device = &renderer.device;
    let nearest = device.create_sampler(&wgpu::SamplerDescriptor::default());
    let bind = |texture: &wgpu::Texture, sampler: &wgpu::Sampler| {
        super::create_bind_group(
            device,
            &renderer.bind_group_layout,
            &renderer.globals,
            sampler,
            &texture.create_view(&Default::default()),
            &renderer.lettering,
        )
    };
    let white = bind(
        &super::create_white_texture(device, &renderer.queue),
        &nearest,
    );
    let mut images = HashMap::new();
    let mut bindings = HashMap::new();
    for (&role, asset) in assets {
        if !include(role) {
            continue;
        }
        let animation = &asset.animation;
        if animation.frame_count() == 0 || animation.textures.len() != asset.images.len() {
            return Err("invalid animation texture or frame count".into());
        }
        let mut textures = Vec::with_capacity(asset.images.len() + 1);
        let linear = role.linear_filter();
        let sampler = if linear { &renderer.sampler } else { &nearest };
        for image in &asset.images {
            let key = Arc::as_ptr(image);
            let texture = match images.entry(key) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(upload_image(renderer, image)?),
            };
            let group = bindings
                .entry((key, linear))
                .or_insert_with(|| bind(texture, sampler));
            textures.push(group.clone());
        }
        textures.push(white.clone());
        let contents = bytemuck::cast_slice(&animation.vertices);
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("AFP frames"),
            contents: if contents.is_empty() {
                &[0; 4]
            } else {
                contents
            },
            usage: wgpu::BufferUsages::VERTEX,
        });
        layers.insert(
            role as u32,
            AnimationLayer {
                frame_textures: animation.frame_textures.clone(),
                origin: animation.origin,
                textures,
                vertices,
                draws: animation.draws.clone(),
                frames: animation.frames.clone(),
                size: animation.size,
            },
        );
    }
    Ok(layers)
}

pub(super) fn upload_preview(
    renderer: &super::Renderer,
    animation: &crate::animation::Animation,
    images: &[Arc<AnimationImage>],
    linear: bool,
) -> Result<AnimationLayer, String> {
    if animation.frame_count() == 0 || animation.textures.len() != images.len() {
        return Err("invalid animation texture or frame count".into());
    }
    let device = &renderer.device;
    let nearest = device.create_sampler(&wgpu::SamplerDescriptor::default());
    let sampler = if linear { &renderer.sampler } else { &nearest };
    let bind = |texture: &wgpu::Texture| {
        super::create_bind_group(
            device,
            &renderer.bind_group_layout,
            &renderer.globals,
            sampler,
            &texture.create_view(&Default::default()),
            &renderer.lettering,
        )
    };
    let mut textures = Vec::with_capacity(images.len() + 1);
    for image in images {
        textures.push(bind(&upload_image(renderer, image)?));
    }
    textures.push(bind(&super::create_white_texture(device, &renderer.queue)));
    let contents = bytemuck::cast_slice(&animation.vertices);
    let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("AFP preview frames"),
        contents: if contents.is_empty() {
            &[0; 4]
        } else {
            contents
        },
        usage: wgpu::BufferUsages::VERTEX,
    });
    Ok(AnimationLayer {
        frame_textures: animation.frame_textures.clone(),
        origin: animation.origin,
        textures,
        vertices,
        draws: animation.draws.clone(),
        frames: animation.frames.clone(),
        size: animation.size,
    })
}

fn upload_image(
    renderer: &super::Renderer,
    image: &AnimationImage,
) -> Result<wgpu::Texture, String> {
    let limit = renderer.device.limits().max_texture_dimension_2d;
    if image.width == 0
        || image.height == 0
        || image.width > limit
        || image.height > limit
        || u64::from(image.width) * u64::from(image.height) * 4 != image.pixels.len() as u64
    {
        return Err("invalid animation texture dimensions".into());
    }
    Ok(renderer.device.create_texture_with_data(
        &renderer.queue,
        &wgpu::TextureDescriptor {
            label: Some("AFP image"),
            size: wgpu::Extent3d {
                width: image.width,
                height: image.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: if renderer.surface_srgb {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &image.pixels,
    ))
}

impl AnimationLayer {
    pub fn duration(&self) -> usize {
        self.frames.len()
    }

    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &Pipelines,
        tick: i32,
        colors: (bool, bool),
        difficulty: rbviewer_core::Difficulty,
    ) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        let mut blend = Blend::Normal;
        for draw in &self.draws[self.frames.sample(tick)] {
            let texture = if let Some(slot) = draw.frame_slot {
                let Some(i) = slot.variant(colors, difficulty) else {
                    continue;
                };
                self.frame_textures[&slot][i]
            } else {
                draw.texture.unwrap_or(self.textures.len() - 1)
            };
            if !matches!(draw.blend, Blend::KeepPrevious) {
                blend = draw.blend;
            }
            pass.set_pipeline(&pipelines[blend as usize]);
            pass.set_bind_group(0, &self.textures[texture], &[]);
            pass.draw(draw.vertices.clone(), 0..1);
        }
    }
}

pub(super) fn pipelines(renderer: &super::Renderer) -> Pipelines {
    use wgpu::*;
    let device = &renderer.device;
    let shader = device.create_shader_module(ShaderModuleDescriptor {
        label: Some("AFP triangles"),
        source: ShaderSource::Wgsl(include_str!("../animation.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("AFP layers"),
        bind_group_layouts: &[Some(&renderer.bind_group_layout)],
        immediate_size: 0,
    });
    use BlendFactor::{Dst, One, OneMinusDst, OneMinusSrc, OneMinusSrcAlpha, Src, SrcAlpha, Zero};
    use BlendOperation::{Add, Max, Min, ReverseSubtract};
    MODES.map(|mode| {
        let (src_factor, dst_factor, operation) = match mode {
            Blend::Normal => (SrcAlpha, OneMinusSrcAlpha, Add),
            Blend::Add => (SrcAlpha, One, Add),
            Blend::Multiply => (Zero, Src, Add),
            Blend::DoubleProduct => (Dst, Src, Add),
            Blend::ReverseSubtract => (SrcAlpha, One, ReverseSubtract),
            Blend::Lighten => (One, One, Max),
            Blend::Darken => (One, One, Min),
            Blend::Exclusion => (OneMinusDst, OneMinusSrc, Add),
            Blend::KeepPrevious => unreachable!("retains the active pipeline"),
        };
        let blend = BlendState {
            color: BlendComponent { src_factor, dst_factor, operation },
            alpha: BlendComponent::OVER,
        };
        let fragment = if matches!(mode, Blend::Multiply) { "fs_multiply" } else { "fs_main" };
        let buffers = [
            Some(VertexBufferLayout { array_stride: size_of::<Vertex>() as u64, step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 8 => Float32] }),
            Some(VertexBufferLayout { array_stride: size_of::<super::Instance>() as u64, step_mode: VertexStepMode::Instance,
                attributes: &[
                    VertexAttribute { shader_location: 4, offset: 0, format: VertexFormat::Float32x2 },
                    VertexAttribute { shader_location: 5, offset: 8, format: VertexFormat::Float32x2 },
                    VertexAttribute { shader_location: 6, offset: 16, format: VertexFormat::Float32x4 },
                    VertexAttribute { shader_location: 7, offset: 56, format: VertexFormat::Float32x2 },
                ] }),
        ];
        device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("AFP geometry"), layout: Some(&layout),
            vertex: VertexState { module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &buffers },
            fragment: Some(FragmentState { module: &shader, entry_point: Some(fragment), compilation_options: Default::default(),
                targets: &[Some(ColorTargetState { format: renderer.config.format, blend: Some(blend), write_mask: ColorWrites::ALL })] }),
            primitive: Default::default(), multisample: Default::default(), depth_stencil: None, multiview_mask: None, cache: None,
        })
    })
}
