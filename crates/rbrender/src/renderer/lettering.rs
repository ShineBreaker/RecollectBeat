//! Built-in lettering shares one atlas. Each cutout is independently replaceable.
use super::primitives::{push_bound_sprite_rotated, push_sprite_rotated};
use super::skin::HotRole;
use super::{Instance, Skin, Sprite};

pub(super) const SHEET_SIZE: [u32; 2] = [1024, 432];

pub(super) struct Glyph {
    role: HotRole,
    cell: Sprite,
}

pub(super) const fn glyph(role: HotRole, x: u32, y: u32, w: u32, h: u32) -> Glyph {
    Glyph {
        role,
        cell: Sprite { x, y, w, h },
    }
}

impl Glyph {
    #[allow(
        clippy::too_many_arguments,
        reason = "Glyph placement, opacity and filtering vary independently."
    )]
    pub(super) fn draw(
        &self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        center: [f32; 2],
        scale: [f32; 2],
        alpha: u8,
        add: bool,
        nearest: bool,
    ) {
        if alpha == 0 || scale.contains(&0.0) {
            return;
        }
        let external = skin.and_then(|sk| sk.hot_bound(self.role));
        let color = [1.0, 1.0, 1.0, f32::from(alpha) / 255.0];
        if let Some(bound) = external {
            let [w, h] = bound.size_or(self.cell.w as f32, self.cell.h as f32);
            push_bound_sprite_rotated(
                out,
                center[0],
                center[1],
                w * scale[0],
                h * scale[1],
                bound,
                color,
                super::ColorSpace::Linear,
                0.0,
                add,
            );
        } else {
            let [w, h] = SHEET_SIZE;
            push_sprite_rotated(
                out,
                center[0],
                center[1],
                self.cell.w as f32 * scale[0],
                self.cell.h as f32 * scale[1],
                &self.cell,
                w,
                h,
                color,
                super::ColorSpace::Linear,
                0.0,
                add,
            );
        }
        let Some(quad) = out.last_mut() else {
            return;
        };
        if external.is_none() {
            quad.flags |= 512;
        }
        if nearest && external.is_none_or(|b| b.nearest != Some(false)) {
            quad.flags |= 32;
        }
    }
}
