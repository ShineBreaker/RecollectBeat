//! Built-in ordinary-stage READY lettering.
use super::primitives::{push_bound_sprite_rotated, push_rect, push_sprite_rotated};
use super::skin::resolve_role_or_bound;
use super::{BoundSprite, ColorSpace, Instance, Skin, Sprite};
use rbviewer_core::layout::{PLAY_H, PLAY_W};
use rustc_hash::FxHashMap;

const SHEET_W: u32 = 448;
const SHEET_H: u32 = 512;
const NAMES: [&str; 6] = [
    "ready_text_00",
    "ready_text_01",
    "ready_text_02",
    "ready_text_03",
    "ready_text_all_00",
    "ready_text_all_01",
];

const fn cell(x: u32, y: u32, w: u32, h: u32) -> Sprite {
    Sprite { x, y, w, h }
}

struct Letters {
    // Two initials, two endings and two joined lines, as used by gmparts/ready.
    cells: [BoundSprite; 6],
    builtin: bool,
}

impl Letters {
    const BUILTIN: Self = Self {
        cells: [
            BoundSprite {
                sprite: cell(0, 0, 184, 150),
                atlas_w: SHEET_W,
                atlas_h: SHEET_H,
                fallback: false,
            },
            BoundSprite {
                sprite: cell(169, 152, 277, 52),
                atlas_w: SHEET_W,
                atlas_h: SHEET_H,
                fallback: false,
            },
            BoundSprite {
                sprite: cell(0, 153, 158, 102),
                atlas_w: SHEET_W,
                atlas_h: SHEET_H,
                fallback: false,
            },
            BoundSprite {
                sprite: cell(173, 209, 228, 47),
                atlas_w: SHEET_W,
                atlas_h: SHEET_H,
                fallback: false,
            },
            BoundSprite {
                sprite: cell(0, 256, 442, 150),
                atlas_w: SHEET_W,
                atlas_h: SHEET_H,
                fallback: false,
            },
            BoundSprite {
                sprite: cell(0, 408, 360, 102),
                atlas_w: SHEET_W,
                atlas_h: SHEET_H,
                fallback: false,
            },
        ],
        builtin: true,
    };

    fn from_skin(sk: &Skin) -> Option<Self> {
        let cells = sk.ready_letters()?;
        Some(Self {
            cells: *cells,
            builtin: false,
        })
    }

    /// Crop geometry and UVs together so letters never stretch behind the moving mask.
    #[allow(
        clippy::too_many_arguments,
        reason = "READY glyph placement retains independent atlas and geometry inputs."
    )]
    fn draw(
        &self,
        out: &mut Vec<Instance>,
        index: usize,
        center: [f32; 2],
        size: [f32; 2],
        reveal: f32,
        alpha: f32,
        add: bool,
    ) {
        if alpha <= 0.0 || reveal <= 0.0 {
            return;
        }
        let width = size[0] * reveal;
        let bound = &self.cells[index];
        if self.builtin {
            push_sprite_rotated(
                out,
                center[0] + (width - size[0]) * 0.5,
                center[1],
                width,
                size[1],
                &bound.sprite,
                bound.atlas_w,
                bound.atlas_h,
                [1.0, 1.0, 1.0, alpha],
                super::ColorSpace::Linear,
                0.0,
                add,
            );
        } else {
            push_bound_sprite_rotated(
                out,
                center[0] + (width - size[0]) * 0.5,
                center[1],
                width,
                size[1],
                bound,
                [1.0, 1.0, 1.0, alpha],
                super::ColorSpace::Linear,
                0.0,
                add,
            );
        }
        let Some(quad) = out.last_mut() else {
            return;
        };
        quad.uv_max[0] = quad.uv_min[0] + (quad.uv_max[0] - quad.uv_min[0]) * reveal;
    }
}

pub(super) fn build_hot(
    roles: &FxHashMap<String, Sprite>,
    sprites: &FxHashMap<String, Sprite>,
    atlas_w: u32,
    atlas_h: u32,
    fallback: Option<&Skin>,
) -> Option<[BoundSprite; 6]> {
    let mut cells = [BoundSprite::new(
        Sprite {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        },
        atlas_w,
        atlas_h,
        false,
    ); 6];
    for (slot, name) in cells.iter_mut().zip(NAMES) {
        *slot = resolve_role_or_bound(roles, sprites, atlas_w, atlas_h, fallback, name)?;
    }
    Some(cells)
}

struct Row {
    initial: [f32; 2],
    ending: [f32; 2],
    joined: [f32; 2],
    initial_size: [f32; 2],
    ending_size: [f32; 2],
    joined_size: [f32; 2],
    start: i32,
    shine: i32,
    exit_direction: f32,
}
const ROWS: [Row; 2] = [
    Row {
        initial: [212., 601.],
        ending: [426., 620.],
        joined: [343., 601.],
        initial_size: [184., 150.],
        ending_size: [274., 58.],
        joined_size: [442., 150.],
        start: 12,
        shine: 37,
        exit_direction: -1.,
    },
    Row {
        initial: [364., 694.],
        ending: [534., 706.],
        joined: [468., 694.],
        initial_size: [158., 102.],
        ending_size: [226., 64.],
        joined_size: [360., 102.],
        start: 20,
        shine: 44,
        exit_direction: 1.,
    },
];

pub(super) fn draw(
    out: &mut Vec<Instance>,
    tick: i32,
    skin: Option<&Skin>,
) -> std::ops::Range<u32> {
    let start = out.len() as u32;
    if !(1..111).contains(&tick) {
        return start..start;
    }
    let external = skin.and_then(Letters::from_skin);
    let art = external.as_ref().unwrap_or(&Letters::BUILTIN);
    let dim = (tick as f32 / 10.0).min(1.0) * ((110 - tick) as f32 / 15.0).min(1.0);
    if dim > 0.0 {
        push_rect(
            out,
            PLAY_W * 0.5,
            PLAY_H * 0.5,
            PLAY_W,
            PLAY_H,
            0.0,
            [0., 0., 0., (dim * 178.).floor() / 255.],
            ColorSpace::Linear,
        );
    }
    let exit = (tick - 96).clamp(0, 15) as f32;
    for (i, row) in ROWS.iter().enumerate() {
        let age = tick - row.start;
        if age < 0 {
            continue;
        }
        if age < 24 {
            let enter = (age as f32 / 10.).min(1.);
            let scale = (2. - enter).max(1.0996094);
            let initial = [row.initial[0] - 60. * (1. - enter), row.initial[1]];
            art.draw(
                out,
                i * 2,
                initial,
                row.initial_size.map(|x| x * scale),
                1.,
                enter,
                false,
            );
            let reveal = ((age - 10) as f32 / 14.).clamp(0., 1.);
            art.draw(
                out,
                i * 2 + 1,
                row.ending,
                row.ending_size,
                reveal,
                1.,
                false,
            );
        } else {
            let joined = [
                row.joined[0] + row.exit_direction * 2. * exit,
                row.joined[1],
            ];
            art.draw(
                out,
                4 + i,
                joined,
                row.joined_size,
                1.,
                1. - exit / 15.,
                false,
            );
        }
    }
    for (i, row) in ROWS.iter().enumerate() {
        let age = tick - row.shine;
        if (1..48).contains(&age) {
            let reveal = (age as f32 / 14.).min(1.);
            let fade = ((48 - age) as f32 / 34.).min(1.);
            art.draw(out, 4 + i, row.joined, row.joined_size, reveal, fade, true);
        }
    }
    if external.is_some() {
        start..start
    } else {
        start..out.len() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lettering_reveals_both_rows_sweeps_and_clears() {
        let frame = |tick| {
            let mut out = vec![];
            draw(&mut out, tick, None);
            out
        };
        assert!(frame(0).is_empty());
        assert_eq!(frame(10).len(), 1);
        assert_eq!(frame(15)[1].center, [170., 601.]);
        assert_eq!(frame(21)[2].center, [310., 694.]);
        let partial = frame(29);
        assert!((partial[2].half[0] - 68.5).abs() < 0.01);
        assert!((partial[2].uv_max[0] - (169. + 277. * 0.5) / SHEET_W as f32).abs() < 1e-6);
        assert_eq!(frame(80).iter().filter(|q| q.flags == 9).count(), 2);
        assert_eq!(frame(96).len(), 3);
        assert_eq!(frame(105)[1].center[0], 325.);
        assert_eq!(frame(105)[2].center[0], 486.);
        assert!(frame(111).is_empty());
        assert!(frame(130).is_empty());
    }
}
