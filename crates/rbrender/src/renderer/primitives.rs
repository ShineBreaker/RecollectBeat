//! Shared instance construction and color conversion for the renderer.
//!
//! These helpers are platform-facing only through the parent `Renderer`; note and background
//! modules use them to emit the same instance representation.

use std::cell::RefCell;

use rbviewer_core::scene::Kind;

use super::{ColorSpace, Instance, Sprite};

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

pub(super) fn encode(color: [f32; 4], surface_srgb: ColorSpace) -> [f32; 4] {
    if !surface_srgb.is_srgb() {
        return color;
    }
    let rgb = [color[0], color[1], color[2]];
    if rgb == [1.0; 3] || rgb == [0.0; 3] {
        return color;
    }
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

pub(super) fn clear_color(surface_srgb: ColorSpace) -> wgpu::Color {
    // Harmonized with DESIGN.md v2 NocturneDeep (#0B0F1E).
    let c = encode([0.043, 0.059, 0.118, 1.0], surface_srgb);
    wgpu::Color {
        r: f64::from(c[0]),
        g: f64::from(c[1]),
        b: f64::from(c[2]),
        a: 1.0,
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Primitive parameters describe independent geometry and color fields."
)]
pub(super) fn push_rect(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [f32; 4],
    surface_srgb: ColorSpace,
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
        proj_mode: super::PROJ_PLANAR,
        perspective: [0.0; 2],
    });
}

#[allow(
    clippy::too_many_arguments,
    reason = "Primitive parameters describe independent transform fields."
)]
pub(super) fn push_rotated_rect(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [f32; 4],
    surface_srgb: ColorSpace,
    rotation: f32,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let (sin, cos) = rotation.sin_cos();
    push_rotated_rect_trig(out, x, y, w, h, radius, color, surface_srgb, sin, cos);
}

#[allow(
    clippy::too_many_arguments,
    reason = "Primitive parameters describe independent transform fields."
)]
pub(super) fn push_rotated_rect_trig(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [f32; 4],
    surface_srgb: ColorSpace,
    rotation_sin: f32,
    rotation_cos: f32,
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
        rotation_sin,
        rotation_cos,
        animation_id: 0,
        animation_tick: 0,
        proj_mode: super::PROJ_PLANAR,
        perspective: [0.0; 2],
    });
}

#[allow(
    clippy::too_many_arguments,
    reason = "Sprite inputs keep geometry, atlas, color, and transform explicit."
)]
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
    surface_srgb: ColorSpace,
    rotation: f32,
    additive: bool,
) {
    let u0 = sprite.x as f32 / atlas_w as f32;
    let v0 = sprite.y as f32 / atlas_h as f32;
    let u1 = (sprite.x + sprite.w) as f32 / atlas_w as f32;
    let v1 = (sprite.y + sprite.h) as f32 / atlas_h as f32;
    push_sprite_rotated_uv(
        out,
        x,
        y,
        w,
        h,
        [u0, v0, u1, v1],
        color,
        surface_srgb,
        rotation,
        additive,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Sprite inputs keep geometry, atlas, color, and transform explicit."
)]
pub(super) fn push_sprite_rotated_uv(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    uv: [f32; 4],
    color: [f32; 4],
    surface_srgb: ColorSpace,
    rotation: f32,
    additive: bool,
) {
    let (rotation_sin, rotation_cos) = rotation_sin_cos(rotation);
    push_sprite_rotated_uv_trig(
        out,
        x,
        y,
        w,
        h,
        uv,
        color,
        surface_srgb,
        rotation_sin,
        rotation_cos,
        additive,
    );
}

/// The two fixed orb orientations dominate dense scenes.
pub(super) fn rotation_sin_cos(angle: f32) -> (f32, f32) {
    if angle == 0.0 {
        (0.0, 1.0)
    } else if angle == std::f32::consts::PI {
        (0.0, -1.0)
    } else {
        angle.sin_cos()
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Sprite inputs keep geometry, atlas, color, and transform explicit."
)]
pub(super) fn push_bound_sprite(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    bound: &super::BoundSprite,
    color: [f32; 4],
    surface_srgb: ColorSpace,
) {
    push_bound_sprite_rotated(out, x, y, w, h, bound, color, surface_srgb, 0.0, false);
}

#[allow(
    clippy::too_many_arguments,
    reason = "Sprite inputs keep geometry, atlas, color, and transform explicit."
)]
pub(super) fn push_bound_sprite_rotated(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    bound: &super::BoundSprite,
    color: [f32; 4],
    surface_srgb: ColorSpace,
    rotation: f32,
    additive: bool,
) {
    push_sprite_rotated_uv_atlas(
        out,
        x,
        y,
        w,
        h,
        bound.uv(),
        color,
        surface_srgb,
        rotation,
        additive,
        Some(bound),
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Sprite inputs keep geometry, atlas, color, and transform explicit."
)]
pub(super) fn push_sprite_rotated_uv_atlas(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    uv: [f32; 4],
    color: [f32; 4],
    surface_srgb: ColorSpace,
    rotation: f32,
    additive: bool,
    bound: Option<&super::BoundSprite>,
) {
    let (rotation_sin, rotation_cos) = rotation_sin_cos(rotation);
    push_sprite_rotated_uv_trig_atlas(
        out,
        x,
        y,
        w,
        h,
        uv,
        color,
        surface_srgb,
        rotation_sin,
        rotation_cos,
        additive,
        bound,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Sprite inputs keep geometry, atlas, color, and transform explicit."
)]
pub(super) fn push_sprite_rotated_uv_trig(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    uv: [f32; 4],
    color: [f32; 4],
    surface_srgb: ColorSpace,
    rotation_sin: f32,
    rotation_cos: f32,
    additive: bool,
) {
    push_sprite_rotated_uv_trig_atlas(
        out,
        x,
        y,
        w,
        h,
        uv,
        color,
        surface_srgb,
        rotation_sin,
        rotation_cos,
        additive,
        None,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Sprite inputs keep geometry, atlas, color, and transform explicit."
)]
pub(super) fn push_sprite_rotated_uv_trig_atlas(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    uv: [f32; 4],
    color: [f32; 4],
    surface_srgb: ColorSpace,
    rotation_sin: f32,
    rotation_cos: f32,
    additive: bool,
    bound: Option<&super::BoundSprite>,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let mut flags = 1;
    if bound.and_then(|b| b.additive).unwrap_or(additive) {
        flags |= 8;
    }
    let (mut x, mut y) = (x, y);
    if let Some(b) = bound {
        if b.fallback {
            flags |= super::FALLBACK_ATLAS;
        }
        if b.nearest == Some(true) {
            flags |= 32;
        }
        let dx = (0.5 - b.anchor[0]) * w;
        let dy = (0.5 - b.anchor[1]) * h;
        x += rotation_cos * dx + rotation_sin * dy;
        y += rotation_cos * dy - rotation_sin * dx;
    }
    out.push(Instance {
        center: [x, y],
        half: [w * 0.5, h * 0.5],
        color: encode(color, surface_srgb),
        radius: 0.0,
        uv_min: [uv[0], uv[1]],
        uv_max: [uv[2], uv[3]],
        flags,
        rotation_sin,
        rotation_cos,
        animation_id: 0,
        animation_tick: 0,
        proj_mode: super::PROJ_PLANAR,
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
pub(super) fn note_color(kind: Kind, note: &rbviewer_core::SceneNote) -> [f32; 4] {
    if let Some(tint) = note.tint {
        return [tint[0], tint[1], tint[2], 1.0];
    }
    if !note.red {
        return match kind {
            Kind::Long | Kind::SwitchLong => [0.55, 0.48, 0.52, 0.30],
            Kind::Slide | Kind::Slider => [0.30, 0.48, 0.58, 0.30],
            Kind::Tap => [0.45, 0.50, 0.62, 0.28],
        };
    }
    // Slider temporarily borrows the slide fallback palette.
    let c = match kind {
        Kind::Long => [1.0, 0.62, 0.22, 1.0],
        Kind::Slide | Kind::Slider => [0.18, 0.80, 0.95, 1.0],
        Kind::SwitchLong => [0.68, 0.50, 1.0, 1.0],
        Kind::Tap => [0.98, 0.35, 0.56, 1.0],
    };
    if note.top {
        mix_white(c, 0.22)
    } else {
        c
    }
}
