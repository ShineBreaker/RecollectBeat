use super::*;

impl NoteClips<'_> {
    /// HARD/HP HUD from `gmparts/gmbase_01`.
    ///
    /// The layout is the original's HP presentation: the versus bar at y=615 (frame
    /// `reflesia_life_gauge_line`, fills anchored on the centre), the two Just Reflec
    /// panels at y=360/956, YOUR/RIVAL HP digits at y=711/518, combos at y=783/300 and
    /// the HARD judge row at y=973. The body shakes with `gmbase_01`; the bar rides its
    /// own curve, 0.35/0.65/0.95 px right of the body on frames 5-7.
    #[allow(
        clippy::too_many_arguments,
        reason = "Gauge rendering keeps scene, palette, and layout inputs explicit."
    )]
    pub fn hard_hud(
        self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        skin: Option<&Skin>,
        colors: (bool, bool),
        show_rival: crate::OpponentVisibility,
        hud_x: f32,
        bar_x: f32,
        srgb: crate::renderer::ColorSpace,
    ) {
        let hud = skin.map(Skin::hud);
        // Versus HP bar: the frame carries the baked YOUR/RIVAL HP letters.
        if !draw_sprite(
            out,
            hud.and_then(|hud| hud.life_line.as_ref()),
            bar_x,
            615.0,
            1.0,
            srgb,
        ) {
            builtin_life_bar(out, bar_x, srgb);
        }
        self.life_gauge(
            out,
            skin,
            scene.life[1],
            hud_x + 140.0,
            615.0,
            crate::PlayerSlot::Rival,
            srgb,
        );
        self.life_gauge(
            out,
            skin,
            scene.life[0],
            hud_x - 140.0,
            615.0,
            crate::PlayerSlot::Local,
            srgb,
        );
        // Just Reflec panels. The HARD judge row lives inside the lower panel.
        if let Some(charge) = scene.display_gauges {
            if show_rival.is_shown() {
                draw_sprite(
                    out,
                    hud.and_then(|hud| hud.base_rival.as_ref()),
                    hud_x,
                    360.0,
                    1.0,
                    srgb,
                );
                self.jr_gauge(
                    out,
                    skin,
                    charge[1],
                    hud_x,
                    354.0,
                    if colors.0 {
                        crate::Palette::Red
                    } else {
                        crate::Palette::Blue
                    },
                    srgb,
                );
            }
            draw_sprite(
                out,
                hud.and_then(|hud| hud.hard_base_you.as_ref()),
                hud_x,
                956.0,
                1.0,
                srgb,
            );
            self.jr_gauge(
                out,
                skin,
                charge[0],
                hud_x,
                947.0,
                if colors.1 {
                    crate::Palette::Red
                } else {
                    crate::Palette::Blue
                },
                srgb,
            );
        }
        // HP labels and digits.
        let you_label = hud.and_then(|hud| hud.life_side_labels[usize::from(!colors.1)].as_ref());
        let rival_label =
            hud.and_then(|hud| hud.life_side_labels[2 + usize::from(!colors.0)].as_ref());
        // The built-in skin packs the two words as `life_labels` cells 0..3
        // (YOU red/blue, RIVAL red/blue); a reference atlas carries them per side.
        let label = |out: &mut Vec<_>, sprite: Option<&BoundSprite>, cell: u32, x, y| {
            if draw_sprite(out, sprite, x, y, 1.0, srgb) {
                return;
            }
            if let Some(bound) = hud.and_then(|hud| hud.life_labels.as_ref()?.cell(cell, 4, 1)) {
                push_bound_sprite(
                    out,
                    x,
                    y,
                    bound.sprite.w as f32,
                    bound.sprite.h as f32,
                    &bound,
                    [1.0; 4],
                    srgb,
                );
            }
        };
        label(out, rival_label, if colors.0 { 2 } else { 3 }, hud_x, 580.0);
        self.life_digits(out, skin, scene.life[1], hud_x, 518.0, srgb);
        label(out, you_label, if colors.1 { 0 } else { 1 }, hud_x, 651.0);
        self.life_digits(out, skin, scene.life[0], hud_x, 711.0, srgb);
        // Combos: the label is always visible, the digits only while the combo runs.
        let rival_unbroken = scene.score_readouts[1].is_some_and(|readout| readout.unbroken);
        let you_unbroken = scene.score_readouts[0].is_some_and(|readout| readout.unbroken);
        if show_rival.is_shown() {
            self.combo_row(
                out,
                skin,
                scene.score_readouts[1].map_or(0, |readout| readout.combo),
                hud_x,
                300.0,
                269.0,
                if rival_unbroken {
                    crate::UnbrokenState::Unbroken
                } else {
                    crate::UnbrokenState::Broken
                },
                srgb,
            );
        }
        self.combo_row(
            out,
            skin,
            scene.score_readouts[0].map_or(0, |readout| readout.combo),
            hud_x,
            783.0,
            815.0,
            if you_unbroken {
                crate::UnbrokenState::Unbroken
            } else {
                crate::UnbrokenState::Broken
            },
            srgb,
        );
        // HARD judge row: the lower panel's own anchors (reflesia_gauge_you).
        if let Some(hud) = hud.filter(|hud| hud.counter_row) {
            let anchors = [
                (488, 973, 540),
                (405, 973, 459),
                (322, 973, 375),
                (238, 973, 292),
                (156, 973, 208),
            ];
            for ((label, (x, y, right)), mut value) in
                hud.count_labels.iter().zip(anchors).zip(scene.judge_counts)
            {
                let alpha = if value == 0 { 0.5 } else { 1.0 };
                draw_sprite(
                    out,
                    label.as_ref(),
                    hud_x - 257.0 + x as f32,
                    y as f32,
                    alpha,
                    srgb,
                );
                for digit in 0..4 {
                    draw_sprite(
                        out,
                        hud.count_digits[(value % 10) as usize].as_ref(),
                        hud_x - 257.0 + (right - 9 * digit) as f32,
                        972.0,
                        alpha,
                        srgb,
                    );
                    value /= 10;
                }
            }
            // The HARD scene places the AR digits to the left of its decimal point.
            let mut rate = scene.achievement_tenths;
            for (i, x) in [473, 464, 456, 447].into_iter().enumerate() {
                if i > 1 && rate == 0 {
                    break;
                }
                let table = if i == 0 {
                    &hud.ars_digits
                } else {
                    &hud.ar_digits
                };
                draw_sprite(
                    out,
                    table[(rate % 10) as usize].as_ref(),
                    hud_x - 257.0 + x as f32,
                    972.0,
                    1.0,
                    srgb,
                );
                rate /= 10;
            }
            // The authored panel also carries the "AR" word, which the digit pass
            // does not cover (reflesia_gauge_you, 436,48).
            draw_sprite(
                out,
                hud.judge_ar.as_ref(),
                hud_x - 257.0 + 436.0,
                972.0,
                1.0,
                srgb,
            );
            draw_sprite(
                out,
                hud.ar_per_white.as_ref(),
                hud_x + 233.0,
                972.0,
                1.0,
                srgb,
            );
        }
    }

    /// One side of the versus bar. The scene reveals one pixel per life point; a skin
    /// without the movie falls back to clipping the flat texture from the centre end.
    #[allow(
        clippy::too_many_arguments,
        reason = "Gauge rendering keeps independent bar geometry and state explicit."
    )]
    fn life_gauge(
        self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        life: Life,
        center_x: f32,
        y: f32,
        rival: crate::PlayerSlot,
        srgb: crate::renderer::ColorSpace,
    ) {
        let role = if rival.is_rival() {
            Role::LifeGaugeRival
        } else {
            Role::LifeGaugeYou
        };
        let tick = (life.fraction() * 240.0).round() as i32;
        if self.sprite(out, role, (center_x, y), tick, 1.0, 0.0, 1.0) {
            return;
        }
        let Some(bound) = skin.and_then(|sk| {
            let hud = sk.hud();
            if rival.is_rival() {
                hud.life_rival.as_ref()
            } else {
                hud.life_you.as_ref()
            }
        }) else {
            builtin_life_fill(out, center_x, y, life, rival, srgb);
            return;
        };
        let full = bound.sprite.w as f32;
        let width = (life.fraction() * full).round().max(0.0);
        if width <= 0.0 {
            return;
        }
        let center = if rival.is_rival() {
            center_x - 120.0 + width * 0.5
        } else {
            center_x + 120.0 - width * 0.5
        };
        push_bound_sprite(
            out,
            center,
            y,
            full,
            bound.sprite.h as f32,
            bound,
            [1.0; 4],
            srgb,
        );
        let Some(quad) = out.last_mut() else {
            return;
        };
        let coverage = width / full;
        if rival.is_rival() {
            quad.uv_max[0] = quad.uv_min[0] + (quad.uv_max[0] - quad.uv_min[0]) * coverage;
        } else {
            quad.uv_min[0] = quad.uv_max[0] - (quad.uv_max[0] - quad.uv_min[0]) * coverage;
        }
        quad.half[0] = width * 0.5;
    }

    /// HP digits at the 74 px authored cell. picks the red family when the
    /// value is at most one third of the maximum; a skin without it tints the yellow one.
    fn life_digits(
        self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        life: Life,
        center_x: f32,
        y: f32,
        srgb: crate::renderer::ColorSpace,
    ) {
        let hud = skin.map(Skin::hud);
        let red = life.low();
        let has_red = hud.and_then(|hud| hud.life_digits[0][0].as_ref()).is_some();
        let (family, tint) = if red && has_red {
            (0, [1.0; 4])
        } else if red {
            (1, [1.0, 0.24, 0.24, 1.0])
        } else {
            (1, [1.0; 4])
        };
        // The built-in skin has no life glyphs; its shared digit sheet carries white,
        // red and yellow rows (0 red, 2 white, 3 yellow).
        let sheet_row = if red { 0 } else { 3 };
        let mut value = life.display().max(0);
        let width = 74.0;
        let shift = if value >= 1000 {
            width * 1.5
        } else if value >= 100 {
            width
        } else if value >= 10 {
            width * 0.5
        } else {
            0.0
        };
        let mut x = center_x + shift;
        loop {
            let digit = (value % 10) as u32;
            let glyph = hud.and_then(|hud| {
                let bound = hud.life_digits[family][digit as usize].as_ref()?;
                Some((*bound, [bound.sprite.w as f32, bound.sprite.h as f32]))
            });
            let (bound, size) = match glyph {
                Some(found) => found,
                None => {
                    let Some(hud) = hud else {
                        return;
                    };
                    let Some(bound) = hud
                        .hud_digits
                        .as_ref()
                        .and_then(|sheet| sheet.cell(sheet_row * 10 + digit, 10, 4))
                    else {
                        return;
                    };
                    (bound, [width, 92.0])
                }
            };
            push_bound_sprite(out, x, y, size[0], size[1], &bound, tint, srgb);
            x -= width;
            value /= 10;
            if value == 0 {
                break;
            }
        }
    }

    /// Combo digits and label, white when the player has no miss yet, else yellow
    ///. The digits hide at combo 0; the label stays.
    #[allow(
        clippy::too_many_arguments,
        reason = "Gauge digits need explicit score, layout, and atlas inputs."
    )]
    fn combo_row(
        self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        value: u32,
        center_x: f32,
        digits_y: f32,
        label_y: f32,
        unbroken: crate::UnbrokenState,
        srgb: crate::renderer::ColorSpace,
    ) {
        let hud = skin.map(Skin::hud);
        let family = usize::from(unbroken.is_unbroken());
        if value > 0 {
            let mut rest = value;
            let width = 28.0;
            let shift = match value {
                1000.. => width * 1.5,
                100..=999 => width,
                10..=99 => width * 0.5,
                _ => 0.0,
            };
            let mut x = center_x + shift;
            while rest > 0 {
                let Some(bound) =
                    hud.and_then(|hud| hud.combo_digits[family][rest as usize % 10].as_ref())
                else {
                    break;
                };
                push_bound_sprite(
                    out,
                    x,
                    digits_y,
                    bound.sprite.w as f32,
                    bound.sprite.h as f32,
                    bound,
                    [1.0; 4],
                    srgb,
                );
                x -= width;
                rest /= 10;
            }
        }
        if let Some(bound) = hud.and_then(|hud| hud.combo_labels[family].as_ref()) {
            push_bound_sprite(
                out,
                center_x,
                label_y,
                bound.sprite.w as f32,
                bound.sprite.h as f32,
                bound,
                [1.0; 4],
                srgb,
            );
        }
    }
}

/// Built-in versus-bar frame: used when the skin carries no `reflesia_life_gauge_line`.
fn builtin_life_bar(out: &mut Vec<Instance>, center_x: f32, srgb: crate::renderer::ColorSpace) {
    use crate::renderer::primitives::push_rotated_rect;
    push_rect(
        out,
        center_x,
        615.0,
        532.0,
        20.0,
        9.0,
        [0.58, 0.47, 0.24, 1.0],
        srgb,
    );
    push_rect(
        out,
        center_x,
        615.0,
        524.0,
        12.0,
        5.0,
        [0.04, 0.05, 0.06, 1.0],
        srgb,
    );
    for side in [-1.0f32, 1.0] {
        push_rotated_rect(
            out,
            center_x + side * 260.0,
            615.0,
            14.0,
            22.0,
            4.0,
            [0.62, 0.50, 0.26, 1.0],
            srgb,
            std::f32::consts::FRAC_PI_4,
        );
    }
    push_rotated_rect(
        out,
        center_x,
        615.0,
        30.0,
        30.0,
        5.0,
        [0.62, 0.50, 0.26, 1.0],
        srgb,
        std::f32::consts::FRAC_PI_4,
    );
    push_rect(
        out,
        center_x,
        615.0,
        20.0,
        20.0,
        10.0,
        [0.05, 0.06, 0.08, 1.0],
        srgb,
    );
}

/// Built-in HP fill: red for the local side, amber for the rival, anchored on the centre.
fn builtin_life_fill(
    out: &mut Vec<Instance>,
    center_x: f32,
    y: f32,
    life: Life,
    rival: crate::PlayerSlot,
    srgb: crate::renderer::ColorSpace,
) {
    let width = (life.fraction() * 240.0).round().max(0.0);
    if width <= 0.0 {
        return;
    }
    // `center_x` is the centre of the half bar: the inner end sits 120 px towards the emblem.
    let (center, color) = if rival.is_rival() {
        (center_x - 120.0 + width * 0.5, [0.94, 0.70, 0.12, 1.0])
    } else {
        (center_x + 120.0 - width * 0.5, [0.85, 0.18, 0.14, 1.0])
    };
    push_rect(out, center, y, width, 12.0, 3.0, color, srgb);
    push_rect(
        out,
        center,
        y - 3.0,
        width,
        3.0,
        1.5,
        [1.0, 1.0, 1.0, 0.18],
        srgb,
    );
}
