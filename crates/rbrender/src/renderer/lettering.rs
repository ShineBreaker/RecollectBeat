//! Built-in lettering shares one atlas. Each cutout is independently replaceable.
use super::primitives::push_sprite_rotated;
use super::{Instance, Skin, Sprite};

pub(super) const SHEET_SIZE: [u32; 2] = [1024, 432];

pub(super) struct Glyph {
    name: &'static str,
    cell: Sprite,
}

pub(super) const fn glyph(name: &'static str, x: u32, y: u32, w: u32, h: u32) -> Glyph {
    Glyph {
        name,
        cell: Sprite { x, y, w, h },
    }
}

impl Glyph {
    #[allow(clippy::too_many_arguments)]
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
        let external =
            skin.and_then(|sk| Some((sk.role_or(self.name, self.name)?, sk.atlas_w, sk.atlas_h)));
        let [w, h] = SHEET_SIZE;
        let (sprite, w, h) = external.unwrap_or((&self.cell, w, h));
        push_sprite_rotated(
            out,
            center[0],
            center[1],
            self.cell.w as f32 * scale[0],
            self.cell.h as f32 * scale[1],
            sprite,
            w,
            h,
            [1.0, 1.0, 1.0, f32::from(alpha) / 255.0],
            false,
            0.0,
            add,
        );
        let quad = out.last_mut().unwrap();
        if external.is_none() {
            quad.flags |= 512;
        }
        if nearest {
            quad.flags |= 32;
        }
    }
}
