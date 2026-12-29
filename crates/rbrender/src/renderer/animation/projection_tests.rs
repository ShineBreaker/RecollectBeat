//! Exercise the actual vertex function with two equivalent placements. Naga
//! validation is unconditional; numerical readback also runs on headless Vulkan.
use wgpu::{util::DeviceExt, *};

const SHADER: &str = include_str!("../../animation.wgsl");

#[test]
fn afp_shader_validates() {
    let module = naga::front::wgsl::parse_str(SHADER).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32,
    )
    .validate(&module)
    .unwrap();
}

#[test]
fn four_projection_modes_match_for_batched_and_instanced_vertices() {
    let instance = Instance::default();
    let Ok(adapter) =
        pollster::block_on(instance.request_adapter(&RequestAdapterOptions::default()))
    else {
        eprintln!("no headless wgpu adapter; skipping GPU readback");
        return;
    };
    if !adapter
        .get_downlevel_capabilities()
        .flags
        .contains(DownlevelFlags::COMPUTE_SHADERS)
    {
        return;
    }
    eprintln!("AFP projection readback: {}", adapter.get_info().name);
    let (device, queue) =
        pollster::block_on(adapter.request_device(&DeviceDescriptor::default())).unwrap();
    let probe = r#"
@group(0) @binding(3) var<storage, read_write> samples: array<vec4<f32>, 8>;
@compute @workgroup_size(4)
fn probe(@builtin(local_invocation_index) mode: u32) {
    let pivot = vec2<f32>(384.0, 680.0);
    let extent = vec2<f32>(24.0, 40.0);
    let bits = mode | 1024u;
    let identity = vec4<u32>(0u, 0x3c000000u, 0u, 0u);
    let a = place_vertex(vec4<f32>(1.0), vec4<f32>(1.0), vec4<f32>(0.0), 1.5,
        vec4<f32>(pivot, extent), vec4<u32>(0xffffffffu), vec4<u32>(identity.xyz, bits), vec2<f32>(0.0), 0u);
    let b = place_vertex(vec4<f32>(pivot + extent, 1.0, 1.0), vec4<f32>(1.0), vec4<f32>(0.0), 1.5,
        vec4<f32>(0.0,0.0,1.0,1.0), vec4<u32>(0xffffffffu), identity, pivot, bits);
    samples[mode] = vec4<f32>(a.position.xy / a.position.w, a.logical_y, f32(a.proj_bits));
    samples[mode+4u] = vec4<f32>(b.position.xy / b.position.w, b.logical_y, f32(b.proj_bits));
}"#;
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(format!("{SHADER}\n{probe}").into()),
    });
    let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("probe"),
        compilation_options: Default::default(),
        cache: None,
    });
    let globals = [
        [1.0f32 / 512., 0., -384. / 512., 0.5],
        [0., -1. / 1024., 680. / 1024., 0.],
        [0., 1. / 1024., 1., 0.],
        [2., 1., 0., 1.],
    ];
    let uniform = device.create_buffer_init(&util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&globals),
        usage: BufferUsages::UNIFORM,
    });
    let output = device.create_buffer(&BufferDescriptor {
        label: None,
        size: 128,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 3,
                resource: output.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    util::DownloadBuffer::read_buffer(&device, &queue, &output.slice(..), move |result| {
        tx.send(bytemuck::pod_read_unaligned::<[[f32; 4]; 8]>(
            &result.unwrap(),
        ))
        .unwrap();
    });
    let timeout = std::time::Duration::from_secs(10);
    device
        .poll(PollType::Wait {
            submission_index: None,
            timeout: Some(timeout),
        })
        .unwrap();
    let samples = rx.recv_timeout(timeout).unwrap();
    assert_eq!(samples[..4], samples[4..]);
    let cw = 1. + 680. / 1024.;
    let vw = 1. + 720. / 1024.;
    let expected = [
        [24. / 512. / vw, -40. / 1024. / vw, 720., 1024.],
        [24. / 512. / cw, -40. / 512. / cw, 680., 1025.],
        [24. / 384., -40. / 680., 10000., 1026.],
        [24. / 512. / cw, -80. / 512. / cw, 680., 1027.],
    ];
    for (got, want) in samples.iter().flatten().zip(expected.iter().flatten()) {
        assert!((got - want).abs() < 1e-5, "{got} != {want}");
    }
}
