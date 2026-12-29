//! Auxiliary judgement circles (, / ).
use super::note_animation::NoteClips;
use super::primitives::{push_bound_sprite_rotated, push_rect, push_rotated_rect};
use super::skin::HotRole;
use super::{BoundSprite, Instance, Skin};
use crate::animation::Role;

/// Clockwise rotation of the arcade's 60-frame `line_top_eff` movie.
///
/// The clip starts with the stage, not with the chart: at chart frame -150 the
/// original stage clock reads 205 (74 entry updates + 131 READY updates). The
/// five gameplay snapshots show the movie frame and its float clock advancing
/// together at 60 Hz (`+0x3c / 60 == +0x34`), so the absolute phase is simply
/// the stage age modulo 60. The atlas shader measures angles from +Y, hence the
/// minus sign for a clockwise turn.
pub(super) fn top_ring_angle(tick: i32) -> f32 {
    -(tick.rem_euclid(60) as f32) * std::f32::consts::TAU / 60.0
}

pub(super) struct RingRow {
    pub upper: bool,
    pub y: f32,
    pub red: bool,
    pub scale: f32,
    /// The ring and main line each run the same 0..100 ramp.
    pub entry_alpha: f32,
}

impl RingRow {
    #[allow(
        clippy::too_many_arguments,
        reason = "Ring rendering retains independent geometry and palette inputs."
    )]
    pub fn draw(
        &self,
        out: &mut Vec<Instance>,
        xs: &[f32],
        skin: Option<&Skin>,
        clips: NoteClips,
        tick: i32,
        pulse: f32,
        srgb: super::ColorSpace,
    ) {
        if self.scale <= 0.0 {
            return;
        }
        let mark = match (self.upper, self.red) {
            (false, true) => HotRole::LineTopRedMarkYou,
            (false, false) => HotRole::LineTopBlueMarkYou,
            (true, true) => HotRole::LineTopRedMarkRival,
            (true, false) => HotRole::LineTopBlueMarkRival,
        };
        let line = if self.red {
            HotRole::LineTopRed
        } else {
            HotRole::LineTopBlue
        };
        let part = |role| skin.and_then(|sk| sk.hot_bound(role));
        let outline = part(HotRole::LineTopParts);
        let direction = part(mark);
        let stripe = part(line);
        let highlight = part(HotRole::LineTopEff);
        let combined = skin.and_then(|sk| {
            let role = if self.upper {
                HotRole::SubRingUp
            } else {
                HotRole::SubRingDown
            };
            sk.hot_bound(role)
                .or_else(|| sk.hot_bound(HotRole::SubRing))
        });
        let inner_alpha = pulse * 0.5;
        let speed = super::style::number(
            &super::style::component(skin, "stage.top_rings")["params"]["ring_spin_speed"],
        )
        .unwrap_or(1.);
        let angle = if speed == 1. {
            top_ring_angle(tick)
        } else {
            -(tick as f32 * speed).rem_euclid(60.) * std::f32::consts::TAU / 60.
        };
        for &x in xs {
            let sprite =
                |out: &mut Vec<Instance>, image: &BoundSprite, alpha, rotation, additive| {
                    push_bound_sprite_rotated(
                        out,
                        x,
                        self.y,
                        image.logical_w * self.scale,
                        image.logical_h * self.scale,
                        image,
                        [1.0, 1.0, 1.0, alpha * self.entry_alpha],
                        srgb,
                        rotation,
                        additive,
                    );
                };
            let glow = |out: &mut Vec<Instance>| {
                if clips.sprite(
                    out,
                    Role::TopRingGlow,
                    (x, self.y),
                    tick,
                    self.scale,
                    0.0,
                    self.entry_alpha,
                ) {
                    return;
                }
                if let Some(image) = highlight {
                    sprite(out, image, 1.0, angle, true);
                }
            };
            if let Some(ring) =
                combined.filter(|_| outline.is_none() && direction.is_none() && stripe.is_none())
            {
                // Older skins supply one precomposited directional ring.
                sprite(out, ring, if self.upper { 0.75 } else { 0.9 }, 0.0, false);
                glow(out);
                continue;
            }

            // reverses the driver's priorities. libafp
            // draws ascending: stripe 30, mark 31, rotating glow 32, rim 33.
            if let Some(image) = stripe {
                sprite(out, image, inner_alpha, 0.0, false);
            } else {
                self.draw_stripe(out, x, inner_alpha * self.entry_alpha, srgb);
            }
            if let Some(image) = direction {
                sprite(out, image, inner_alpha, 0.0, true);
            } else {
                self.draw_mark(out, x, inner_alpha * self.entry_alpha, srgb);
            }
            glow(out);
            if let Some(image) = outline {
                sprite(out, image, 1.0, 0.0, true);
            } else {
                self.draw_outline(out, x, srgb);
            }
        }
    }

    fn draw_outline(&self, out: &mut Vec<Instance>, x: f32, surface_srgb: super::ColorSpace) {
        let y = self.y;
        let s = self.scale;
        // A hollow rim leaves the beat-driven layers beneath it visible.
        push_rect(
            out,
            x,
            y,
            74.0 * s,
            74.0 * s,
            37.0 * s,
            [0.88, 0.93, 0.90, self.entry_alpha],
            surface_srgb,
        );
        if let Some(instance) = out.last_mut() {
            instance.flags = 16 | 8;
        }
    }

    fn draw_mark(
        &self,
        out: &mut Vec<Instance>,
        x: f32,
        alpha: f32,
        surface_srgb: super::ColorSpace,
    ) {
        let y = self.y;
        let s = self.scale;
        // Inset triangle pointing at the judgement line: two sloped edges plus a base bar.
        let dir = if self.upper { -1.0 } else { 1.0 };
        let tip_y = y + dir * 17.0 * s;
        let base_y = y - dir * 9.0 * s;
        for sign in [-1.0f32, 1.0] {
            let x0 = x;
            let y0 = tip_y;
            let x1 = x + sign * 19.0 * s;
            let y1 = base_y;
            let cx = (x0 + x1) * 0.5;
            let cy = (y0 + y1) * 0.5;
            let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
            let rot = (x1 - x0).atan2(y1 - y0);
            push_rotated_rect(
                out,
                cx,
                cy,
                3.2 * s,
                len,
                1.6,
                [0.0, 0.05, 0.02, alpha],
                surface_srgb,
                rot,
            );
        }
        push_rect(
            out,
            x,
            base_y,
            38.0 * s,
            3.2 * s,
            1.6,
            [0.0, 0.05, 0.02, alpha],
            surface_srgb,
        );
    }

    fn draw_stripe(
        &self,
        out: &mut Vec<Instance>,
        x: f32,
        alpha: f32,
        surface_srgb: super::ColorSpace,
    ) {
        let y = self.y;
        let s = self.scale;
        let neon = if self.red {
            [1.0f32, 0.30, 0.55]
        } else {
            [0.35, 0.78, 1.0]
        };
        // Neon bar across the ring, bright core over a soft glow.
        push_rect(
            out,
            x,
            y,
            60.0 * s,
            9.0 * s,
            3.2,
            [neon[0], neon[1], neon[2], alpha * 0.6],
            surface_srgb,
        );
        push_rect(
            out,
            x,
            y,
            60.0 * s,
            3.4 * s,
            1.2,
            [
                neon[0].min(1.0) + 0.3,
                neon[1].min(1.0) + 0.2,
                neon[2].min(1.0) + 0.2,
                alpha,
            ],
            surface_srgb,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{ColorSpace, Sprite};

    #[test]
    fn top_ring_phase_is_the_absolute_stage_clock() {
        // : at chart frame -150 the original stage clock is 205. The
        // glow therefore starts a quarter turn past its first frame.
        let expected = -25.0_f32 * std::f32::consts::TAU / 60.0;
        assert!((top_ring_angle(205) - expected).abs() < 1e-6);
        assert!((top_ring_angle(205 + 60) - expected).abs() < 1e-6);
        assert!((top_ring_angle(0) - 0.0).abs() < 1e-6);
        assert!((top_ring_angle(-1) - (-59.0 * std::f32::consts::TAU / 60.0)).abs() < 1e-5);
    }

    #[test]
    fn pulse_changes_only_the_two_inner_sprites() {
        let names = [
            "line_top_parts",
            "line_top_red_mark_you",
            "line_top_red",
            "line_top_blue_mark_rival",
            "line_top_blue",
            "line_top_red_mark_rival",
            "line_top_blue_mark_you",
            "line_top_eff",
        ];
        let skin = Skin {
            style: Default::default(),
            atlas_w: 8,
            atlas_h: 1,
            roles: Default::default(),
            sprites: names
                .into_iter()
                .enumerate()
                .map(|(i, name)| {
                    (
                        name.into(),
                        Sprite {
                            x: i as u32,
                            y: 0,
                            w: 1,
                            h: 1,
                        },
                    )
                })
                .collect(),
            fallback: None,
            hot: Default::default(),
        };
        for (upper, red, mark, line) in [
            (false, true, 1, 2),
            (true, false, 3, 4),
            (true, true, 5, 2),
            (false, false, 6, 4),
        ] {
            let row = RingRow {
                upper,
                y: 400.0,
                red,
                scale: 1.0,
                entry_alpha: 0.5,
            };
            for pulse in [1.0, 0.125] {
                let mut out = Vec::new();
                row.draw(
                    &mut out,
                    &[128.0],
                    Some(&skin),
                    NoteClips(None),
                    0,
                    pulse,
                    ColorSpace::Linear,
                );
                let sprites: Vec<_> = out
                    .iter()
                    .map(|i| (i.uv_min[0] * 8.0, i.color[3], i.flags))
                    .collect();
                assert_eq!(
                    sprites,
                    [
                        (line as f32, pulse * 0.25, 1),
                        (mark as f32, pulse * 0.25, 9),
                        (7.0, 0.5, 9),
                        (0.0, 0.5, 9)
                    ]
                );
            }
        }
        let mut partial = skin;
        partial.sprites.retain(|name, _| name == "line_top_eff");
        partial.invalidate_hot();
        let row = RingRow {
            upper: false,
            red: true,
            y: 871.0,
            scale: 1.0,
            entry_alpha: 1.0,
        };
        for (tick, sin, cos) in [(0, 0., 1.), (15, -1., 0.), (30, 0., -1.), (60, 0., 1.)] {
            let mut out = Vec::new();
            row.draw(
                &mut out,
                &[128.],
                Some(&partial),
                NoteClips(None),
                tick,
                1.0,
                ColorSpace::Linear,
            );
            let glow = out.iter().find(|i| i.flags & 1 != 0).unwrap();
            assert!((glow.rotation_sin - sin).abs() < 1e-6);
            assert!((glow.rotation_cos - cos).abs() < 1e-6);
            assert_eq!(out.last().unwrap().flags, 16 | 8);
        }
    }

    #[test]
    fn ring_geometry_scales_with_the_object_size_factor() {
        let draw = |scale: f32| {
            let mut out = Vec::new();
            RingRow {
                upper: false,
                y: 871.0,
                red: true,
                scale,
                entry_alpha: 1.0,
            }
            .draw(
                &mut out,
                &[128.0, 384.0, 640.0],
                None,
                NoteClips(None),
                0,
                1.0,
                ColorSpace::Linear,
            );
            out
        };
        let base = draw(4.0_f32 / 3.0);
        let unit = draw(1.0);
        assert_eq!(base.len(), 3 * 6);
        let (base, _) = base.as_chunks::<6>();
        let (unit, _) = unit.as_chunks::<6>();
        for (base, unit) in base.iter().zip(unit.iter()) {
            let base_outline = base.last().unwrap();
            let unit_outline = unit.last().unwrap();
            assert_eq!(base_outline.flags, 16 | 8);
            assert!((base_outline.half[0] - unit_outline.half[0] * (4.0_f32 / 3.0)).abs() < 1e-4);
            assert!((base_outline.half[1] - unit_outline.half[1] * (4.0_f32 / 3.0)).abs() < 1e-4);
        }
    }
}
