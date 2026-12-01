// Instanced quads in the 768x1360 playfield space.
//
// One draw call per frame. An instance is either a solid rounded rectangle (lane guides, borders,
// fallback notes) or a textured quad from the skin atlas (original arcade note/line sprites).
// The same pipeline is used on WebGL2 in the browser and on Vulkan/GLES in the Android build.

struct Globals {
    // NDC position = logical position * scale + offset.
    scale: vec2<f32>,
    offset: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> globals: Globals;
@group(0) @binding(1)
var atlas: texture_2d<f32>;
@group(0) @binding(2)
var atlas_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) radius: f32,
    @location(3) color: vec4<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) @interpolate(flat) flags: u32,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @location(0) center: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) radius: f32,
    @location(4) uv_min: vec2<f32>,
    @location(5) uv_max: vec2<f32>,
    @location(6) flags: u32,
    @location(7) rotation_sin: f32,
    @location(8) rotation_cos: f32,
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
    let local = corner * half_size;
    let rotation_matrix = mat2x2<f32>(
        vec2<f32>(rotation_cos, -rotation_sin),
        vec2<f32>(rotation_sin, rotation_cos),
    );
    let logical = center + rotation_matrix * local;
    var out: VertexOut;
    out.position = vec4<f32>(logical * globals.scale + globals.offset, 0.0, 1.0);
    out.local = local;
    out.half_size = half_size;
    out.radius = min(radius, min(half_size.x, half_size.y));
    out.color = color;
    out.uv = mix(uv_min, uv_max, (corner + vec2<f32>(1.0, 1.0)) * 0.5);
    out.flags = flags;
    return out;
}

fn rounded_box_sdf(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(radius, radius);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    if ((in.flags & 1u) == 0u) {
        // One logical pixel of anti-aliasing; the playfield is scaled to the canvas as a whole.
        let distance = rounded_box_sdf(in.local, in.half_size, in.radius);
        let coverage = 1.0 - smoothstep(-1.0, 0.0, distance);
        if (coverage <= 0.0) {
            discard;
        }
        return vec4<f32>(in.color.rgb, in.color.a * coverage);
    }

    // Explicit LOD keeps this sample legal in non-uniform control flow while preserving the
    // atlas's level-0 filtering for textured instances.
    let texel = textureSampleLevel(atlas, atlas_sampler, in.uv, 0.0);
    return vec4<f32>(texel.rgb * in.color.rgb, texel.a * in.color.a);
}
