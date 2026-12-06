//! Shared instance construction and color conversion for the renderer.
//!
//! These helpers are platform-facing only through the parent `Renderer`; note and background
//! modules use them to emit the same instance representation.

use std::cell::RefCell;

use rbviewer_core::scene::Kind;

use super::{Instance, Sprite};

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

thread_local! {
    static SRGB_CACHE: RefCell<Vec<([f32; 3], [f32; 3])>> = const { RefCell::new(Vec::new()) };
}

fn encode(color: [f32; 4], surface_srgb: bool) -> [f32; 4] {
    if !surface_srgb {
        return color;
    }
    let rgb = [color[0], color[1], color[2]];
    let linear = SRGB_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((_, value)) = cache.iter().find(|(key, _)| *key == rgb) {
            return *value;
        }
        let value = [
            srgb_to_linear(rgb[0]),
            srgb_to_linear(rgb[1]),
            srgb_to_linear(rgb[2]),
        ];
        if cache.len() >= 32 {
            cache.remove(0);
        }
        cache.push((rgb, value));
        value
    });
    [linear[0], linear[1], linear[2], color[3]]
}

pub(super) fn clear_color(surface_srgb: bool) -> wgpu::Color {
    let c = encode([0.035, 0.04, 0.06, 1.0], surface_srgb);
    wgpu::Color {
        r: f64::from(c[0]),
        g: f64::from(c[1]),
        b: f64::from(c[2]),
        a: 1.0,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_rect(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [f32; 4],
    surface_srgb: bool,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    out.push(Instance {
        center: [x, y],
        half: [w * 0.5, h * 0.5],
        color: encode(color, surface_srgb),
        radius,
        uv_min: [0.0; 2],
        uv_max: [0.0; 2],
        flags: 0,
        rotation_sin: 0.0,
        rotation_cos: 1.0,
        animation_id: 0,
        animation_tick: 0,
        perspective: [0.0; 2],
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_rotated_rect(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [f32; 4],
    surface_srgb: bool,
    rotation: f32,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    out.push(Instance {
        center: [x, y],
        half: [w * 0.5, h * 0.5],
        color: encode(color, surface_srgb),
        radius,
        uv_min: [0.0; 2],
        uv_max: [0.0; 2],
        flags: 0,
        rotation_sin: rotation.sin(),
        rotation_cos: rotation.cos(),
        animation_id: 0,
        animation_tick: 0,
        perspective: [0.0; 2],
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_sprite(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    sprite: &Sprite,
    atlas_w: u32,
    atlas_h: u32,
    color: [f32; 4],
    surface_srgb: bool,
) {
    push_sprite_rotated(
        out,
        x,
        y,
        w,
        h,
        sprite,
        atlas_w,
        atlas_h,
        color,
        surface_srgb,
        0.0,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_sprite_rotated(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    sprite: &Sprite,
    atlas_w: u32,
    atlas_h: u32,
    color: [f32; 4],
    surface_srgb: bool,
    rotation: f32,
    additive: bool,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let u0 = sprite.x as f32 / atlas_w as f32;
    let v0 = sprite.y as f32 / atlas_h as f32;
    let u1 = (sprite.x + sprite.w) as f32 / atlas_w as f32;
    let v1 = (sprite.y + sprite.h) as f32 / atlas_h as f32;
    // The two fixed orb orientations dominate dense scenes (0x10155800).
    let (rotation_sin, rotation_cos) = if rotation == 0.0 {
        (0.0, 1.0)
    } else if rotation == std::f32::consts::PI {
        (0.0, -1.0)
    } else {
        rotation.sin_cos()
    };
    out.push(Instance {
        center: [x, y],
        half: [w * 0.5, h * 0.5],
        color: encode(color, surface_srgb),
        radius: 0.0,
        uv_min: [u0, v0],
        uv_max: [u1, v1],
        flags: if additive { 1 | 8 } else { 1 },
        rotation_sin,
        rotation_cos,
        animation_id: 0,
        animation_tick: 0,
        perspective: [0.0; 2],
    });
}

fn mix_white(c: [f32; 4], amount: f32) -> [f32; 4] {
    [
        c[0] + (1.0 - c[0]) * amount,
        c[1] + (1.0 - c[1]) * amount,
        c[2] + (1.0 - c[2]) * amount,
        c[3],
    ]
}

/// Fallback colours keyed on the object's chart-side colour identity: `red` true paints the
/// red-half palette, false the blue-half one.
pub(super) fn note_color(kind: Kind, top: bool, red: bool) -> [f32; 4] {
    if !red {
        return match kind {
            Kind::Long | Kind::SwitchLong => [0.55, 0.48, 0.52, 0.30],
            Kind::Slide => [0.30, 0.48, 0.58, 0.30],
            Kind::Tap => [0.45, 0.50, 0.62, 0.28],
        };
    }
    let c = match kind {
        Kind::Long => [1.0, 0.62, 0.22, 1.0],
        Kind::Slide => [0.18, 0.80, 0.95, 1.0],
        Kind::SwitchLong => [0.68, 0.50, 1.0, 1.0],
        Kind::Tap => [0.98, 0.35, 0.56, 1.0],
    };
    if top {
        mix_white(c, 0.22)
    } else {
        c
    }
}
