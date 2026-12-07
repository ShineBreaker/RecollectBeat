//! Normal SCORE/COMBO artwork, positions and advances (0x10152600, K119).
use super::primitives::push_sprite;
use super::{Instance, Skin, Sprite};
use rbviewer_core::Scene;

#[derive(Clone, Copy)]
struct Glyph {
    sprite: Sprite,
    size: [f32; 2],
}

impl Glyph {
    fn native(sprite: Sprite) -> Self {
        Self {
            size: [sprite.w as f32, sprite.h as f32],
            sprite,
        }
    }
}

struct Digits {
    digits: [Glyph; 10],
    label: Glyph,
}

impl Digits {
    fn load(skin: &Skin, prefix: &str, label: &str) -> Option<Self> {
        let glyph = |name: &str| skin.role_or(name, name).copied().map(Glyph::native);
        let mut digits = [glyph(&format!("{prefix}_00"))?; 10];
        for (i, digit) in digits.iter_mut().enumerate().skip(1) {
            *digit = glyph(&format!("{prefix}_{i:02}"))?;
        }
        Some(Self {
            digits,
            label: glyph(label)?,
        })
    }

    // K167: the call to 0x10152600 registers centred 44x56 score digits
    // and 84x106 / 28x36 combo digits. The built-in rows share one letterform.
    fn from_sheet(
        skin: &Skin,
        row: u32,
        label: u32,
        digit_size: [f32; 2],
        label_size: [f32; 2],
    ) -> Option<Self> {
        let sheet = skin.role("hud_digits")?;
        let digit = |n| {
            Some(Glyph {
                sprite: sheet.cell(row * 10 + n, 10, 4)?,
                size: digit_size,
            })
        };
        let mut digits = [digit(0)?; 10];
        for (i, item) in digits.iter_mut().enumerate().skip(1) {
            *item = digit(i as u32)?;
        }
        let label = Glyph {
            sprite: skin.role("hud_labels")?.cell(label, 3, 2)?,
            size: label_size,
        };
        Some(Self { digits, label })
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        out: &mut Vec<Instance>,
        skin: &Skin,
        value: u32,
        center_x: f32,
        [y, label_y]: [f32; 2],
        advance: f32,
        srgb: bool,
    ) {
        let mut draw = |glyph: &Glyph, x, y| {
            push_sprite(
                out,
                x,
                y,
                glyph.size[0],
                glyph.size[1],
                &glyph.sprite,
                skin.atlas_w,
                skin.atlas_h,
                [1.0; 4],
                srgb,
            )
        };
        draw(&self.label, center_x, label_y);
        let count = value.checked_ilog10().unwrap_or(0).min(3) + 1;
        let mut x = center_x + (count - 1) as f32 * advance / 2.0;
        let mut number = value;
        for _ in 0..count {
            draw(&self.digits[(number % 10) as usize], x, y);
            number /= 10;
            x -= advance;
        }
    }
}

#[derive(Default)]
pub(super) struct ScorePanel {
    // Side (YOU/RIVAL), then blue/red for scores or white/yellow for combo.
    score: [[Option<Digits>; 2]; 2],
    combo: [[Option<Digits>; 2]; 2],
}

impl ScorePanel {
    pub(super) fn load(skin: &Skin) -> Self {
        Self {
            score: ["you", "rival"].map(|side| {
                ["blue", "red"].map(|color| {
                    Digits::load(
                        skin,
                        &format!("score_as_small_{color}"),
                        &format!("score_{side}_{color}"),
                    )
                    .or_else(|| {
                        let row = u32::from(color == "blue");
                        let label = 2 * u32::from(side == "rival") + row;
                        Digits::from_sheet(skin, row, label, [44., 56.], [124., 14.])
                    })
                })
            }),
            combo: ["big", "small"].map(|size| {
                ["white", "yellow"].map(|color| {
                    Digits::load(
                        skin,
                        &format!("combo_{size}_as_{color}"),
                        &format!("combo_{size}_{color}"),
                    )
                    .or_else(|| {
                        let gold = u32::from(color == "yellow");
                        let (digit_size, label_size) = if size == "big" {
                            ([84., 106.], [96., 20.])
                        } else {
                            ([28., 36.], [70., 14.])
                        };
                        Digits::from_sheet(skin, 2 + gold, 4 + gold, digit_size, label_size)
                    })
                })
            }),
        }
    }

    pub(super) fn local_rows(&self, red: bool, unbroken: bool) -> (bool, bool) {
        (
            self.score[0][usize::from(red)].is_some(),
            self.combo[0][usize::from(unbroken)].is_some(),
        )
    }

    pub(super) fn draw(
        &self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        skin: &Skin,
        colors: (bool, bool),
        hud_x: f32,
        srgb: bool,
    ) {
        for (side, readout) in scene.score_readouts.iter().enumerate() {
            let Some(values) = readout else { continue };
            let (red, score_y, score_label_y, combo_y, combo_label_y, width) = if side == 0 {
                (colors.1, 624.0, 582.0, 737.0, 807.0, 84.0)
            } else {
                (colors.0, 516.0, 560.0, 300.0, 269.0, 28.0)
            };
            if let Some(score) = &self.score[side][usize::from(red)] {
                score.draw(
                    out,
                    skin,
                    values.score,
                    hud_x,
                    [score_y, score_label_y],
                    44.0,
                    srgb,
                );
            }
            if let Some(combo) = &self.combo[side][usize::from(values.unbroken)] {
                combo.draw(
                    out,
                    skin,
                    values.combo,
                    hud_x,
                    [combo_y, combo_label_y],
                    width,
                    srgb,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_score_and_combo_keep_the_arcade_digit_centres_and_colour_rows() {
        let skin = Skin::builtin();
        let panel = ScorePanel::load(&skin);
        let sheet = skin.role("hud_digits").unwrap();
        for side in 0..2 {
            for variant in 0..2 {
                let score = panel.score[side][variant].as_ref().unwrap();
                let combo = panel.combo[side][variant].as_ref().unwrap();
                let combo_width = [84., 28.][side];
                for (digits, row, width, height) in [
                    (score, 1 - variant, 44., 56.),
                    (combo, 2 + variant, combo_width, [106., 36.][side]),
                ] {
                    let mut out = Vec::new();
                    digits.draw(&mut out, &skin, 0, 384., [320., 380.], width, false);
                    assert_eq!(out.len(), 2);
                    assert_eq!(out[1].center, [384., 320.]);
                    out.clear();
                    digits.draw(&mut out, &skin, 1207, 384., [320., 380.], width, false);
                    assert_eq!(out.len(), 5);
                    for (i, digit) in [7, 0, 2, 1].into_iter().enumerate() {
                        let glyph = &out[i + 1];
                        let cell = sheet.cell(10 * row as u32 + digit, 10, 4).unwrap();
                        assert_eq!(glyph.half, [width / 2., height / 2.]);
                        assert_eq!(glyph.center, [384. + (1.5 - i as f32) * width, 320.]);
                        assert_eq!(
                            glyph.uv_min,
                            [
                                cell.x as f32 / skin.atlas_w as f32,
                                cell.y as f32 / skin.atlas_h as f32,
                            ]
                        );
                    }
                }
            }
        }
    }
}
