//! Normal-mode HUD placements from gmbase_00 / cl_gauge_you (K111).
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

pub(super) fn has_counter_row(skin: &Skin) -> bool {
    COUNT_LABELS
        .iter()
        .chain(&COUNT_DIGITS)
        .all(|name| skin.role_or(name, name).is_some())
}

impl NoteClips<'_> {
    pub fn gauges(
        self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        skin: Option<&Skin>,
        colors: (bool, bool),
        show_rival: bool,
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
        draw(out, "cl_gauge_base_you", 384.0, 968.0, 1.0);
        self.jr_gauge(out, charge[0], 947.0, colors.1, srgb);
        self.clear_gauge(out, scene.clear_display, srgb);
        if show_rival {
            let y = scene.geo.line_opponent as f32 + 156.0;
            draw(out, "cl_gauge_base_rival", 384.0, y, 1.0);
            self.jr_gauge(out, charge[1], y - 6.0, colors.0, srgb);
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
                draw(out, label, (127 + x) as f32, (924 + y) as f32, alpha);
                for digit in 0..4 {
                    draw(
                        out,
                        COUNT_DIGITS[(value % 10) as usize],
                        (127 + right - 9 * digit) as f32,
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
                (127 + x) as f32,
                (924 + y) as f32,
                1.0,
            );
            rate /= 10;
        }
        draw(out, "cl_gauge_ar_per_white", 614.0, 975.0, 1.0);
    }
    /// Normal-mode bar on the cl_gauge anchor of cl_gauge_you (K111).
    fn clear_gauge(self, out: &mut Vec<Instance>, value: i32, srgb: bool) {
        let fraction = value as f32 / 1000.0;
        if let Some(layer) = self.layer(Role::ClearGauge) {
            let tick = (f64::from(fraction) * (layer.duration() - 1) as f64) as i32;
            self.sprite(out, Role::ClearGauge, (384.0, 973.0), tick, 1.0, 0.0, 0.75);
        } else {
            push_rect(
                out,
                384.0,
                973.0,
                498.0,
                12.0,
                0.0,
                [0.12, 0.10, 0.15, 0.62],
                srgb,
            );
            let width = 498.0 * fraction;
            if value > 0 {
                push_rect(
                    out,
                    135.0 + width * 0.5,
                    973.0,
                    width,
                    12.0,
                    0.0,
                    [0.65, 0.32, 0.88, 0.75],
                    srgb,
                );
            }
            push_rect(
                out,
                135.0 + 498.0 * 0.7,
                973.0,
                2.0,
                12.0,
                0.0,
                [0.9, 0.85, 0.7, 0.8],
                srgb,
            );
        }
    }

    /// K111: five independently frame-selected segments, each with a 100-point target.
    fn jr_gauge(self, out: &mut Vec<Instance>, charge: i32, y: f32, red: bool, srgb: bool) {
        let role = if red { Role::GaugeRed } else { Role::GaugeBlue };
        let color = if red {
            [1.0, 0.21, 0.48, 0.75]
        } else {
            [0.20, 0.62, 1.0, 0.75]
        };
        for i in 0..5 {
            let x = 184.0 + 100.0 * i as f32;
            let value = (charge - 100 * i).clamp(0, 100);
            push_rect(out, x, y, 98.0, 16.0, 0.0, [0.12, 0.10, 0.15, 0.62], srgb);
            // 0x10073e30 selects trunc(106 * ratio) in the authored clip.
            if let Some(layer) = self.layer(role) {
                let tick = ((value as f32 / 100.0) as f64 * 106.0) as i32;
                let tick = tick.min(layer.duration() as i32 - 1);
                self.sprite(out, role, (x, y), tick, 1.0, 0.0, 0.75);
            } else if value > 0 {
                let width = 98.0 * value as f32 / 100.0;
                push_rect(
                    out,
                    x - 49.0 + width * 0.5,
                    y,
                    width,
                    16.0,
                    0.0,
                    color,
                    srgb,
                );
            }
        }
    }
}
