//! Normal-mode HUD placements from gmbase_00 / cl_gauge_you (K111).
use super::lettering::{glyph, Glyph};
use super::note_animation::NoteClips;
use super::primitives::{push_rect, push_sprite};
use super::{Instance, Skin};
use crate::animation::Role;
use rbviewer_core::scene::Life;
use rbviewer_core::Scene;

macro_rules! digits {
    ($prefix:literal) => {
        [
            concat!($prefix, "00"),
            concat!($prefix, "01"),
            concat!($prefix, "02"),
            concat!($prefix, "03"),
            concat!($prefix, "04"),
            concat!($prefix, "05"),
            concat!($prefix, "06"),
            concat!($prefix, "07"),
            concat!($prefix, "08"),
            concat!($prefix, "09"),
        ]
    };
}

const COUNT_LABELS: [&str; 5] = [
    "cl_gauge_judge_just",
    "cl_gauge_judge_great",
    "cl_gauge_judge_good",
    "cl_gauge_judge_keep",
    "cl_gauge_judge_miss",
];
const COUNT_DIGITS: [&str; 10] = digits!("cl_gauge_judge_as_");
const CLEAR_FILL: Glyph = glyph("cl_gauge", 1, 386, 420, 20);
const CLEAR_OUTLINE: Glyph = glyph("cl_gauge_line", 426, 386, 502, 20);
const JR_RED: Glyph = glyph("jr_gauge_tubu_red", 1, 411, 98, 16);
const JR_BLUE: Glyph = glyph("jr_gauge_tubu_blue", 102, 411, 98, 16);

/// Reveal the left portion of the image at its native scale (K193).
fn draw_fill(
    out: &mut Vec<Instance>,
    skin: Option<&Skin>,
    art: &Glyph,
    left: f32,
    y: f32,
    width: f32,
) {
    if width <= 0.0 {
        return;
    }
    art.draw(
        out,
        skin,
        [left + width * 0.5, y],
        [1.0; 2],
        191,
        false,
        true,
    );
    let fill = out.last_mut().unwrap();
    let fraction = width / (2.0 * fill.half[0]);
    fill.uv_max[0] = fill.uv_min[0] + (fill.uv_max[0] - fill.uv_min[0]) * fraction;
    fill.half[0] = width * 0.5;
}

pub(super) fn has_counter_row(skin: &Skin) -> bool {
    COUNT_LABELS
        .iter()
        .chain(&COUNT_DIGITS)
        .all(|name| skin.role_or(name, name).is_some())
}

impl NoteClips<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn gauges(
        self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        skin: Option<&Skin>,
        colors: (bool, bool),
        show_rival: bool,
        hud_x: f32,
        srgb: bool,
    ) {
        let Some(charge) = scene.display_gauges else {
            return;
        };
        let draw = |out: &mut Vec<_>, name, x, y, alpha| {
            if let Some((sk, sprite)) = skin.and_then(|sk| Some((sk, sk.role_or(name, name)?))) {
                push_sprite(
                    out,
                    x,
                    y,
                    sprite.w as f32,
                    sprite.h as f32,
                    sprite,
                    sk.atlas_w,
                    sk.atlas_h,
                    [1.0, 1.0, 1.0, alpha],
                    srgb,
                );
            }
        };
        draw(out, "cl_gauge_base_you", hud_x, 968.0, 1.0);
        self.jr_gauge(out, skin, charge[0], hud_x, 947.0, colors.1, srgb);
        self.clear_gauge(out, skin, hud_x, scene.clear_display);
        if show_rival {
            let y = scene.geo.line_opponent as f32 + 156.0;
            draw(out, "cl_gauge_base_rival", hud_x, y, 1.0);
            self.jr_gauge(out, skin, charge[1], hud_x, y - 6.0, colors.0, srgb);
        }
        if skin.is_some_and(|sk| sk.has_counter_row) {
            let anchors = [
                (439, 74, 491),
                (337, 73, 391),
                (237, 73, 290),
                (136, 73, 190),
                (37, 73, 89),
            ];
            for ((label, (x, y, right)), mut value) in COUNT_LABELS
                .into_iter()
                .zip(anchors)
                .zip(scene.judge_counts)
            {
                let alpha = if value == 0 { 0.5 } else { 1.0 };
                draw(
                    out,
                    label,
                    hud_x - 257.0 + x as f32,
                    (924 + y) as f32,
                    alpha,
                );
                for digit in 0..4 {
                    draw(
                        out,
                        COUNT_DIGITS[(value % 10) as usize],
                        hud_x - 257.0 + (right - 9 * digit) as f32,
                        996.0,
                        alpha,
                    );
                    value /= 10;
                }
            }
        }
        let mut rate = scene.achievement_tenths;
        for (i, (x, y)) in [(484, 51), (468, 49), (456, 49), (446, 49)]
            .into_iter()
            .enumerate()
        {
            if i > 1 && rate == 0 {
                break;
            }
            let table = if i == 0 {
                &digits!("cl_gauge_ars_as_white_")
            } else {
                &digits!("cl_gauge_ar_as_white_")
            };
            draw(
                out,
                table[(rate % 10) as usize],
                hud_x - 257.0 + x as f32,
                (924 + y) as f32,
                1.0,
            );
            rate /= 10;
        }
        draw(out, "cl_gauge_ar_per_white", hud_x + 230.0, 975.0, 1.0);
    }

    /// HARD/HP HUD from `gmparts/gmbase_01` (K211).
    ///
    /// The layout is the original's HP presentation: the versus bar at y=615 (frame
    /// `reflesia_life_gauge_line`, fills anchored on the centre), the two Just Reflec
    /// panels at y=360/956, YOUR/RIVAL HP digits at y=711/518, combos at y=783/300 and
    /// the HARD judge row at y=973. The body shakes with `gmbase_01`; the bar rides its
    /// own curve, 0.35/0.65/0.95 px right of the body on frames 5-7.
    #[allow(clippy::too_many_arguments)]
    pub fn hard_hud(
        self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        skin: Option<&Skin>,
        colors: (bool, bool),
        show_rival: bool,
        hud_x: f32,
        bar_x: f32,
        srgb: bool,
    ) {
        let draw = |out: &mut Vec<_>, name, x, y, alpha| {
            let Some((sk, sprite)) = skin.and_then(|sk| Some((sk, sk.role_or(name, name)?))) else {
                return false;
            };
            push_sprite(
                out,
                x,
                y,
                sprite.w as f32,
                sprite.h as f32,
                sprite,
                sk.atlas_w,
                sk.atlas_h,
                [1.0, 1.0, 1.0, alpha],
                srgb,
            );
            true
        };
        // Versus HP bar: the frame carries the baked YOUR/RIVAL HP letters.
        if !draw(out, "reflesia_life_gauge_line", bar_x, 615.0, 1.0) {
            builtin_life_bar(out, bar_x, srgb);
        }
        self.life_gauge(out, skin, scene.life[1], hud_x + 140.0, 615.0, true, srgb);
        self.life_gauge(out, skin, scene.life[0], hud_x - 140.0, 615.0, false, srgb);
        // Just Reflec panels. The HARD judge row lives inside the lower panel.
        if let Some(charge) = scene.display_gauges {
            if show_rival {
                draw(out, "cl_gauge_base_rival", hud_x, 360.0, 1.0);
                self.jr_gauge(out, skin, charge[1], hud_x, 354.0, colors.0, srgb);
            }
            draw(out, "reflesia_gauge_base_you", hud_x, 956.0, 1.0);
            self.jr_gauge(out, skin, charge[0], hud_x, 947.0, colors.1, srgb);
        }
        // HP labels and digits.
        let you_label = if colors.1 {
            "life_you_red"
        } else {
            "life_you_blue"
        };
        let rival_label = if colors.0 {
            "life_rival_red"
        } else {
            "life_rival_blue"
        };
        // The built-in skin packs the two words as `life_labels` cells 0..3
        // (YOU red/blue, RIVAL red/blue); a reference atlas carries them per side.
        let label = |out: &mut Vec<_>, name, cell: u32, x, y| {
            if draw(out, name, x, y, 1.0) {
                return;
            }
            if let Some((sk, sprite)) =
                skin.and_then(|sk| Some((sk, sk.role("life_labels")?.cell(cell, 4, 1)?)))
            {
                push_sprite(
                    out,
                    x,
                    y,
                    sprite.w as f32,
                    sprite.h as f32,
                    &sprite,
                    sk.atlas_w,
                    sk.atlas_h,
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
        if show_rival {
            self.combo_row(
                out,
                skin,
                scene.score_readouts[1].map_or(0, |readout| readout.combo),
                hud_x,
                300.0,
                269.0,
                rival_unbroken,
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
            you_unbroken,
            srgb,
        );
        // HARD judge row: the lower panel's own anchors (reflesia_gauge_you).
        if skin.is_some_and(|sk| sk.has_counter_row) {
            let anchors = [
                (488, 973, 540),
                (405, 973, 459),
                (322, 973, 375),
                (238, 973, 292),
                (156, 973, 208),
            ];
            for ((label, (x, y, right)), mut value) in COUNT_LABELS
                .into_iter()
                .zip(anchors)
                .zip(scene.judge_counts)
            {
                let alpha = if value == 0 { 0.5 } else { 1.0 };
                draw(out, label, hud_x - 257.0 + x as f32, y as f32, alpha);
                for digit in 0..4 {
                    draw(
                        out,
                        COUNT_DIGITS[(value % 10) as usize],
                        hud_x - 257.0 + (right - 9 * digit) as f32,
                        972.0,
                        alpha,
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
                    &digits!("cl_gauge_ars_as_white_")
                } else {
                    &digits!("cl_gauge_ar_as_white_")
                };
                draw(
                    out,
                    table[(rate % 10) as usize],
                    hud_x - 257.0 + x as f32,
                    972.0,
                    1.0,
                );
                rate /= 10;
            }
            // The authored panel also carries the "AR" word, which the digit pass
            // does not cover (reflesia_gauge_you, 436,48).
            draw(out, "cl_gauge_judge_ar", hud_x - 257.0 + 436.0, 972.0, 1.0);
            draw(out, "cl_gauge_ar_per_white", hud_x + 233.0, 972.0, 1.0);
        }
    }

    /// One side of the versus bar. The scene reveals one pixel per life point; a skin
    /// without the movie falls back to clipping the flat texture from the centre end.
    #[allow(clippy::too_many_arguments)]
    fn life_gauge(
        self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        life: Life,
        center_x: f32,
        y: f32,
        rival: bool,
        srgb: bool,
    ) {
        let role = if rival {
            Role::LifeGaugeRival
        } else {
            Role::LifeGaugeYou
        };
        let tick = (life.fraction() * 240.0).round() as i32;
        if self.sprite(out, role, (center_x, y), tick, 1.0, 0.0, 1.0) {
            return;
        }
        let art = if rival {
            "reflesia_life_gauge_rival"
        } else {
            "reflesia_life_gauge_you"
        };
        let Some((sk, sprite)) = skin.and_then(|sk| Some((sk, sk.role_or(art, art)?))) else {
            builtin_life_fill(out, center_x, y, life, rival, srgb);
            return;
        };
        let full = sprite.w as f32;
        let width = (life.fraction() * full).round().max(0.0);
        if width <= 0.0 {
            return;
        }
        let center = if rival {
            center_x - 120.0 + width * 0.5
        } else {
            center_x + 120.0 - width * 0.5
        };
        push_sprite(
            out,
            center,
            y,
            full,
            sprite.h as f32,
            sprite,
            sk.atlas_w,
            sk.atlas_h,
            [1.0; 4],
            srgb,
        );
        let quad = out.last_mut().unwrap();
        let coverage = width / full;
        if rival {
            quad.uv_max[0] = quad.uv_min[0] + (quad.uv_max[0] - quad.uv_min[0]) * coverage;
        } else {
            quad.uv_min[0] = quad.uv_max[0] - (quad.uv_max[0] - quad.uv_min[0]) * coverage;
        }
        quad.half[0] = width * 0.5;
    }

    /// HP digits at the 74 px authored cell. 0x101529c0 picks the red family when the
    /// value is at most one third of the maximum; a skin without it tints the yellow one.
    fn life_digits(
        self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        life: Life,
        center_x: f32,
        y: f32,
        srgb: bool,
    ) {
        const RED: [&str; 10] = digits!("life_as_red_");
        const YELLOW: [&str; 10] = digits!("life_as_yellow_");
        let red = life.low();
        let has_red = skin.is_some_and(|sk| sk.role_or(RED[0], RED[0]).is_some());
        let (table, tint) = if red && has_red {
            (&RED, [1.0; 4])
        } else if red {
            (&YELLOW, [1.0, 0.24, 0.24, 1.0])
        } else {
            (&YELLOW, [1.0; 4])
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
            let glyph = skin.and_then(|sk| {
                sk.role_or(table[digit as usize], table[digit as usize])
                    .copied()
                    .map(|sprite| (sk, sprite, [sprite.w as f32, sprite.h as f32]))
            });
            let (sk, sprite, size) = match glyph {
                Some(found) => found,
                None => {
                    let Some((sk, sprite)) = skin.and_then(|sk| {
                        Some((
                            sk,
                            sk.role("hud_digits")?.cell(sheet_row * 10 + digit, 10, 4)?,
                        ))
                    }) else {
                        return;
                    };
                    (sk, sprite, [width, 92.0])
                }
            };
            push_sprite(
                out, x, y, size[0], size[1], &sprite, sk.atlas_w, sk.atlas_h, tint, srgb,
            );
            x -= width;
            value /= 10;
            if value == 0 {
                break;
            }
        }
    }

    /// Combo digits and label, white when the player has no miss yet, else yellow
    /// (0x101529c0). The digits hide at combo 0; the label stays.
    #[allow(clippy::too_many_arguments)]
    fn combo_row(
        self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        value: u32,
        center_x: f32,
        digits_y: f32,
        label_y: f32,
        unbroken: bool,
        srgb: bool,
    ) {
        const WHITE: [&str; 10] = digits!("combo_small_as_white_");
        const YELLOW: [&str; 10] = digits!("combo_small_as_yellow_");
        let table = if unbroken { &YELLOW } else { &WHITE };
        let label = if unbroken {
            "combo_small_yellow"
        } else {
            "combo_small_white"
        };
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
                let Some((sk, sprite)) = skin.and_then(|sk| {
                    Some((
                        sk,
                        sk.role_or(table[rest as usize % 10], table[rest as usize % 10])?,
                    ))
                }) else {
                    break;
                };
                push_sprite(
                    out,
                    x,
                    digits_y,
                    sprite.w as f32,
                    sprite.h as f32,
                    sprite,
                    sk.atlas_w,
                    sk.atlas_h,
                    [1.0; 4],
                    srgb,
                );
                x -= width;
                rest /= 10;
            }
        }
        if let Some((sk, sprite)) = skin.and_then(|sk| Some((sk, sk.role_or(label, label)?))) {
            push_sprite(
                out,
                center_x,
                label_y,
                sprite.w as f32,
                sprite.h as f32,
                sprite,
                sk.atlas_w,
                sk.atlas_h,
                [1.0; 4],
                srgb,
            );
        }
    }

    /// Failed-play shutter (`gmparts/shutter`, 120 frames). The authored movie slides the
    /// two `failed_base_*` wooden panels over the field; a skin without it closes two plain
    /// panels over the first 60 frames.
    pub fn failed_shutter(self, out: &mut Vec<Instance>, tick: i32, srgb: bool) {
        // The authored 120-frame movie ends closed; its FrameTrack loops, which would
        // reopen the field. Hold the last authored pose like the arcade does.
        let tick = tick.clamp(0, 118);
        if self.sprite(
            out,
            Role::FailedShutter,
            (384.0, 680.0),
            tick,
            1.0,
            0.0,
            1.0,
        ) {
            return;
        }
        let closed = (tick as f32 / 60.0).clamp(0.0, 1.0);
        let width = 384.0 * closed;
        if width <= 0.0 {
            return;
        }
        push_rect(
            out,
            width * 0.5,
            680.0,
            width,
            1360.0,
            0.0,
            [0.16, 0.10, 0.05, 1.0],
            srgb,
        );
        push_rect(
            out,
            768.0 - width * 0.5,
            680.0,
            width,
            1360.0,
            0.0,
            [0.16, 0.10, 0.05, 1.0],
            srgb,
        );
    }

    /// Builtin `danger_eff` stand-in: a red wash and the two band highlights. Used only
    /// when the skin has no `danger_eff` movie; the authored layer provides its own pulse.
    pub fn danger_wash(self, out: &mut Vec<Instance>, alpha: f32, srgb: bool) {
        if alpha <= 0.0 {
            return;
        }
        push_rect(
            out,
            384.0,
            680.0,
            768.0,
            1360.0,
            0.0,
            [0.55, 0.06, 0.04, 0.05 * alpha],
            srgb,
        );
        for band in [126.0, 1176.0] {
            push_rect(
                out,
                384.0,
                band,
                768.0,
                64.0,
                0.0,
                [0.9, 0.1, 0.06, 0.18 * alpha],
                srgb,
            );
        }
    }

    /// Builtin DANGER bands, used when the skin has no `gmparts/danger` movie.
    ///
    /// The authored scene scrolls one 304x52 `danger_font` cutout from x=780 to
    /// x=471.2 over 60 frames (5.234 px per step) on the two bands at y=126/1176.
    pub fn danger_bands(
        self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        tick: i32,
        alpha: f32,
        srgb: bool,
    ) {
        let Some((sk, sprite)) =
            skin.and_then(|sk| Some((sk, sk.role_or("danger_font", "danger_font")?)))
        else {
            return;
        };
        let x0 = 780.0 - 5.2343 * tick.max(0) as f32;
        for band in [126.0, 1176.0] {
            let mut x = x0 - 304.0 * 3.0;
            while x < 768.0 + 152.0 {
                push_sprite(
                    out,
                    x,
                    band,
                    sprite.w as f32,
                    sprite.h as f32,
                    sprite,
                    sk.atlas_w,
                    sk.atlas_h,
                    [1.0, 1.0, 1.0, alpha],
                    srgb,
                );
                x += 304.0;
            }
        }
    }

    /// Normal-mode bar on the cl_gauge anchor of cl_gauge_you (K111).
    /// Normal-mode bar on the cl_gauge anchor of cl_gauge_you (K111).
    fn clear_gauge(self, out: &mut Vec<Instance>, skin: Option<&Skin>, center_x: f32, value: i32) {
        let fraction = value as f32 / 1000.0;
        if let Some(layer) = self.layer(Role::ClearGauge) {
            let tick = (f64::from(fraction) * (layer.duration() - 1) as f64) as i32;
            self.sprite(
                out,
                Role::ClearGauge,
                (center_x, 973.0),
                tick,
                1.0,
                0.0,
                0.75,
            );
        } else {
            // The 502px canvas has a 420px moving mask. Authored placements
            // are quantized to twentieths of a pixel on these seven frames.
            let tick = (f64::from(fraction) * 420.0) as i32;
            let offset = match tick {
                241 | 243 | 245 | 248 | 250 | 252 | 254 => -0.05,
                _ => 0.0,
            };
            let width = tick as f32
                + if matches!(tick, 241 | 243 | 245) {
                    0.05
                } else {
                    0.0
                };
            draw_fill(
                out,
                skin,
                &CLEAR_FILL,
                center_x - 250.0 + offset,
                973.0,
                width,
            );
            CLEAR_OUTLINE.draw(out, skin, [center_x, 973.0], [1.0; 2], 191, false, true);
        }
    }

    /// K111: five independently frame-selected segments, each with a 100-point target.
    #[allow(clippy::too_many_arguments)]
    fn jr_gauge(
        self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        charge: i32,
        center_x: f32,
        y: f32,
        red: bool,
        srgb: bool,
    ) {
        let role = if red { Role::GaugeRed } else { Role::GaugeBlue };
        for i in 0..5 {
            let x = center_x - 200.0 + 100.0 * i as f32;
            let value = (charge - 100 * i).clamp(0, 100);
            push_rect(out, x, y, 98.0, 16.0, 0.0, [0.12, 0.10, 0.15, 0.62], srgb);
            // 0x10073e30 selects trunc(106 * ratio) in the authored clip.
            let tick = ((value as f32 / 100.0) as f64 * 106.0) as i32;
            if let Some(layer) = self.layer(role) {
                let tick = tick.min(layer.duration() as i32 - 1);
                self.sprite(out, role, (x, y), tick, 1.0, 0.0, 0.75);
            } else {
                let tick = tick.min(97);
                let offset = match tick {
                    48 => 0.05,
                    62 | 63 => -0.05,
                    _ => 0.0,
                };
                let art = if red { &JR_RED } else { &JR_BLUE };
                draw_fill(out, skin, art, x - 49.0 + offset, y, tick as f32);
            }
        }
    }
}

/// Built-in versus-bar frame: used when the skin carries no `reflesia_life_gauge_line`.
fn builtin_life_bar(out: &mut Vec<Instance>, center_x: f32, srgb: bool) {
    use super::primitives::push_rotated_rect;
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
    rival: bool,
    srgb: bool,
) {
    let width = (life.fraction() * 240.0).round().max(0.0);
    if width <= 0.0 {
        return;
    }
    // `center_x` is the centre of the half bar: the inner end sits 120 px towards the emblem.
    let (center, color) = if rival {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::Sprite;

    #[test]
    fn clear_mask_clips_the_texture_and_keeps_the_outline_fixed() {
        let mut skin = Skin::builtin();
        skin.sprites.insert(
            "cl_gauge".into(),
            Sprite {
                x: 25,
                y: 30,
                w: 840,
                h: 40,
            },
        );
        for (value, width) in [(0, 0.0), (500, 210.0), (1000, 420.0), (500, 210.0)] {
            let mut out = vec![];
            NoteClips(None).clear_gauge(&mut out, Some(&skin), 384., value);
            let outline = out.pop().unwrap();
            assert_eq!(outline.center, [384., 973.]);
            assert_eq!(outline.half, [251., 10.]);
            assert_ne!(outline.flags & 512, 0);
            if width == 0. {
                assert!(out.is_empty());
                continue;
            }
            let fill = out[0];
            assert_eq!(fill.center, [134. + width / 2., 973.]);
            assert_eq!(fill.half, [width / 2., 10.]);
            assert_eq!(fill.flags & 512, 0);
            assert_eq!(fill.uv_max[0], (25. + width * 2.) / skin.atlas_w as f32);
        }
    }

    #[test]
    fn jr_segments_reveal_in_order_for_both_colors() {
        for red in [false, true] {
            let mut out = vec![];
            NoteClips(None).jr_gauge(&mut out, None, 150, 384., 947., red, false);
            let fills: Vec<_> = out.iter().filter(|part| part.flags & 1 != 0).collect();
            assert_eq!(fills.len(), 2);
            assert_eq!(fills[0].center, [135. + 48.5, 947.]);
            assert_eq!(fills[0].half, [48.5, 8.]);
            assert_eq!(fills[1].center, [235. + 26.5, 947.]);
            assert_eq!(fills[1].half, [26.5, 8.]);
            let x = if red { 1. } else { 102. };
            assert_eq!(fills[1].uv_min[0], x / 1024.);
            assert_eq!(fills[1].uv_max[0], (x + 53.) / 1024.);
        }
    }

    #[test]
    fn hud_swing_translates_the_complete_local_gauge() {
        let mut skin = Skin::builtin();
        skin.sprites.insert(
            "cl_gauge".into(),
            Sprite {
                x: 25,
                y: 30,
                w: 840,
                h: 40,
            },
        );
        let mut out = vec![];
        NoteClips(None).clear_gauge(&mut out, Some(&skin), 381.55, 500);
        assert_eq!(out[0].center, [381.55 - 250. + 105., 973.]);
        assert_eq!(out[1].center, [381.55, 973.]);

        out.clear();
        NoteClips(None).jr_gauge(&mut out, None, 150, 381.55, 947., false, false);
        assert!((out[1].center[0] - 181.05).abs() < 1e-4);
        assert!((out[3].center[0] - 259.05).abs() < 1e-4);
    }

    /// HARD HUD scene: the synthetic chart drives a real stage clock; the life values and
    /// the readouts are then pinned to the values the arcade HUD shows.
    fn hard_scene() -> Scene {
        use rbviewer_core::scene::{GaugeMode, ScoreReadout};
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let options = rbviewer_core::Options {
            gauge_mode: GaugeMode::Hard,
            ..rbviewer_core::Options::default()
        };
        let mut play = rbviewer_core::Playback::from_json(chart, options).unwrap();
        play.advance_to(play.first_time());
        let mut scene = play.scene();
        scene.gauge_mode = GaugeMode::Hard;
        scene.life = [
            Life {
                current: 150,
                max: 1000,
            },
            Life {
                current: 1000,
                max: 1000,
            },
        ];
        scene.display_gauges = Some([0, 0]);
        scene.score_readouts = [
            Some(ScoreReadout {
                score: 0,
                combo: 0,
                unbroken: false,
            }),
            Some(ScoreReadout {
                score: 0,
                combo: 10,
                unbroken: false,
            }),
        ];
        scene
    }

    fn hard_skin() -> Skin {
        let mut skin = Skin::builtin();
        for (name, w, h) in [
            ("reflesia_life_gauge_line", 532, 54),
            ("reflesia_life_gauge_you", 240, 18),
            ("reflesia_life_gauge_rival", 240, 18),
            ("reflesia_gauge_base_you", 514, 64),
            ("cl_gauge_base_rival", 514, 36),
            ("life_you_blue", 100, 14),
            ("life_rival_red", 100, 14),
            ("combo_small_white", 70, 14),
        ] {
            skin.sprites
                .insert(name.into(), Sprite { x: 0, y: 0, w, h });
        }
        for name in digits!("combo_small_as_white_") {
            skin.sprites.insert(
                name.into(),
                Sprite {
                    x: 0,
                    y: 0,
                    w: 28,
                    h: 36,
                },
            );
        }
        for name in digits!("life_as_red_")
            .into_iter()
            .chain(digits!("life_as_yellow_"))
        {
            skin.sprites.insert(
                name.into(),
                Sprite {
                    x: 0,
                    y: 0,
                    w: 74,
                    h: 92,
                },
            );
        }
        skin
    }

    #[test]
    fn hard_hud_places_the_versus_bar_life_digits_and_combo_rows() {
        let scene = hard_scene();
        let skin = hard_skin();
        let mut out = Vec::new();
        NoteClips(None).hard_hud(
            &mut out,
            &scene,
            Some(&skin),
            (true, false),
            true,
            384.0,
            384.0,
            false,
        );
        // 0: versus bar frame, 1: rival fill, 2: local fill.
        assert_eq!(out[0].center, [384.0, 615.0]);
        assert_eq!(out[0].half, [266.0, 27.0]);
        let rival = out[1];
        assert_eq!(rival.center, [524.0, 615.0]);
        assert_eq!(rival.half, [120.0, 9.0]);
        let local = out[2];
        // 15% of the 240 px strip, anchored on the centre end.
        assert_eq!(local.center, [346.0, 615.0]);
        assert_eq!(local.half, [18.0, 9.0]);
        assert!(
            local.uv_min[0] > local.uv_max[0] - 0.05,
            "the local fill shows the right end of the gradient"
        );
        assert_eq!(rival.uv_min[0], 0.0);
        // The two JR panels and the HP labels.
        let has = |center: [f32; 2], half: [f32; 2]| {
            out.iter()
                .any(|part| part.center == center && part.half == half)
        };
        assert!(has([384.0, 360.0], [257.0, 18.0]), "rival JR panel");
        assert!(has([384.0, 956.0], [257.0, 32.0]), "local JR panel");
        assert!(has([384.0, 651.0], [50.0, 7.0]), "YOUR HP label");
        assert!(has([384.0, 580.0], [50.0, 7.0]), "RIVAL HP label");
        // Digits: 15 at 74 px cells right of centre, 100 for the rival.
        let digits = |y: f32| {
            out.iter()
                .filter(|part| part.center[1] == y && part.half[0] == 37.0)
                .map(|part| part.center[0])
                .collect::<Vec<_>>()
        };
        assert_eq!(digits(711.0), [421.0, 347.0]);
        assert_eq!(digits(518.0), [458.0, 384.0, 310.0]);
        // Rival combo 10 at (398, 370); the local combo has no digits at 0.
        assert!(has([398.0, 300.0], [14.0, 18.0]));
        assert!(has([370.0, 300.0], [14.0, 18.0]));
        assert!(!out
            .iter()
            .any(|part| part.center[1] == 783.0 && part.half[0] == 14.0));
        // Combo labels stay visible even at combo 0.
        assert!(has([384.0, 815.0], [35.0, 7.0]));
        assert!(has([384.0, 269.0], [35.0, 7.0]));
    }

    #[test]
    fn hard_hud_draws_the_builtin_bar_digits_and_labels_without_arcade_art() {
        let scene = hard_scene();
        let skin = Skin::builtin();
        assert!(skin
            .role_or("reflesia_life_gauge_line", "reflesia_life_gauge_line")
            .is_none());
        let mut out = Vec::new();
        NoteClips(None).hard_hud(
            &mut out,
            &scene,
            Some(&skin),
            (true, false),
            true,
            384.0,
            384.0,
            false,
        );
        // Frame trough, then the clipped local fill (15% of 240 px at the centre end).
        assert!(out
            .iter()
            .any(|part| part.center == [384.0, 615.0] && part.half == [266.0, 10.0]));
        assert!(out
            .iter()
            .any(|part| { part.center == [346.0, 615.0] && (part.half[0] - 18.0).abs() < 1e-4 }));
        // The shared digit sheet provides 74x92 HP cells and 100x14 labels.
        assert!(out
            .iter()
            .any(|part| part.center == [421.0, 711.0] && part.half == [37.0, 46.0]));
        assert!(out
            .iter()
            .any(|part| part.center == [384.0, 580.0] && part.half == [50.0, 7.0]));
        assert!(out
            .iter()
            .any(|part| part.center == [384.0, 651.0] && part.half == [50.0, 7.0]));
    }

    #[test]
    fn the_builtin_danger_effect_washes_the_field_and_both_bands() {
        let mut out = Vec::new();
        NoteClips(None).danger_wash(&mut out, 1.0, false);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].center, [384.0, 680.0]);
        assert_eq!(out[0].half, [384.0, 680.0]);
        assert!((out[0].color[3] - 0.05).abs() < 1e-6);
        for (band, part) in [126.0, 1176.0].into_iter().zip(&out[1..]) {
            assert_eq!(part.center, [384.0, band]);
            assert_eq!(part.half, [384.0, 32.0]);
            assert!((part.color[3] - 0.18).abs() < 1e-6);
        }
        out.clear();
        NoteClips(None).danger_wash(&mut out, 0.0, false);
        assert!(out.is_empty(), "no wash while the layer is hidden");
    }

    #[test]
    fn the_failed_shutter_holds_its_closed_pose() {
        let mut out = Vec::new();
        NoteClips(None).failed_shutter(&mut out, 200, false);
        assert_eq!(out.len(), 2, "two builtin panels cover the field");
        assert_eq!(out[0].center, [192.0, 680.0]);
        assert_eq!(out[1].center, [576.0, 680.0]);
        for panel in &out {
            assert_eq!(panel.half, [192.0, 680.0], "each panel covers one half");
        }
    }

    #[test]
    fn hard_hud_tints_yellow_digits_when_the_red_family_is_missing() {
        let scene = hard_scene();
        let mut skin = hard_skin();
        for name in digits!("life_as_red_") {
            skin.sprites.remove(name);
        }
        let mut out = Vec::new();
        NoteClips(None).hard_hud(
            &mut out,
            &scene,
            Some(&skin),
            (true, false),
            false,
            384.0,
            384.0,
            false,
        );
        let low_digit = out
            .iter()
            .find(|part| part.center == [421.0, 711.0])
            .expect("low life digit");
        assert!(low_digit.color[1] < 0.5, "the fallback tints yellow red");
        // The rival stays yellow without a tint.
        let rival_digit = out
            .iter()
            .find(|part| part.center == [458.0, 518.0])
            .expect("rival digit");
        assert_eq!(rival_digit.color, [1.0, 1.0, 1.0, 1.0]);
    }
}
