use super::*;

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
        let limit = device.limits().max_texture_dimension_2d;
        let width = width.min(limit);
        let height = height.min(limit);
        let info = adapter.get_info();
        let backend = format!("{:?} / {}", info.backend, info.name);
        let diagnostics = DiagnosticsHandle::new(&device);

        let mut config = surface
            .get_default_config(adapter, width, height)
            .ok_or_else(|| RenderInitError::Surface("no usable configuration".into()))?;
        config.desired_maximum_frame_latency = 2;
        // The cabinet blends its 8-bit texture and vertex colors directly. A
        // linear UNORM attachment preserves that arithmetic. Some
        // presenters expose only an sRGB attachment.
        let unorm = config.format.remove_srgb_suffix();
        if surface.get_capabilities(adapter).formats.contains(&unorm) {
            config.format = unorm;
        }
        surface.configure(&device, &config);
        let surface_srgb = if config.format.is_srgb() {
            ColorSpace::Srgb
        } else {
            ColorSpace::Linear
        };
        let surface_format = format!("{:?}", config.format);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rbviewer quads"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../shader.wgsl"),
                    "\n",
                    include_str!("../reflec.wgsl")
                )
                .into(),
            ),
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rbviewer globals"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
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
                    array_stride: size_of::<GpuInstance>() as u64,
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
            include_bytes!("../../assets/lettering.png"),
            lettering::SHEET_SIZE,
        )
        .map_err(RenderInitError::Asset)?;
        let bind_group = create_bind_group(
            &device,
            &bind_group_layout,
            &globals,
            &sampler,
            &white_view,
            &lettering,
            &white_view,
        );
        let hud_font = Some(
            hud_font_texture(
                &device,
                &queue,
                &bind_group_layout,
                &globals,
                &sampler,
                &lettering,
                &white_view,
                surface_srgb,
            )
            .map_err(RenderInitError::Asset)?,
        );
        let ready_view = lettering_view(
            &device,
            &queue,
            surface_srgb,
            "READY lettering",
            include_bytes!("../../assets/ready.png"),
            [448, 512],
        )
        .map_err(RenderInitError::Asset)?;
        let ready_letters = create_bind_group(
            &device,
            &bind_group_layout,
            &globals,
            &sampler,
            &ready_view,
            &lettering,
            &white_view,
        );
        let instance_buffer = InstanceBuffer::new(&device, INITIAL_INSTANCE_CAPACITY);
        let outer_frame_buffer = create_instance_staging_buffer(&device, 64);
        let cover_instance_buffer = create_instance_staging_buffer(&device, 1);
        let staging_belt = StagingBelt::new(device.clone(), STAGING_CHUNK_SIZE);
        let batch_vertex_buffers = std::array::from_fn(|_| {
            create_batch_vertex_buffer(&device, INITIAL_BATCH_VERTEX_CAPACITY)
        });
        let staged_instance_buffers = std::array::from_fn(|_| {
            create_instance_staging_buffer(&device, INITIAL_INSTANCE_CAPACITY)
        });
        let identity_instance = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rbviewer batch identity instance"),
            contents: bytemuck::bytes_of(&GpuInstance::IDENTITY),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let warmup_triangle = [
            crate::animation::Vertex {
                position: [-1.0, -1.0],
                uv: [0.0, 0.0],
                mult: [1.0; 4],
                add: [0.0; 4],
                w: 1.0,
                batch_center: [0.0; 2],
                batch_projection: 0,
            },
            crate::animation::Vertex {
                position: [0.0, -1.0],
                uv: [1.0, 0.0],
                mult: [1.0; 4],
                add: [0.0; 4],
                w: 1.0,
                batch_center: [0.0; 2],
                batch_projection: 0,
            },
            crate::animation::Vertex {
                position: [-1.0, 0.0],
                uv: [0.0, 1.0],
                mult: [1.0; 4],
                add: [0.0; 4],
                w: 1.0,
                batch_center: [0.0; 2],
                batch_projection: 0,
            },
        ];
        let warmup_vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rbviewer warmup vertices"),
            contents: bytemuck::cast_slice(&warmup_triangle),
            usage: wgpu::BufferUsages::VERTEX,
        });

        Ok(Renderer {
            surface,
            adapter: adapter.clone(),
            device,
            queue,
            config,
            pipeline,
            animations: Default::default(),
            danger: DangerState::default(),
            preview: None,
            animation_pipelines: None,
            animations_enabled: true,
            ready_letters,
            lettering,
            white_view,
            primary_atlas_view: None,
            fallback_atlas_view: None,
            bind_group,
            bind_group_layout,
            globals,
            uploaded_globals: Cell::new(None),
            sampler,
            instance_buffer,
            outer_frame_instances: Vec::with_capacity(64),
            outer_frame_gpu_instances: Vec::with_capacity(64),
            outer_frame_buffer,
            staging_belt,
            batch_buckets: HashMap::new(),
            batch_vertices: Vec::with_capacity(INITIAL_BATCH_VERTEX_CAPACITY),
            batch_vertex_buffers,
            batch_vertex_slot: 0,
            batch_vertex_capacity: INITIAL_BATCH_VERTEX_CAPACITY,
            identity_instance,
            warmup_vertices,
            warmup_target: None,
            render_ops: Vec::with_capacity(64),
            coalesced_ops: Vec::with_capacity(64),
            staged_instances: Vec::with_capacity(INITIAL_INSTANCE_CAPACITY),
            staged_gpu_instances: Vec::with_capacity(INITIAL_INSTANCE_CAPACITY),
            staged_instance_buffers,
            staged_instance_slot: 0,
            staged_instance_capacity: INITIAL_INSTANCE_CAPACITY,
            role_ranks: Vec::with_capacity(32),
            peak_frame_instances: 0,
            frame_diagnostics: FrameDiagnostics::default(),
            background_cache: BackgroundCache::new(),
            cover_instance_buffer,
            cover_texture: None,
            cover_bind_group: None,
            cover_size: [0, 0],
            hud_under_quads: Vec::new(),
            hud_under_textures: HashMap::new(),
            hud_font,
            gameplay_hud: None,
            hud_glyphs: hud_native::HudGlyphCache::default(),
            background_brightness: 1.0,
            stage_panel_opacity: None,
            scene_instances: SceneInstanceBuilder::new(),
            skin: None,
            primary_skin: None,
            fallback_skin: None,
            skin_enabled: false,
            surface_srgb,
            surface_format,
            backend,
            object_scale: 1.0,
            object_scale_base: 1.0,
            caption_layout: None,
            multi_fx: MultiFx::Standard,
            alternate_hits: [HitStyle::Standard; 2],
            background_style: 0,
            frame_style: 0,
            lane_guide: true,
            playfield_decor: FeatureState::Enabled,
            judge_area_overlay: false,
            fit: Fit::default(),
            perspective: PlayfieldPerspective::default(),
            dual_play: false,
            ring_xs: vec![128.0, 384.0, 640.0],
            half_red: (false, true),
            beam_color: Some([1.0, 0.78, 0.20]),
            diagnostics,
            acquire_ns: 0,
        })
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

/// Built-in HUD glyph atlas: RGBA8 straight-alpha white ink from `hud_font::ATLAS_SIZE`. It is
/// decoded once from the embedded PNG and bound through its own bind group so
/// `nativeClearHudUnder` never drops it.
#[allow(
    clippy::too_many_arguments,
    reason = "The bind group needs the shared globals, sampler, lettering and fallback views."
)]
fn hud_font_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    lettering: &wgpu::TextureView,
    fallback: &wgpu::TextureView,
    srgb: ColorSpace,
) -> Result<hud_under::HudUnderTexture, String> {
    let (pixels, [width, height]) = hud_font::decode_atlas()?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rbviewer hud font"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if srgb.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        texture.size(),
    );
    let view = texture.create_view(&Default::default());
    let bind_group =
        create_bind_group(device, layout, globals, sampler, &view, lettering, fallback);
    Ok(hud_under::HudUnderTexture {
        texture,
        bind_group,
    })
}

pub(super) fn create_white_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Texture {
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
    srgb: ColorSpace,
    label: &str,
    png: &[u8],
    [width, height]: [u32; 2],
) -> Result<wgpu::TextureView, String> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .map_err(|error| format!("{label}: PNG header decode failed: {error}"))?;
    let pixel_len = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| format!("{label}: invalid image dimensions {width}x{height}"))?;
    let mut pixels = vec![0; pixel_len];
    let info = reader
        .next_frame(&mut pixels)
        .map_err(|error| format!("{label}: PNG pixel decode failed: {error}"))?;
    if (info.width, info.height, info.buffer_size()) != (width, height, pixels.len()) {
        return Err(format!(
            "{label}: expected {width}x{height} RGBA pixels, got {}x{} with {} bytes",
            info.width,
            info.height,
            info.buffer_size()
        ));
    }
    Ok(device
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
                format: if srgb.is_srgb() {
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
        .create_view(&Default::default()))
}

pub(super) fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    texture_view: &wgpu::TextureView,
    lettering: &wgpu::TextureView,
    fallback_view: &wgpu::TextureView,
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
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(fallback_view),
            },
        ],
    })
}
