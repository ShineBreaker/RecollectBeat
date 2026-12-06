struct Globals { scale: vec2<f32>, offset: vec2<f32> };
@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var image: texture_2d<f32>;
@group(0) @binding(2) var image_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) mult: vec4<f32>,
    @location(2) add: vec4<f32>,
};

@vertex
fn vs_main(@location(0) position: vec2<f32>, @location(1) uv: vec2<f32>,
           @location(2) mult: vec4<f32>, @location(3) add: vec4<f32>,
           @location(4) center: vec2<f32>, @location(5) extent: vec2<f32>,
           @location(6) color: vec4<f32>, @location(7) angle: vec2<f32>, @location(8) w: f32) -> VertexOut {
    let rotation = mat2x2<f32>(vec2(angle.y, -angle.x), angle);
    let logical = center + rotation * (position * extent);
    let tint = vec4(1.0, 1.0, 1.0, color.a);
    return VertexOut(vec4<f32>(logical * globals.scale + globals.offset, 0.0, 1.0) * w, uv, mult * tint, add * tint);
}

fn source_color(in: VertexOut) -> vec4<f32> {
    return clamp(textureSample(image, image_sampler, in.uv) * in.mult + in.add, vec4(0.0), vec4(1.0));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return source_color(in);
}

// K112: the multiply shader interpolates from the driver's opaque white texture.
@fragment
fn fs_multiply(in: VertexOut) -> @location(0) vec4<f32> {
    let c = source_color(in);
    return vec4<f32>(mix(vec3<f32>(1.0), c.rgb, c.a), c.a);
}
