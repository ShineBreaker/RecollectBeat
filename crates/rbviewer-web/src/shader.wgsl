// Instanced rounded rectangles in the 768x1360 playfield space.
//
// One draw call per frame: every background line and note is one instance. The vertex shader
// expands a six-vertex quad and applies the playfield -> NDC transform supplied by the renderer.

struct Globals {
    // NDC offset = logical position * scale + offset.
    scale: vec2<f32>,
    offset: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> globals: Globals;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) radius: f32,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @location(0) center: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) radius: f32,
) -> VertexOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
    );
    let corner = corners[vertex_index];
    let logical = center + corner * half_size;
    var out: VertexOut;
    out.position = vec4<f32>(logical * globals.scale + globals.offset, 0.0, 1.0);
    out.local = corner * half_size;
    out.half_size = half_size;
    out.radius = min(radius, min(half_size.x, half_size.y));
    out.color = color;
    return out;
}

fn rounded_box_sdf(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(radius, radius);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // One logical pixel of anti-aliasing; the playfield is scaled to the canvas as a whole.
    let distance = rounded_box_sdf(in.local, in.half_size, in.radius);
    let coverage = 1.0 - smoothstep(-1.0, 0.0, distance);
    if (coverage <= 0.0) {
        discard;
    }
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}
