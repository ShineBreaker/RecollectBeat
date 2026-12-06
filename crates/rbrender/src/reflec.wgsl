// Hand-drawn light profiles of the Just Reflec tail, two rotating arcs,
// doubled leading edge and the three short-lived trail particles.
fn reflec_color(in: VertexOut) -> vec4<f32> {
    let p = in.local / in.half_size;
    let r = length(p);
    let phase = in.uv.y;
    var glow: f32;
    var core: f32;
    if in.uv.x < 0.5 {
        let spin = atan2(p.y, p.x) + phase;
        let curls = cos(3.0 * spin + r * 19.0 + sin(5.0 * spin - r * 11.0));
        glow = 0.32 * exp(-4.3 * r) + 0.35 * exp(-9.0 * abs(r - 0.28)) * pow(0.5 + 0.5 * curls, 2.0);
        let streaks = pow(max(0.0, cos(5.0 * spin + sin(phase))), 16.0);
        glow += 0.15 * streaks * exp(-2.8 * r) + 0.09 * exp(-40.0 * abs(p.x) - abs(p.y));
        core = 0.5 * exp(-8.0 * r);
    } else if in.uv.x < 1.5 {
        let angle = atan2(p.y, p.x);
        let rim = abs(r - 0.84);
        let arcs = pow(0.5 + 0.5 * cos(2.0 * angle + 1.8), 1.6);
        glow = arcs * (0.87 * exp(-64.0 * rim) + 0.46 * exp(-13.0 * rim));
        core = 0.4 * arcs * exp(-70.0 * rim);
    } else if in.uv.x < 2.5 {
        let arch = abs(p.y + 0.70 - 2.1 * p.x * p.x);
        let falloff = exp(-2.8 * p.x * p.x - max(p.y + 0.1, 0.0) * 1.6);
        glow = falloff * (0.90 * exp(-6.0 * arch) + 0.26 * exp(-2.2 * arch));
        core = 0.78 * falloff * exp(-15.0 * arch);
    } else {
        let size = 1.0 + 0.55 * phase;
        let star = abs(abs(p.x) - abs(p.y));
        glow = 0.85 * exp(-4.1 * size * r) + 0.38 * exp(-48.0 * star - 3.5 * size * r);
        core = exp(-11.0 * size * r);
    }
    let edge = 1.0 - smoothstep(0.88, 1.0, max(abs(p.x), abs(p.y)));
    return vec4<f32>(mix(in.color.rgb, vec3<f32>(1.0), core), in.color.a * min(glow + core, 1.0) * edge);
}
