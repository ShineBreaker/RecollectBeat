use crate::animation::{
    AnimationAssets, AnimationFrames, AnimationImage, Blend, Draw, Role, Vertex,
};
use std::collections::{hash_map::Entry, BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;
use wgpu::util::DeviceExt;

use crate::TextureFilter;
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

const ATLAS_BORDER: u32 = 1;
/// A single role atlas is capped well below common 8K texture limits. Roles above it keep the
/// existing per-image path rather than spilling into a second bind group.
const ATLAS_PIXEL_BUDGET: u64 = 16 * 1024 * 1024;
const WHITE_PIXEL: [u8; 4] = [255; 4];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum AtlasKey {
    Image(usize),
    White,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct AtlasRegion {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

struct AtlasInput<'a> {
    key: AtlasKey,
    width: u32,
    height: u32,
    pixels: &'a [u8],
}

struct AtlasPlan {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    regions: BTreeMap<AtlasKey, AtlasRegion>,
}

struct AtlasBuild {
    vertices: Vec<Vertex>,
    draws: Vec<Draw>,
    frames: BTreeMap<(usize, usize), Range<usize>>,
    plan: AtlasPlan,
}

struct AtlasUsage {
    frames: BTreeMap<(usize, usize), Range<usize>>,
    images: BTreeSet<usize>,
    white: bool,
}

struct AtlasGeometry {
    vertices: Vec<Vertex>,
    draws: Vec<Draw>,
    frames: BTreeMap<(usize, usize), Range<usize>>,
}

pub(super) struct AtlasLayer {
    pub(super) bind_group: Arc<wgpu::BindGroup>,
    vertices: wgpu::Buffer,
    /// Remapped CPU vertices kept for frame-coherent batching.
    pub(super) source_vertices: Vec<Vertex>,
    pub(super) draws: Vec<Draw>,
    pub(super) frame_ranges: BTreeMap<(usize, usize), Range<usize>>,
}

pub(super) struct AnimationLayer {
    frame_textures: BTreeMap<crate::animation::FrameSlot, Vec<usize>>,
    pub origin: [f32; 2],
    textures: Vec<wgpu::BindGroup>,
    vertices: wgpu::Buffer,
    draws: Vec<Draw>,
    pub(super) frames: AnimationFrames,
    pub size: [f32; 2],
    pub(super) atlas: Option<AtlasLayer>,
}

impl AnimationLayer {
    /// Visit every texture bind group this layer can draw with, for pipeline warm-up.
    pub(super) fn for_each_bind_group(&self, mut visit: impl FnMut(&wgpu::BindGroup)) {
        if let Some(atlas) = &self.atlas {
            visit(atlas.bind_group.as_ref());
        }
        for texture in &self.textures {
            visit(texture);
        }
    }
}

fn ceil_sqrt(value: u64) -> u64 {
    let root = value.isqrt();
    if root * root == value {
        root
    } else {
        root + 1
    }
}

/// Shelf-pack images into one atlas, replicating one border texel on every side. The interior
/// UVs map through `AtlasRegion`; the border keeps linear filtering equal to clamp-to-edge.
fn pack_atlas(inputs: &[AtlasInput<'_>], max_dimension: u32, max_pixels: u64) -> Option<AtlasPlan> {
    if inputs.is_empty() || max_dimension <= 2 * ATLAS_BORDER {
        return None;
    }
    let mut cells = Vec::with_capacity(inputs.len());
    let mut area = 0u64;
    let mut widest = 0u32;
    for input in inputs {
        if input.width == 0
            || input.height == 0
            || u64::from(input.width) * u64::from(input.height) * 4 != input.pixels.len() as u64
        {
            return None;
        }
        let cell_width = input.width.checked_add(2 * ATLAS_BORDER)?;
        let cell_height = input.height.checked_add(2 * ATLAS_BORDER)?;
        if cell_width > max_dimension || cell_height > max_dimension {
            return None;
        }
        area = area.checked_add(u64::from(cell_width) * u64::from(cell_height))?;
        widest = widest.max(cell_width);
        cells.push((input, cell_width, cell_height));
    }
    cells.sort_by(|left, right| {
        right
            .2
            .cmp(&left.2)
            .then_with(|| right.1.cmp(&left.1))
            .then_with(|| left.0.key.cmp(&right.0.key))
    });

    let target =
        u32::try_from(ceil_sqrt(area).min(u64::from(max_dimension))).unwrap_or(max_dimension);
    let width = widest.max(target);
    let (mut x, mut y, mut shelf_height) = (0u32, 0u32, 0u32);
    let mut regions = BTreeMap::new();
    for (input, cell_width, cell_height) in cells {
        if x.checked_add(cell_width)? > width {
            y = y.checked_add(shelf_height)?;
            x = 0;
            shelf_height = 0;
        }
        if x.checked_add(cell_width)? > width {
            return None;
        }
        let region = AtlasRegion {
            x: x + ATLAS_BORDER,
            y: y + ATLAS_BORDER,
            width: input.width,
            height: input.height,
        };
        if regions.insert(input.key, region).is_some() {
            return None;
        }
        x += cell_width;
        shelf_height = shelf_height.max(cell_height);
    }
    let height = y.checked_add(shelf_height)?;
    if height > max_dimension || u64::from(width) * u64::from(height) > max_pixels {
        return None;
    }

    let mut pixels = vec![0u8; usize::try_from(u64::from(width) * u64::from(height) * 4).ok()?];
    for input in inputs {
        let region = regions.get(&input.key).copied()?;
        let origin_x = region.x - ATLAS_BORDER;
        let origin_y = region.y - ATLAS_BORDER;
        for py in 0..region.height + 2 * ATLAS_BORDER {
            let source_y = py.saturating_sub(ATLAS_BORDER).min(region.height - 1);
            for px in 0..region.width + 2 * ATLAS_BORDER {
                let source_x = px.saturating_sub(ATLAS_BORDER).min(region.width - 1);
                let source = ((source_y * region.width + source_x) * 4) as usize;
                let destination = (((origin_y + py) * width + origin_x + px) * 4) as usize;
                pixels[destination..destination + 4]
                    .copy_from_slice(&input.pixels[source..source + 4]);
            }
        }
    }
    Some(AtlasPlan {
        width,
        height,
        pixels,
        regions,
    })
}

fn atlas_uv(region: AtlasRegion, atlas: (u32, u32), uv: [f32; 2]) -> [f32; 2] {
    [
        (region.x as f32 + uv[0] * region.width as f32) / atlas.0 as f32,
        (region.y as f32 + uv[1] * region.height as f32) / atlas.1 as f32,
    ]
}

fn analyze_atlas(
    vertices: &[Vertex],
    draws: &[Draw],
    frame_ranges: &[Range<usize>],
    image_count: usize,
) -> Option<AtlasUsage> {
    if draws.iter().any(|draw| draw.frame_slot.is_some()) {
        return None;
    }
    let mut frames = BTreeMap::new();
    for range in frame_ranges {
        if range.start > range.end || range.end > draws.len() {
            return None;
        }
        frames
            .entry((range.start, range.end))
            .or_insert_with(|| range.clone());
    }
    if frames.is_empty() {
        return None;
    }

    let mut images = BTreeSet::new();
    let mut white = false;
    for &(start, end) in frames.keys() {
        for draw in &draws[start..end] {
            if draw.vertices.start == draw.vertices.end {
                continue;
            }
            let first = draw.vertices.start as usize;
            let last = draw.vertices.end as usize;
            if first > last || last > vertices.len() {
                return None;
            }
            for vertex in &vertices[first..last] {
                if !vertex
                    .uv
                    .iter()
                    .all(|coordinate| coordinate.is_finite() && (0.0..=1.0).contains(coordinate))
                {
                    return None;
                }
            }
            match draw.texture {
                Some(index) if index < image_count => {
                    images.insert(index);
                }
                Some(_) => return None,
                None => white = true,
            }
        }
    }
    if images.is_empty() && !white {
        return None;
    }
    Some(AtlasUsage {
        frames,
        images,
        white,
    })
}

fn remap_atlas(
    vertices: &[Vertex],
    draws: &[Draw],
    usage: &AtlasUsage,
    plan: &AtlasPlan,
    map_image: impl Fn(usize) -> Option<usize>,
) -> Option<AtlasGeometry> {
    let mut remapped = vertices.to_vec();
    let mut atlas_draws: Vec<Draw> = Vec::new();
    let mut mapped_frames = BTreeMap::new();
    let mut remapped_draws = vec![false; draws.len()];
    for &(start, end) in usage.frames.keys() {
        let first = atlas_draws.len();
        let mut blend = Blend::Normal;
        for (offset, draw) in draws[start..end].iter().enumerate() {
            if !matches!(draw.blend, Blend::KeepPrevious) {
                blend = draw.blend;
            }
            if draw.vertices.start == draw.vertices.end {
                continue;
            }
            let key = match draw.texture {
                Some(texture) => AtlasKey::Image(map_image(texture)?),
                None => AtlasKey::White,
            };
            let region = *plan.regions.get(&key)?;
            let index = start + offset;
            if !remapped_draws[index] {
                let first_vertex = draw.vertices.start as usize;
                let last_vertex = draw.vertices.end as usize;
                for vertex in &mut remapped[first_vertex..last_vertex] {
                    vertex.uv = atlas_uv(region, (plan.width, plan.height), vertex.uv);
                }
                remapped_draws[index] = true;
            }
            if atlas_draws.len() > first {
                if let Some(last) = atlas_draws.last_mut() {
                    if last.blend == blend && last.vertices.end == draw.vertices.start {
                        last.vertices.end = draw.vertices.end;
                        continue;
                    }
                }
            }
            atlas_draws.push(Draw {
                vertices: draw.vertices.clone(),
                texture: None,
                frame_slot: None,
                blend,
            });
        }
        mapped_frames.insert((start, end), first..atlas_draws.len());
    }
    Some(AtlasGeometry {
        vertices: remapped,
        draws: atlas_draws,
        frames: mapped_frames,
    })
}

fn build_atlas(
    vertices: &[Vertex],
    draws: &[Draw],
    frame_ranges: &[Range<usize>],
    images: &[Arc<AnimationImage>],
    max_dimension: u32,
    max_pixels: u64,
) -> Option<AtlasBuild> {
    let usage = analyze_atlas(vertices, draws, frame_ranges, images.len())?;
    let mut inputs = Vec::with_capacity(usage.images.len() + usize::from(usage.white));
    for &index in &usage.images {
        let image = &images[index];
        inputs.push(AtlasInput {
            key: AtlasKey::Image(index),
            width: image.width,
            height: image.height,
            pixels: &image.pixels,
        });
    }
    if usage.white {
        inputs.push(AtlasInput {
            key: AtlasKey::White,
            width: 1,
            height: 1,
            pixels: &WHITE_PIXEL,
        });
    }
    let plan = pack_atlas(&inputs, max_dimension, max_pixels)?;
    let geometry = remap_atlas(vertices, draws, &usage, &plan, Some)?;
    Some(AtlasBuild {
        vertices: geometry.vertices,
        draws: geometry.draws,
        frames: geometry.frames,
        plan,
    })
}

struct SharedClip<'a> {
    role: Role,
    vertices: &'a [Vertex],
    draws: &'a [Draw],
    ranges: Vec<Range<usize>>,
    images: &'a [Arc<AnimationImage>],
}

fn build_shared_atlas(
    clips: &[SharedClip<'_>],
    max_dimension: u32,
    max_pixels: u64,
) -> Option<(AtlasPlan, Vec<(Role, AtlasGeometry)>)> {
    let mut image_map: HashMap<*const AnimationImage, usize> = HashMap::new();
    let mut inputs = Vec::new();
    let mut usages = Vec::with_capacity(clips.len());
    let mut white = false;
    for clip in clips {
        let usage = analyze_atlas(clip.vertices, clip.draws, &clip.ranges, clip.images.len())?;
        for &index in &usage.images {
            let ptr = Arc::as_ptr(&clip.images[index]);
            if let Entry::Vacant(entry) = image_map.entry(ptr) {
                let slot = inputs.len();
                entry.insert(slot);
                let image = &clip.images[index];
                inputs.push(AtlasInput {
                    key: AtlasKey::Image(slot),
                    width: image.width,
                    height: image.height,
                    pixels: &image.pixels,
                });
            }
        }
        white |= usage.white;
        usages.push(usage);
    }
    if usages.is_empty() {
        return None;
    }
    if white {
        inputs.push(AtlasInput {
            key: AtlasKey::White,
            width: 1,
            height: 1,
            pixels: &WHITE_PIXEL,
        });
    }
    let plan = pack_atlas(&inputs, max_dimension, max_pixels)?;
    let mut geometry = Vec::with_capacity(usages.len());
    for (clip, usage) in clips.iter().zip(usages.iter()) {
        let built = remap_atlas(clip.vertices, clip.draws, usage, &plan, |index| {
            image_map.get(&Arc::as_ptr(&clip.images[index])).copied()
        })?;
        geometry.push((clip.role, built));
    }
    Some((plan, geometry))
}

mod upload;
pub(super) use upload::{upload_layers, upload_preview};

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
        self.draw_instances(pass, pipelines, tick, colors, difficulty, 0..1);
    }

    /// Stable `(start, end)` of the authored draw list sampled for `tick`.
    pub(super) fn sample_key(&self, tick: i32) -> (usize, usize) {
        self.frames.sample_key(tick)
    }

    /// Draw the same authored frame for a contiguous run of instance-buffer slots.
    pub fn draw_instances(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &Pipelines,
        tick: i32,
        colors: (bool, bool),
        difficulty: rbviewer_core::Difficulty,
        instances: std::ops::Range<u32>,
    ) {
        let sampled = self.sample_key(tick);
        self.draw_sampled_instances(pass, pipelines, sampled, colors, difficulty, instances);
    }

    /// Draw an already sampled authored frame for a contiguous run of instance-buffer slots.
    pub(super) fn draw_sampled_instances(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &Pipelines,
        sampled: (usize, usize),
        colors: (bool, bool),
        difficulty: rbviewer_core::Difficulty,
        instances: std::ops::Range<u32>,
    ) {
        if let Some(atlas) = &self.atlas {
            if let Some(range) = atlas.frame_ranges.get(&sampled) {
                let draws = atlas.draws.get(range.clone()).unwrap_or(&[]);
                if !draws.is_empty() {
                    pass.set_vertex_buffer(0, atlas.vertices.slice(..));
                    pass.set_bind_group(0, atlas.bind_group.as_ref(), &[]);
                    let mut pipeline = None;
                    for draw in draws {
                        let mode = draw.blend.pipeline_index();
                        debug_assert!(mode < MODES.len(), "atlas draws keep a concrete blend");
                        if pipeline != Some(mode) {
                            pass.set_pipeline(&pipelines[mode]);
                            pipeline = Some(mode);
                        }
                        pass.draw(draw.vertices.clone(), instances.clone());
                    }
                }
                return;
            }
        }
        let mut blend = Blend::Normal;
        let mut active = None;
        let mut pending = 0..0;
        let Some(draws) = self.draws.get(sampled.0..sampled.1) else {
            return;
        };
        for draw in draws {
            let texture = if let Some(slot) = draw.frame_slot {
                let Some(i) = slot.variant(colors, difficulty) else {
                    continue;
                };
                let Some(&texture) = self.frame_textures.get(&slot).and_then(|set| set.get(i))
                else {
                    continue;
                };
                texture
            } else {
                draw.texture
                    .unwrap_or_else(|| self.textures.len().saturating_sub(1))
            };
            let Some(group) = self.textures.get(texture) else {
                continue;
            };
            if !matches!(draw.blend, Blend::KeepPrevious) {
                blend = draw.blend;
            }
            let state = (blend.pipeline_index(), texture);
            if active == Some(state) && pending.end == draw.vertices.start {
                pending.end = draw.vertices.end;
                continue;
            }
            if let Some((pipeline, image)) = active {
                pass.draw(pending, instances.clone());
                if pipeline != state.0 {
                    pass.set_pipeline(&pipelines[state.0]);
                }
                if image != texture {
                    pass.set_bind_group(0, group, &[]);
                }
            } else {
                pass.set_vertex_buffer(0, self.vertices.slice(..));
                pass.set_pipeline(&pipelines[state.0]);
                pass.set_bind_group(0, group, &[]);
            }
            active = Some(state);
            pending = draw.vertices.clone();
        }
        if active.is_some() {
            pass.draw(pending, instances);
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
            Blend::Normal | Blend::KeepPrevious => (SrcAlpha, OneMinusSrcAlpha, Add),
            Blend::Add => (SrcAlpha, One, Add),
            Blend::Multiply => (Zero, Src, Add),
            Blend::DoubleProduct => (Dst, Src, Add),
            Blend::ReverseSubtract => (SrcAlpha, One, ReverseSubtract),
            Blend::Lighten => (One, One, Max),
            Blend::Darken => (One, One, Min),
            Blend::Exclusion => (OneMinusDst, OneMinusSrc, Add),
        };
        let blend = BlendState {
            color: BlendComponent { src_factor, dst_factor, operation },
            alpha: BlendComponent::OVER,
        };
        let fragment = if matches!(mode, Blend::Multiply) { "fs_multiply" } else { "fs_main" };
        let buffers = [
            Some(VertexBufferLayout { array_stride: size_of::<Vertex>() as u64, step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32, 7 => Float32x2, 8 => Uint32] }),
            Some(VertexBufferLayout { array_stride: size_of::<super::instance_buffer::GpuInstance>() as u64, step_mode: VertexStepMode::Instance,
                attributes: &[
                    VertexAttribute { shader_location: 4, offset: std::mem::offset_of!(super::instance_buffer::GpuInstance, placement) as u64, format: VertexFormat::Float32x4 },
                    VertexAttribute { shader_location: 5, offset: std::mem::offset_of!(super::instance_buffer::GpuInstance, color_bounds) as u64, format: VertexFormat::Uint32x4 },
                    VertexAttribute { shader_location: 6, offset: std::mem::offset_of!(super::instance_buffer::GpuInstance, radius_transform) as u64, format: VertexFormat::Uint32x4 },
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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod projection_tests;
#[cfg(test)]
mod tests;
