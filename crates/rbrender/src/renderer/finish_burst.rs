//!, /. The four 120-step finish bursts share
//! one choreography. EXCELLENT enlarges it and adds a horizontally mirrored copy.
use super::primitives::{push_bound_sprite_rotated, push_rotated_rect, push_sprite_rotated};
use super::skin::resolve_role_or_bound;
use super::{BoundSprite, Instance, Skin, Sprite};
use rustc_hash::FxHashMap;

const fn cell(x: u32, y: u32, w: u32, h: u32) -> Sprite {
    Sprite { x, y, w, h }
}

const CLEF: Sprite = cell(531, 250, 156, 126);
const CLEF_OUTLINE: Sprite = cell(850, 250, 156, 126);
const STAR: Sprite = cell(692, 252, 46, 44);
const COLUMN: Sprite = cell(742, 250, 64, 106);
const STREAKS: Sprite = cell(812, 250, 26, 117);
const GOLD: [f32; 3] = [0.70, 0.51, 0.012];
const TONES: [&str; 28] = [
    "ef_tone_00",
    "ef_tone_01",
    "ef_tone_02",
    "ef_tone_03",
    "ef_tone_04",
    "ef_tone_05",
    "ef_tone_06",
    "ef_tone_07",
    "ef_tone_08",
    "ef_tone_09",
    "ef_tone_10",
    "ef_tone_11",
    "ef_tone_12",
    "ef_tone_13",
    "ef_tone_14",
    "ef_tone_15",
    "ef_tone_16",
    "ef_tone_17",
    "ef_tone_18",
    "ef_tone_19",
    "ef_tone_20",
    "ef_tone_21",
    "ef_tone_22",
    "ef_tone_23",
    "ef_tone_24",
    "ef_tone_25",
    "ef_tone_26",
    "ef_tone_27",
];
const NOTES: [&str; 4] = ["onpu_04", "onpu_05", "onpu_06", "onpu_02"];
const STARS: [&str; 3] = ["full_ef_02", "full_ef_b02", "full_ef_b03"];

pub(super) struct HotFinishBurst {
    pub(super) eff_red: Option<BoundSprite>,
    pub(super) line: Option<BoundSprite>,
    pub(super) tones: [Option<BoundSprite>; 28],
    pub(super) notes: [Option<BoundSprite>; 4],
    pub(super) stars: [Option<BoundSprite>; 3],
}

pub(super) fn build_hot(
    roles: &FxHashMap<String, Sprite>,
    sprites: &FxHashMap<String, Sprite>,
    atlas_w: u32,
    atlas_h: u32,
    fallback: Option<&Skin>,
) -> HotFinishBurst {
    let get = |name| resolve_role_or_bound(roles, sprites, atlas_w, atlas_h, fallback, name);
    HotFinishBurst {
        eff_red: get("fullcombo_eff_red"),
        line: get("eff_line_00"),
        tones: std::array::from_fn(|pose| get(TONES[pose])),
        notes: std::array::from_fn(|pose| get(NOTES[pose])),
        stars: std::array::from_fn(|color| get(STARS[color])),
    }
}

// AFP interpolates the 0..256 channel before storing its 8-bit colour.
fn opacity(start: i32, end: i32, age: i32, length: i32) -> f32 {
    let remaining = length - age.clamp(0, length);
    let fixed = (start * remaining + end * (length - remaining)) / length;
    (fixed - i32::from(fixed > 128)) as f32 / 255.0
}

struct Burst<'a> {
    out: &'a mut Vec<Instance>,
    hot: Option<&'a HotFinishBurst>,
    frame: i32,
    excellent: bool,
    rival: bool,
    mirror: bool,
    srgb: super::ColorSpace,
}

impl Burst<'_> {
    fn scale(&self) -> f32 {
        if self.excellent {
            1638.0 / 1024.0
        } else {
            1.0
        }
    }

    fn center(&self, x: f32, y: f32) -> [f32; 2] {
        let scale = self.scale();
        let dx = (x - 384.0) * scale;
        let y = if self.excellent {
            y * scale - 659.7344
        } else {
            y
        };
        let height = if self.excellent { 1302.0 } else { 1360.0 };
        [
            if self.mirror { 384.0 - dx } else { 384.0 + dx },
            if self.rival { height - y } else { y },
        ]
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Burst rendering retains independent geometry and style values."
    )]
    fn sprite(
        &mut self,
        external: Option<&BoundSprite>,
        fallback: Sprite,
        [x, y]: [f32; 2],
        [w, h]: [f32; 2],
        angle: f32,
        alpha: f32,
        tint: [f32; 3],
    ) {
        if alpha <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let [cx, cy] = self.center(x, y);
        let rotation = if self.mirror == self.rival {
            -angle
        } else {
            angle
        };
        if let Some(bound) = external {
            push_bound_sprite_rotated(
                self.out,
                cx,
                cy,
                w * self.scale(),
                h * self.scale(),
                bound,
                [1.0, 1.0, 1.0, alpha],
                self.srgb,
                rotation.to_radians(),
                true,
            );
        } else {
            let [w_sheet, h_sheet] = super::lettering::SHEET_SIZE;
            let [r, g, b] = tint;
            push_sprite_rotated(
                self.out,
                cx,
                cy,
                w * self.scale(),
                h * self.scale(),
                &fallback,
                w_sheet,
                h_sheet,
                [r, g, b, alpha],
                self.srgb,
                rotation.to_radians(),
                true,
            );
            if let Some(quad) = self.out.last_mut() {
                quad.flags |= 512;
            }
        }
        let Some(quad) = self.out.last_mut() else {
            return;
        };
        if self.mirror {
            std::mem::swap(&mut quad.uv_min[0], &mut quad.uv_max[0]);
        }
        if self.rival {
            std::mem::swap(&mut quad.uv_min[1], &mut quad.uv_max[1]);
        }
    }

    fn shafts(&mut self) {
        // The bright edge of the vertical pair stays at y=1112. Horizontal
        // shafts and their narrower streaks grow from separate anchors.
        const SY: [u16; 60] = [
            0, 750, 2023, 3406, 4769, 6024, 7094, 7872, 8192, 8176, 8140, 8091, 8033, 7968, 7898,
            7824, 7746, 7665, 7582, 7496, 7409, 7321, 7231, 7140, 7047, 6955, 6861, 6766, 6672,
            6576, 6480, 6384, 6288, 6192, 6095, 5999, 5903, 5807, 5711, 5615, 5521, 5426, 5332,
            5240, 5147, 5056, 4966, 4878, 4791, 4705, 4622, 4541, 4463, 4389, 4319, 4254, 4196,
            4147, 4111, 4096,
        ];
        let Some(&sy) = SY.get(self.frame as usize) else {
            return;
        };
        let sy = f32::from(sy) / 1024.0;
        let t = self.frame as f32;
        let fade = opacity(256, 0, self.frame - 8, 51);
        let wide = if t <= 8.0 { 10.0 } else { 14.0 - sy * 0.5 };
        let hot = self.hot;
        let eff_red = hot.and_then(|hot| hot.eff_red.as_ref());
        let line_sprite = hot.and_then(|hot| hot.line.as_ref());
        for width in [5.0, wide] {
            self.sprite(
                eff_red,
                COLUMN,
                [385.0, 1112.0 - sy * 53.0],
                [64.0 * width, 106.0 * sy],
                0.0,
                fade,
                GOLD,
            );
        }
        let (cross_w, cross_h, streak_w, streak_h) = if t <= 5.0 {
            (1.0 + 0.8 * t, 7.34 * t / 5.0, 1.0, t / 5.0)
        } else if t <= 8.0 {
            let f = (t - 5.0) / 3.0;
            (
                5.0 - 3.0 * f,
                7.34 + 11.38 * f,
                1.0 - 0.5 * f,
                1.0 + 2.0 * f,
            )
        } else {
            let f = (t - 8.0) / 52.0;
            (2.0 * (1.0 - f), 18.72 + 0.168 * f, 0.5 * (1.0 - f), 3.0)
        };
        for (dir, root, line) in [(1.0, 283.0, 289.0), (-1.0, 491.0, 497.0)] {
            let angle = dir * 90.0;
            for _ in 0..2 {
                self.sprite(
                    eff_red,
                    COLUMN,
                    [root + dir * 53.0 * cross_h, 1099.0],
                    [64.0 * cross_w, 106.0 * cross_h],
                    angle,
                    1.0,
                    GOLD,
                );
            }
            self.sprite(
                line_sprite,
                STREAKS,
                [line + dir * 225.0 * streak_h, 1098.0],
                [100.0 * streak_w, 450.0 * streak_h],
                angle,
                1.0,
                GOLD,
            );
        }
    }

    fn dust(&mut self, x: f32, age: i32, alpha: f32) {
        if !(0..56).contains(&age) || alpha <= 0.0 {
            return;
        }
        // The initial sixteen poses have trimmed bitmap rectangles. The
        // remaining twelve share the full canvas and registration point.
        const TRIM: [(u16, u16, i16, i16); 16] = [
            (170, 140, 214, 0),
            (80, 100, 104, 50),
            (130, 160, 94, 0),
            (160, 160, 104, 50),
            (200, 200, 84, 90),
            (220, 230, 102, 50),
            (250, 240, 134, 20),
            (270, 270, 114, 50),
            (280, 260, 104, 60),
            (280, 320, 104, 0),
            (280, 320, 104, 0),
            (300, 320, 84, 0),
            (330, 320, 54, 0),
            (330, 320, 54, 0),
            (330, 320, 54, 0),
            (300, 320, 84, 0),
        ];
        let pose = age as usize / 2;
        let tone = self.hot.and_then(|hot| hot.tones[pose].as_ref());
        if tone.is_some() {
            let (w, h, dx, dy) = TRIM.get(pose).copied().unwrap_or((384, 320, 0, 0));
            self.sprite(
                tone,
                CLEF,
                [x + f32::from(dx), 1031.0 + f32::from(dy)],
                [2.0 * f32::from(w), 2.0 * f32::from(h)],
                0.0,
                alpha,
                [1.0; 3],
            );
        } else {
            let [cx, cy] = self.center(x + 76.0, 1084.0);
            let scale = self.scale();
            push_rotated_rect(
                self.out,
                cx,
                cy,
                620.0 * scale,
                560.0 * scale,
                0.0,
                [1.0, 0.83, 0.50, alpha],
                self.srgb,
                0.0,
            );
            let Some(quad) = self.out.last_mut() else {
                return;
            };
            quad.flags = 2048 | 8;
            quad.uv_min = [
                if self.mirror { -1.0 } else { 1.0 },
                if self.rival { -1.0 } else { 1.0 },
            ];
            quad.uv_max = quad.uv_min;
            quad.radius = pose as f32;
        }
    }

    fn clefs(&mut self) {
        let age = self.frame - 5;
        if !(0..54).contains(&age) {
            return;
        }
        let t = age as f32;
        let split = t.min(7.0) * 83.0 / 7.0;
        let twips = |offset: f32| (20.0 * offset).floor() / 20.0;
        let right = 384.0 + twips(split + (t - 7.0).max(0.0) * 57.0 / 47.0);
        let left = 384.0 + twips(-split - (t - 7.0).max(0.0));
        let flash = opacity(256, 0, age, 20);
        let alpha = if age <= 10 {
            flash
        } else {
            opacity(128, 0, age - 10, 44)
        };
        let gold = opacity(256, 0, age, 54);
        let hot = self.hot;
        let notes = hot.map(|hot| &hot.notes);
        for (index, x, scale, a, tint) in [
            (0, 384.0, 1.0, flash, [1.0, 0.93, 0.68]),
            (1, right, 2.0, alpha, [1.0, 0.73, 0.64]),
            (2, left, 2.0, alpha, [0.65, 0.82, 1.0]),
            (3, 384.0, 2.0 + 0.1 * t / 54.0, gold, [0.85, 0.64, 0.0]),
        ] {
            let external = notes.and_then(|notes| notes[index].as_ref());
            self.sprite(
                external,
                if index == 3 { CLEF_OUTLINE } else { CLEF },
                [x, 1031.0],
                [392.0 * scale, 318.0 * scale],
                0.0,
                a,
                tint,
            );
        }
        self.dust(right, age, alpha);
        self.dust(left, age, alpha);
    }

    fn stars(&mut self) {
        // Sixteen stationary emitters, three colours. Each spin blinks for
        // three steps in every five as it expands and then contracts.
        const STARS: [(i32, i16, i16, usize); 16] = [
            (5, 653, 788, 1),
            (5, 365, 1089, 2),
            (5, 636, 1147, 1),
            (5, 282, 1286, 2),
            (5, 298, 1109, 1),
            (5, 718, 1077, 1),
            (10, 646, 1053, 0),
            (15, 108, 1080, 0),
            (15, 574, 1077, 2),
            (26, 33, 1071, 2),
            (26, 302, 1053, 0),
            (26, 280, 1290, 0),
            (35, 594, 980, 0),
            (35, 673, 764, 2),
            (40, 325, 1033, 1),
            (45, 365, 1088, 0),
        ];
        const COLORS: [[f32; 3]; 3] = [[1.0, 0.55, 0.78], [0.58, 0.83, 1.0], [0.69, 1.0, 0.46]];
        let stars = self.hot.map(|hot| &hot.stars);
        for (start, x, y, color) in STARS {
            let t = self.frame - start;
            if !(1..45).contains(&t) || t % 5 >= 3 {
                continue;
            }
            let scale = if t <= 15 {
                t.min(14) as f32 / 15.0
            } else {
                (45 - t) as f32 / 30.0
            };
            let external = stars.and_then(|stars| stars[color].as_ref());
            self.sprite(
                external,
                STAR,
                [f32::from(x), f32::from(y)],
                [46.0 * scale, 44.0 * scale],
                3.0 * t as f32,
                1.0,
                COLORS[color],
            );
        }
    }
}

pub(super) fn draw(
    out: &mut Vec<Instance>,
    age: i32,
    grade: crate::FinishGrade,
    slot: crate::PlayerSlot,
    skin: Option<&Skin>,
    srgb: super::ColorSpace,
) {
    let excellent = grade.is_excellent();
    let rival = slot.is_rival();
    if !(0..88).contains(&age) {
        return;
    }
    for &mirror in if excellent {
        &[false, true][..]
    } else {
        &[false][..]
    } {
        let hot = skin.map(Skin::finish_burst);
        let mut burst = Burst {
            out,
            hot,
            frame: age,
            excellent,
            rival,
            mirror,
            srgb,
        };
        burst.dust(384.0, age, 1.0);
        burst.clefs();
        burst.shafts();
        burst.stars();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::ColorSpace;
    use crate::{FinishGrade, PlayerSlot};

    fn quads(age: i32, excellent: bool, rival: bool, skin: Option<&Skin>) -> Vec<Instance> {
        let mut out = Vec::new();
        draw(
            &mut out,
            age,
            if excellent {
                FinishGrade::Excellent
            } else {
                FinishGrade::FullCombo
            },
            if rival {
                PlayerSlot::Rival
            } else {
                PlayerSlot::Local
            },
            skin,
            ColorSpace::Linear,
        );
        out
    }

    #[test]
    fn last_star_uses_the_side_specific_mirror_axis() {
        for (excellent, axis) in [(false, 1360.), (true, 1302.)] {
            let lower = quads(87, excellent, false, None);
            let upper = quads(87, excellent, true, None);
            assert_eq!(lower.len(), if excellent { 2 } else { 1 });
            assert_eq!(upper.len(), lower.len());
            for (a, b) in lower.iter().zip(upper) {
                assert_eq!(a.center[0], b.center[0]);
                assert_eq!(a.center[1] + b.center[1], axis);
                assert_eq!(a.uv_min[1], b.uv_max[1]);
            }
            if excellent {
                assert_eq!(lower[0].center[0] + lower[1].center[0], 768.);
                assert_eq!(lower[0].uv_min[0], lower[1].uv_max[0]);
            }
            assert!(quads(88, excellent, false, None).is_empty());
        }
    }

    #[test]
    fn partial_atlas_replaces_only_the_named_shafts() {
        let mut skin = Skin::builtin();
        skin.sprites
            .insert("fullcombo_eff_red".into(), cell(4, 8, 8, 16));
        let builtin = quads(8, false, false, None);
        let imported = quads(8, false, false, Some(&skin));
        assert_eq!(builtin.len(), imported.len());
        let mut replaced = 0;
        for (a, b) in builtin.iter().zip(imported) {
            assert_eq!(a.center, b.center);
            assert_eq!(a.half, b.half);
            if a.flags != b.flags {
                assert_eq!(a.flags ^ b.flags, 512);
                replaced += 1;
            } else {
                assert_eq!(a.uv_min, b.uv_min);
            }
        }
        assert_eq!(replaced, 6);
    }
}
