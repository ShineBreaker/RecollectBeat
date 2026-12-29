// Instanced quads in the 768x1360 playfield space.
//
// One draw call per frame. An instance is either a solid rounded rectangle (lane guides, borders,
// fallback notes) or a textured quad from the skin atlas (original arcade note/line sprites).
// The same pipeline is used on WebGL2 in the browser and on Vulkan/GLES in the Android build.

struct Globals {
    // Homography rows: clip.xy / clip.w = projected NDC; row2.xyzw = (h20, h21, h22, lane_cover_y).
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
    // [aspect (W/H), is_perspective (0 or 1), runway_fade_top_y, lane_cover_active].
    screen_info: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> globals: Globals;
@group(0) @binding(1)
var atlas: texture_2d<f32>;
@group(0) @binding(2)
var atlas_sampler: sampler;
@group(0) @binding(3)
var lettering: texture_2d<f32>;
@group(0) @binding(4)
var fallback_atlas: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) radius: f32,
    @location(3) color: vec4<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) @interpolate(flat) flags: u32,
    @location(6) @interpolate(flat) sprite_bounds: vec4<f32>,
    @location(7) logical_y: f32,
    @location(8) @interpolate(flat) proj_bits: u32,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @location(0) placement: vec4<f32>,
    @location(1) color_bounds: vec4<u32>,
    @location(2) radius_transform: vec4<u32>,
) -> VertexOut {
    let center = placement.xy;
    let half_size = placement.zw;
    let color = vec4<f32>(
        unpack2x16unorm(color_bounds.x),
        unpack2x16unorm(color_bounds.y),
    );
    let bounds = vec4<f32>(
        unpack2x16unorm(color_bounds.z),
        unpack2x16unorm(color_bounds.w),
    );
    let radius = unpack2x16float(radius_transform.x >> 16u).x;
    let flags = radius_transform.x & 0xffffu;
    let rotation = unpack2x16float(radius_transform.y);
    let rotation_sin = rotation.x;
    let rotation_cos = rotation.y;
    let perspective = unpack2x16float(radius_transform.z);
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
    let proj_bits = radius_transform.w;
    let proj_mode = proj_bits & 0xffu;
    out.proj_bits = proj_bits;
    if (proj_mode == 2u) {
        // Screen-space orthographic quad: logical is normalised [0..1] x [0..1].
        out.position = vec4<f32>(logical.x * 2.0 - 1.0, 1.0 - logical.y * 2.0, 0.0, 1.0);
        out.logical_y = 10000.0;
    } else if ((proj_mode == 1u || proj_mode == 3u) && globals.screen_info.y > 0.5) {
        // Upright billboard on the tilted track: perspective-projected centre, unskewed axes.
        let cp = vec3<f32>(center, 1.0);
        let cw = max(dot(globals.row2.xyz, cp), 1e-4);
        let c_ndc = vec2<f32>(dot(globals.row0.xyz, cp) / cw, dot(globals.row1.xyz, cp) / cw);
        let sx = globals.row0.x / cw;
        let squash = select(globals.row0.w, 1.0, proj_mode == 3u);
        let sy = -sx * globals.screen_info.x * squash;
        let delta = rotation_matrix * local;
        out.position = vec4<f32>(c_ndc + vec2<f32>(delta.x * sx, delta.y * sy), 0.0, 1.0);
        out.logical_y = center.y;
    } else if ((flags & 128u) != 0u) {
        // Internal perspective quad (slide hit rings) expressed in homogeneous coordinates.
        let w_local = 1.0 + dot(perspective, corner);
        let axes = mat2x2<f32>(half_size, vec2<f32>(rotation_sin, rotation_cos));
        let h_in = vec3<f32>(center * w_local + axes * corner, w_local);
        out.position = vec4<f32>(
            dot(globals.row0.xyz, h_in),
            dot(globals.row1.xyz, h_in),
            0.0,
            dot(globals.row2.xyz, h_in),
        );
        out.logical_y = center.y;
    } else {
        // Planar quad projected by the homography (also used by 2D orthographic mode).
        let p = vec3<f32>(logical, 1.0);
        out.position = vec4<f32>(
            dot(globals.row0.xyz, p),
            dot(globals.row1.xyz, p),
            0.0,
            dot(globals.row2.xyz, p),
        );
        out.logical_y = logical.y;
    }
    out.local = local;
    out.half_size = half_size;
    out.radius = min(radius, min(half_size.x, half_size.y));
    out.color = color;
    out.uv = mix(bounds.xy, bounds.zw, (corner + vec2<f32>(1.0, 1.0)) * 0.5);
    out.flags = flags;
    out.sprite_bounds = bounds;
    return out;
}

fn rounded_box_sdf(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(radius, radius);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn quad_color(in: VertexOut) -> vec4<f32> {
    if ((in.flags & 16384u) != 0u) {
        // Flashlight full-width vertical curtain mask in logical 768x1360 coordinates.
        // Quad bottom edge sits at y = 1360.0 (PLAY_H), top extends above y = 0 so tall
        // width-first viewports stay obscured too: frag_y = 1360.0 - (half_size.y - local.y).
        // sprite_bounds.x = lower_reveal_y / 1360, sprite_bounds.y = upper_reveal_y / 1360,
        // sprite_bounds.z = half_feather / 1360, sprite_bounds.w = dual flag (0 or 1).
        let frag_y = 1360.0 - (in.half_size.y - in.local.y);
        let lower_y = in.sprite_bounds.x * 1360.0;
        let half_feather = max(in.sprite_bounds.z * 1360.0, 1.0);
        var darkness = 1.0 - smoothstep(lower_y - half_feather, lower_y + half_feather, frag_y);
        if (in.sprite_bounds.w > 0.5) {
            let upper_y = in.sprite_bounds.y * 1360.0;
            let upper_dark = smoothstep(upper_y - half_feather, upper_y + half_feather, frag_y);
            darkness = min(darkness, upper_dark);
        }
        return vec4<f32>(in.color.rgb, in.color.a * darkness);
    }
    if ((in.flags & 2048u) != 0u) {
        // The dust gathers in a spiral around the clef. A pose lasts two steps.
        let p = in.local / in.half_size * in.uv;
        let age = in.radius / 27.0;
        let r = length(p);
        let ring = 0.08 + 0.53 * sqrt(age);
        let arc = atan2(p.y, p.x) + 4.0 * r - 2.4 * age;
        let band = exp(-12.0 * abs(r - ring - 0.08 * sin(arc * 2.0)));
        let grid = p * 76.0 + vec2<f32>(floor(age * 19.0), 0.0);
        let noise = fract(sin(dot(floor(grid), vec2<f32>(47.7, 13.1))) * 13579.0);
        let speck = 1.0 - smoothstep(0.06, 0.49, length(fract(grid) - 0.5));
        let dust = band * (0.10 + 3.2 * speck * pow(noise, 4.0));
        let glow = dust * (1.0 - age) * (0.65 + 0.35 * sin(arc * 3.0));
        return vec4<f32>(in.color.rgb, in.color.a * min(1.0, glow));
    }
    if ((in.flags & 1024u) != 0u) {
        return reflec_color(in);
    }
    if (in.flags == 64u) {
        return in.color;
    }
    if ((in.flags & 256u) != 0u) {
        // Built-in finish beam. The bright foot and vertical streaks compress
        // with the quad as the last-note beam narrows.
        let uv = 0.5 + 0.5 * in.local / in.half_size;
        let ridges = 0.5 + 0.5 * cos(uv.x * 47.0 + 1.4 * sin(uv.x * 19.0));
        let intensity = mix(uv.y, smoothstep(0.0, 1.0, uv.y), 0.65);
        return vec4<f32>(in.color.rgb, intensity * (0.90 + 0.10 * ridges));
    }
    if ((in.flags & 2u) != 0u) {
        let toward_edge = 0.5 + 0.5 * in.local.y / in.half_size.y;
        // Stage damage has a dark inner third, followed by a bright outer rim.
        let start = select(0.0, 0.31, (in.flags & 8u) != 0u);
        return vec4<f32>(in.color.rgb, in.color.a * smoothstep(start, 1.0, toward_edge));
    }
    if ((in.flags & 4u) != 0u) {
        let p = (in.local - vec2<f32>(0.0, in.half_size.y)) / in.half_size.x;
        let r = length(p);
        let core = 1.0 - smoothstep(0.08, 0.45, r);
        let ring = 1.0 - smoothstep(0.02, 0.13, abs(r - 0.64));
        let halo = 1.0 - smoothstep(0.0, 1.0, r);
        return vec4<f32>(mix(in.color.rgb, vec3<f32>(1.0), core),
                         in.color.a * max(core, max(ring, halo * 0.65)));
    }
    if ((in.flags & 1u) == 0u) {
        // One logical pixel of anti-aliasing; the playfield is scaled to the canvas as a whole.
        let distance = rounded_box_sdf(in.local, in.half_size, in.radius);
        var coverage = 1.0 - smoothstep(-1.0, 0.0, distance);
        if ((in.flags & 16u) != 0u) {
            let inner = -0.055 * in.radius;
            coverage *= smoothstep(inner - 1.0, inner, distance);
        }
        if (coverage <= 0.0) {
            discard;
        }
        return vec4<f32>(in.color.rgb, in.color.a * coverage);
    }

    // Explicit LOD keeps this sample legal in non-uniform control flow while preserving the
    // atlas's level-0 filtering for textured instances.
    var uv = in.uv;
    let is_lettering = (in.flags & 512u) != 0u;
    let is_fallback = (in.flags & 8192u) != 0u;
    if ((in.flags & 4096u) != 0u) {
        // Match a standalone AFP texture's clamp-to-edge inside a packed sprite.
        let clamp_size = select(
            select(textureDimensions(atlas, 0), textureDimensions(fallback_atlas, 0), is_fallback),
            textureDimensions(lettering, 0),
            is_lettering,
        );
        let half_texel = vec2<f32>(0.5) / vec2<f32>(clamp_size);
        uv = clamp(uv, in.sprite_bounds.xy + half_texel, in.sprite_bounds.zw - half_texel);
    }
    if ((in.flags & 32u) != 0u) {
        let size = vec2<f32>(select(
            select(textureDimensions(atlas, 0), textureDimensions(fallback_atlas, 0), is_fallback),
            textureDimensions(lettering, 0),
            is_lettering,
        ));
        uv = (floor(uv * size) + 0.5) / size;
    }
    if (is_lettering) {
        return textureSampleLevel(lettering, atlas_sampler, uv, 0.0) * in.color;
    }
    if (is_fallback) {
        let texel = textureSampleLevel(fallback_atlas, atlas_sampler, uv, 0.0);
        if ((in.flags & 32768u) != 0u) {
            let luma = dot(texel.rgb, vec3<f32>(0.299, 0.587, 0.114));
            let base = mix(vec3<f32>(luma), vec3<f32>(1.0), 0.18);
            let tint_peak = max(in.color.r, max(in.color.g, in.color.b));
            let specular = smoothstep(0.76, 1.0, luma) * 0.32 * tint_peak;
            let rgb = clamp(base * in.color.rgb + vec3<f32>(specular), vec3<f32>(0.0), vec3<f32>(1.0));
            return vec4<f32>(rgb, texel.a * in.color.a);
        }
        return vec4<f32>(texel.rgb * in.color.rgb, texel.a * in.color.a);
    }
    let texel = textureSampleLevel(atlas, atlas_sampler, uv, 0.0);
    if ((in.flags & 32768u) != 0u) {
        let luma = dot(texel.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let base = mix(vec3<f32>(luma), vec3<f32>(1.0), 0.18);
        let tint_peak = max(in.color.r, max(in.color.g, in.color.b));
        let specular = smoothstep(0.76, 1.0, luma) * 0.32 * tint_peak;
        let rgb = clamp(base * in.color.rgb + vec3<f32>(specular), vec3<f32>(0.0), vec3<f32>(1.0));
        return vec4<f32>(rgb, texel.a * in.color.a);
    }
    return vec4<f32>(texel.rgb * in.color.rgb, texel.a * in.color.a);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    var c = quad_color(in);
    // One dissolve curve for the whole 3D field: the runway, its rails and every note
    // geometry share the far horizon fade instead of a separate hard cutoff.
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
    // Lane cover hides note geometry above the cover line while keeping the stage and cover art visible.
    if (globals.screen_info.w > 0.5 && (in.proj_bits & 1024u) != 0u) {
        let cover_fade = smoothstep(globals.row2.w, globals.row2.w + 18.0, in.logical_y);
        if (cover_fade <= 0.001) {
            discard;
        }
        c.a *= cover_fade;
    }
    // Keep the destination colour for additive atlas parts (AFP blend 8).
    let alpha = select(c.a, 0.0, (in.flags & 8u) != 0u);
    return vec4<f32>(c.rgb * c.a, alpha);
}
