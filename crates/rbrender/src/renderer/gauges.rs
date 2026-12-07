//! Normal-mode HUD placements from gmbase_00 / cl_gauge_you (K111).
use super::lettering::{glyph, Glyph};
use super::note_animation::NoteClips;
use super::primitives::{push_rect, push_sprite};
use super::{Instance, Skin};
use crate::animation::Role;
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
}
