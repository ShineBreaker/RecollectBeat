struct Globals {
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
    screen_info: vec4<f32>,
};
@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var image: texture_2d<f32>;
@group(0) @binding(2) var image_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) mult: vec4<f32>,
    @location(2) add: vec4<f32>,
    @location(3) logical_y: f32,
    @location(4) @interpolate(flat) proj_bits: u32,
};

@vertex
fn vs_main(@location(0) position_uv: vec4<f32>, @location(1) mult: vec4<f32>,
           @location(2) add: vec4<f32>, @location(3) w: f32,
           @location(4) placement: vec4<f32>, @location(5) color_bounds: vec4<u32>,
           @location(6) radius_transform: vec4<u32>,
           @location(7) batch_center: vec2<f32>, @location(8) batch_projection: u32) -> VertexOut {
    return place_vertex(position_uv, mult, add, w, placement, color_bounds, radius_transform,
                        batch_center, batch_projection);
}

fn place_vertex(position_uv: vec4<f32>, mult: vec4<f32>, add: vec4<f32>, w: f32,
                placement: vec4<f32>, color_bounds: vec4<u32>, radius_transform: vec4<u32>,
                batch_center: vec2<f32>, batch_projection: u32) -> VertexOut {
    let position = position_uv.xy;
    let uv = position_uv.zw;
    let center = placement.xy;
    let extent = placement.zw;
    let angle = unpack2x16float(radius_transform.y);
    let rotation = mat2x2<f32>(vec2(angle.y, -angle.x), angle);
    let logical = center + rotation * (position * extent);
    let color = vec4<f32>(unpack2x16unorm(color_bounds.x), unpack2x16unorm(color_bounds.y));
    let tint = vec4(1.0, 1.0, 1.0, color.a);
    // Batches have already applied the affine transform, but must retain each
    // billboard's own pivot, horizon and cover flags through projection.
    let pivot = center + batch_center;
    let bits = radius_transform.w | batch_projection;
    let mode = bits & 0xffu;
    var clip: vec4<f32>;
    var logical_y = logical.y;
    if (mode == 2u) {
        let screen = logical / vec2<f32>(768.0, 1360.0);
        clip = vec4<f32>(screen.x * 2.0 - 1.0, 1.0 - screen.y * 2.0, 0.0, 1.0);
        logical_y = 10000.0;
    } else if ((mode == 1u || mode == 3u) && globals.screen_info.y > 0.5) {
        let cp = vec3<f32>(pivot, 1.0);
        let cw = max(dot(globals.row2.xyz, cp), 1e-4);
        let ndc = vec2<f32>(dot(globals.row0.xyz, cp), dot(globals.row1.xyz, cp)) / cw;
        let sx = globals.row0.x / cw;
        let sy = -sx * globals.screen_info.x * select(globals.row0.w, 1.0, mode == 3u);
        clip = vec4<f32>(ndc + (logical - pivot) * vec2<f32>(sx, sy), 0.0, 1.0);
        logical_y = pivot.y;
    } else {
        let p = vec3<f32>(logical, 1.0);
        clip = vec4<f32>(dot(globals.row0.xyz, p), dot(globals.row1.xyz, p),
                         0.0, dot(globals.row2.xyz, p));
    }
    return VertexOut(clip * w, uv, mult * tint, add * tint, logical_y, bits);
}

fn source_color(in: VertexOut) -> vec4<f32> {
    var c = clamp(textureSample(image, image_sampler, in.uv) * in.mult + in.add, vec4<f32>(0.0), vec4<f32>(1.0));
    let apply_runway_fade = globals.screen_info.y > 0.5
        && (in.proj_bits & 0xffu) != 2u
        && ((in.proj_bits & 256u) == 0u || (in.proj_bits & 512u) != 0u);
    if (apply_runway_fade) {
        let fade = smoothstep(globals.screen_info.z, globals.row1.w, in.logical_y);
        if (fade <= 0.001) {
            discard;
        }
        c.a *= fade;
    }
    if (globals.screen_info.w > 0.5 && (in.proj_bits & 1024u) != 0u) {
        let cover_fade = smoothstep(globals.row2.w, globals.row2.w + 18.0, in.logical_y);
        if (cover_fade <= 0.001) {
            discard;
        }
        c.a *= cover_fade;
    }
    return c;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return source_color(in);
}

// : the multiply shader interpolates from the driver's opaque white texture.
@fragment
fn fs_multiply(in: VertexOut) -> @location(0) vec4<f32> {
    let c = source_color(in);
    return vec4<f32>(mix(vec3<f32>(1.0), c.rgb, c.a), c.a);
}
