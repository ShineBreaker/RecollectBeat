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
           @location(6) radius_transform: vec4<u32>) -> VertexOut {
    let position = position_uv.xy;
    let uv = position_uv.zw;
    let center = placement.xy;
    let extent = placement.zw;
    let angle = unpack2x16float(radius_transform.y);
    let rotation = mat2x2<f32>(vec2(angle.y, -angle.x), angle);
    let logical = center + rotation * (position * extent);
    let color = vec4<f32>(unpack2x16unorm(color_bounds.x), unpack2x16unorm(color_bounds.y));
    let tint = vec4(1.0, 1.0, 1.0, color.a);
    let p = vec3<f32>(logical, 1.0);
    let clip = vec4<f32>(
        dot(globals.row0.xyz, p),
        dot(globals.row1.xyz, p),
        0.0,
        dot(globals.row2.xyz, p),
    ) * w;
    return VertexOut(clip, uv, mult * tint, add * tint, logical.y, radius_transform.w);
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
