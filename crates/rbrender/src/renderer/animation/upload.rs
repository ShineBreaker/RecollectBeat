use super::*;

// On wasm32, wgpu bind groups are single-threaded (not Send/Sync), so Arc only shares them locally.
#[cfg_attr(target_arch = "wasm32", allow(clippy::arc_with_non_send_sync))]
fn upload_atlas_texture(
    renderer: &crate::renderer::Renderer,
    plan: &AtlasPlan,
    sampler: &wgpu::Sampler,
    label: &str,
) -> Arc<wgpu::BindGroup> {
    let texture = renderer.device.create_texture_with_data(
        &renderer.queue,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: plan.width,
                height: plan.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: if renderer.surface_srgb.is_srgb() {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &plan.pixels,
    );
    Arc::new(crate::renderer::create_bind_group(
        &renderer.device,
        &renderer.bind_group_layout,
        &renderer.globals,
        sampler,
        &texture.create_view(&Default::default()),
        &renderer.lettering,
        &renderer.white_view,
    ))
}

// The importers share each decoded image across clips in the same archive.
// Hold the corresponding GPU binding once per image during this upload. The
// assets keep every Arc alive until the cache is dropped, also on failure.
pub(in crate::renderer) fn upload_layers(
    renderer: &crate::renderer::Renderer,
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
        crate::renderer::create_bind_group(
            device,
            &renderer.bind_group_layout,
            &renderer.globals,
            sampler,
            &texture.create_view(&Default::default()),
            &renderer.lettering,
            &renderer.white_view,
        )
    };
    let white = bind(
        &crate::renderer::create_white_texture(device, &renderer.queue),
        &nearest,
    );
    let mut images = HashMap::new();
    let mut bindings = HashMap::new();
    let mut groups: BTreeMap<(Option<&'static str>, TextureFilter), Vec<Role>> = BTreeMap::new();
    let mut fallback = Vec::new();
    for (&role, asset) in assets {
        // External gauge widgets sample the CPU clip; never allocate a field
        // pipeline or GPU texture for these roles.
        if role.slot() == "hud.style" || !include(role) {
            continue;
        }
        let animation = &asset.animation;
        if animation.frame_count() == 0 || animation.textures.len() != asset.images.len() {
            return Err("invalid animation texture or frame count".into());
        }
        let archive = crate::animation::BINDINGS
            .iter()
            .find(|(bound, _, _)| *bound == role)
            .map(|(_, archive, _)| *archive);
        if animation.frame_textures.is_empty() && archive.is_some() {
            groups
                .entry((archive, role.texture_filter()))
                .or_default()
                .push(role);
        } else {
            fallback.push(role);
        }
    }

    for ((_, filter), roles) in groups {
        let sampler = if filter.is_linear() {
            &renderer.sampler
        } else {
            &nearest
        };
        let clips: Vec<SharedClip<'_>> = roles
            .iter()
            .map(|&role| {
                let asset = &assets[&role];
                SharedClip {
                    role,
                    vertices: &asset.animation.vertices,
                    draws: &asset.animation.draws,
                    ranges: asset.animation.frames.frame_ranges().cloned().collect(),
                    images: &asset.images,
                }
            })
            .collect();
        let Some((plan, geometry)) = build_shared_atlas(
            &clips,
            device.limits().max_texture_dimension_2d,
            ATLAS_PIXEL_BUDGET,
        ) else {
            fallback.extend(roles);
            continue;
        };
        let bind_group = upload_atlas_texture(renderer, &plan, sampler, "AFP archive atlas");
        log::info!(
            "AFP archive atlas: {}x{} px ({:.1} MiB), {} regions, shared by {} roles",
            plan.width,
            plan.height,
            f64::from(plan.width) * f64::from(plan.height) * 4.0 / (1024.0 * 1024.0),
            plan.regions.len(),
            geometry.len(),
        );
        for (role, geometry) in geometry {
            let asset = &assets[&role];
            let animation = &asset.animation;
            let contents = bytemuck::cast_slice(&geometry.vertices);
            let atlas_vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("AFP atlas frames"),
                contents: if contents.is_empty() {
                    &[0; 4]
                } else {
                    contents
                },
                usage: wgpu::BufferUsages::VERTEX,
            });
            layers.insert(
                role as u32,
                AnimationLayer::upload(
                    device,
                    animation,
                    vec![white.clone()],
                    Some(AtlasLayer {
                        bind_group: Arc::clone(&bind_group),
                        vertices: atlas_vertices,
                        source_vertices: geometry.vertices,
                        draws: geometry.draws,
                        frame_ranges: geometry.frames,
                    }),
                ),
            );
        }
    }

    for role in fallback {
        let asset = &assets[&role];
        let animation = &asset.animation;
        let filter = role.texture_filter();
        let sampler = if filter.is_linear() {
            &renderer.sampler
        } else {
            &nearest
        };
        let atlas = upload_atlas(renderer, role, animation, &asset.images, sampler);
        let mut textures = Vec::with_capacity(if atlas.is_some() {
            1
        } else {
            asset.images.len() + 1
        });
        // An atlas covers every frame range `sample_key` can produce, so the per-image
        // textures are dead weight on GPU memory when a role uses one. Only roles without an
        // atlas (dynamic frame slots or over-limit images) upload per-image textures.
        if atlas.is_none() {
            for image in &asset.images {
                let key = Arc::as_ptr(image);
                let texture = match images.entry(key) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => entry.insert(upload_image(renderer, image)?),
                };
                let group = bindings
                    .entry((key, filter))
                    .or_insert_with(|| bind(texture, sampler));
                textures.push(group.clone());
            }
        }
        textures.push(white.clone());
        layers.insert(
            role as u32,
            AnimationLayer::upload(device, animation, textures, atlas),
        );
    }
    Ok(layers)
}

pub(in crate::renderer) fn upload_preview(
    renderer: &crate::renderer::Renderer,
    animation: &crate::animation::Animation,
    images: &[Arc<AnimationImage>],
    filter: TextureFilter,
) -> Result<AnimationLayer, String> {
    if animation.frame_count() == 0 || animation.textures.len() != images.len() {
        return Err("invalid animation texture or frame count".into());
    }
    let device = &renderer.device;
    let nearest = device.create_sampler(&wgpu::SamplerDescriptor::default());
    let sampler = if filter.is_linear() {
        &renderer.sampler
    } else {
        &nearest
    };
    let bind = |texture: &wgpu::Texture| {
        crate::renderer::create_bind_group(
            device,
            &renderer.bind_group_layout,
            &renderer.globals,
            sampler,
            &texture.create_view(&Default::default()),
            &renderer.lettering,
            &renderer.white_view,
        )
    };
    let mut textures = Vec::with_capacity(images.len() + 1);
    for image in images {
        textures.push(bind(&upload_image(renderer, image)?));
    }
    textures.push(bind(&crate::renderer::create_white_texture(
        device,
        &renderer.queue,
    )));
    Ok(AnimationLayer::upload(device, animation, textures, None))
}

impl AnimationLayer {
    fn upload(
        device: &wgpu::Device,
        animation: &crate::animation::Animation,
        textures: Vec<wgpu::BindGroup>,
        atlas: Option<AtlasLayer>,
    ) -> Self {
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
        Self {
            frame_textures: animation.frame_textures.clone(),
            origin: animation.origin,
            textures,
            vertices,
            draws: animation.draws.clone(),
            frames: animation.frames.clone(),
            size: animation.size,
            atlas,
        }
    }
}

fn upload_image(
    renderer: &crate::renderer::Renderer,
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
            format: if renderer.surface_srgb.is_srgb() {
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

fn upload_atlas(
    renderer: &crate::renderer::Renderer,
    role: Role,
    animation: &crate::animation::Animation,
    images: &[Arc<AnimationImage>],
    sampler: &wgpu::Sampler,
) -> Option<AtlasLayer> {
    if !animation.frame_textures.is_empty() {
        log::debug!("AFP role {role:?}: per-image draws (dynamic frame slots)");
        return None;
    }
    let ranges: Vec<Range<usize>> = animation.frames.frame_ranges().cloned().collect();
    let build = match build_atlas(
        &animation.vertices,
        &animation.draws,
        &ranges,
        images,
        renderer.device.limits().max_texture_dimension_2d,
        ATLAS_PIXEL_BUDGET,
    ) {
        Some(build) => build,
        None => {
            log::debug!("AFP role {role:?}: per-image draws (atlas unsupported or over limits)");
            return None;
        }
    };
    let bind_group = upload_atlas_texture(renderer, &build.plan, sampler, "AFP atlas");
    let contents = bytemuck::cast_slice(&build.vertices);
    let vertices = renderer
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("AFP atlas frames"),
            contents: if contents.is_empty() {
                &[0; 4]
            } else {
                contents
            },
            usage: wgpu::BufferUsages::VERTEX,
        });
    log::debug!(
        "AFP atlas {role:?}: {}x{} px, {} regions, {} draws in {} frames -> {} draws",
        build.plan.width,
        build.plan.height,
        build.plan.regions.len(),
        animation.draws.len(),
        build.frames.len(),
        build.draws.len(),
    );
    Some(AtlasLayer {
        bind_group,
        vertices,
        source_vertices: build.vertices,
        draws: build.draws,
        frame_ranges: build.frames,
    })
}
