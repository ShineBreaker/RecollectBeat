//! Just Reflec flight and particle art (/,,,
//! ). The original ordinary and TOP movies use different palettes.
use super::primitives::{push_bound_sprite_rotated, push_rotated_rect};
use super::skin::resolve_role_or_bound;
use super::{BoundSprite, Instance, Skin};
use rbviewer_core::scene::{ReflecFlight, ReflecParticle};
use rustc_hash::FxHashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

macro_rules! tail_names {
    ($($frame:literal),+) => {
        [[$(concat!("ef_jr_a_", $frame)),+], [$(concat!("ef_jr_b_", $frame)),+]]
    };
}

const TAILS: [[&str; 31]; 2] = tail_names!(
    "00", "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12", "13", "14", "15",
    "16", "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30"
);
const ORBITS: [&str; 2] = ["eff_loop_31", "eff_loop_32"];
const CRESTS: [&str; 2] = ["eff_just_head_red", "eff_just_head_blue"];
const PARTICLES: [[&str; 3]; 2] = [
    ["eff_just_red_00", "eff_just_red_01", "eff_just_red_02"],
    ["eff_just_blue_00", "eff_just_blue_01", "eff_just_blue_02"],
];

pub(super) struct HotReflec {
    pub(super) tails: [[Option<BoundSprite>; 31]; 2],
    pub(super) orbits: [Option<BoundSprite>; 2],
    pub(super) crests: [Option<BoundSprite>; 2],
    pub(super) particles: [[Option<BoundSprite>; 3]; 2],
}

pub(super) fn build_hot(
    roles: &FxHashMap<String, super::Sprite>,
    sprites: &FxHashMap<String, super::Sprite>,
    atlas_w: u32,
    atlas_h: u32,
    fallback: Option<&Skin>,
) -> HotReflec {
    let get = |name| resolve_role_or_bound(roles, sprites, atlas_w, atlas_h, fallback, name);
    let tails = std::array::from_fn(|top| std::array::from_fn(|pose| get(TAILS[top][pose])));
    let orbits = std::array::from_fn(|top| get(ORBITS[top]));
    let crests = std::array::from_fn(|top| get(CRESTS[top]));
    let particles =
        std::array::from_fn(|side| std::array::from_fn(|variant| get(PARTICLES[side][variant])));
    HotReflec {
        tails,
        orbits,
        crests,
        particles,
    }
}

#[derive(Clone, Copy)]
enum Part {
    Tail,
    Orbit,
    Crest,
    Spark,
}

struct Painting<'a> {
    out: &'a mut Vec<Instance>,
    srgb: super::ColorSpace,
}

impl Painting<'_> {
    #[allow(
        clippy::too_many_arguments,
        reason = "Reflec painting retains independent transform and sprite inputs."
    )]
    fn layer(
        &mut self,
        part: Part,
        sprite: Option<&BoundSprite>,
        [x, y]: [f32; 2],
        [w, h]: [f32; 2],
        rotation: f32,
        phase: f32,
        tint: [f32; 4],
    ) {
        if let Some(bound) = sprite {
            let (w, h) = if matches!(part, Part::Spark) {
                (bound.sprite.w as f32, bound.sprite.h as f32)
            } else {
                (w, h)
            };
            push_bound_sprite_rotated(
                self.out,
                x,
                y,
                w,
                h,
                bound,
                [1.0, 1.0, 1.0, tint[3]],
                self.srgb,
                rotation,
                true,
            );
            if matches!(part, Part::Tail) {
                let Some(quad) = self.out.last_mut() else {
                    return;
                };
                std::mem::swap(&mut quad.uv_min[1], &mut quad.uv_max[1]);
            }
        } else {
            push_rotated_rect(self.out, x, y, w, h, 0.0, tint, self.srgb, rotation);
            let Some(quad) = self.out.last_mut() else {
                return;
            };
            quad.flags = 1024 | 8;
            // Procedural parts use these constant coordinates as material inputs.
            quad.uv_min = [part as usize as f32, phase];
            quad.uv_max = quad.uv_min;
        }
    }
}

pub(super) fn flight(
    out: &mut Vec<Instance>,
    flight: &ReflecFlight,
    skin: Option<&Skin>,
    srgb: super::ColorSpace,
) {
    let hot = skin.map(Skin::reflec);
    let mut paint = Painting { out, srgb };
    let center = [flight.x as f32, flight.y as f32];
    let (sin, cos) = flight.angle.sin_cos();
    let offset = |dy| [center[0] + dy * sin, center[1] + dy * cos];
    let frame = flight.age.rem_euclid(124);
    let pose = frame as usize / 4;
    let top = flight.top;
    let tail = hot.and_then(|hot| hot.tails[usize::from(top)][pose].as_ref());
    paint.layer(
        Part::Tail,
        tail,
        offset(87.0),
        [207.0, 414.0],
        flight.angle,
        pose as f32 * TAU / 31.0,
        if top {
            [0.59, 1.0, 0.35, 1.0]
        } else {
            [0.71, 0.79, 1.0, 1.0]
        },
    );

    let orbit = hot.and_then(|hot| hot.orbits[usize::from(top)].as_ref());
    let orbit_tint = if top {
        [0.66, 1.0, 0.35, 1.0]
    } else {
        [1.0, 0.80, 0.36, 1.0]
    };
    let step = frame.min(119);
    let first_angle = step.min(118) as f32 * TAU / 119.0;
    let second_angle = step as f32 * TAU / 119.0 + FRAC_PI_2;
    let pulse = if step <= 60 {
        (60 - step) as f32 / 60.0
    } else {
        (step - 60) as f32 / 59.0
    };
    for (angle, scale) in [
        (first_angle, 0.55222),
        (second_angle, 0.55222 + pulse * 0.05999),
    ] {
        paint.layer(
            Part::Orbit,
            orbit,
            center,
            [180.0 * scale; 2],
            flight.angle - angle,
            0.0,
            orbit_tint,
        );
    }
    let crest = hot.and_then(|hot| hot.crests[usize::from(top)].as_ref());
    let crest_tint = if top {
        [0.68, 1.0, 0.32, 1.0]
    } else {
        [1.0, 0.26, 0.65, 1.0]
    };
    let tick = frame.min(120) % 30;
    for offset_steps in [0, 15] {
        let t = (tick + offset_steps) % 30;
        let width = if t == 0 && (frame != 0 || offset_steps != 0) {
            1010
        } else {
            1024 - (t.min(30 - t) * 205 + 14) / 15
        };
        paint.layer(
            Part::Crest,
            crest,
            offset(-1.0),
            [156.0 * width as f32 / 1024.0, 132.0],
            flight.angle,
            0.0,
            crest_tint,
        );
    }
}

pub(super) fn particles(
    out: &mut Vec<Instance>,
    particles: &[ReflecParticle],
    frame: i32,
    skin: Option<&Skin>,
    srgb: super::ColorSpace,
) {
    let hot = skin.map(Skin::reflec);
    let mut paint = Painting { out, srgb };
    for p in particles {
        let alpha = (80 - 3 * (frame - p.start)) as f32 / 100.0;
        let tint = if p.red {
            [1.0, 0.18, 0.59, alpha]
        } else {
            [0.16, 0.69, 1.0, alpha]
        };
        let sprite = hot.and_then(|hot| hot.particles[usize::from(!p.red)][p.variant].as_ref());
        paint.layer(
            Part::Spark,
            sprite,
            [p.x as f32, p.y as f32],
            [40.0; 2],
            0.0,
            p.variant as f32,
            tint,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::ColorSpace;
    use crate::renderer::Sprite;

    #[test]
    fn each_missing_flight_layer_uses_its_own_fallback() {
        let mut skin = Skin::builtin();
        skin.sprites.insert(
            "ef_jr_b_01".into(),
            Sprite {
                x: 35,
                y: 21,
                w: 138,
                h: 138,
            },
        );
        let mut flight = ReflecFlight {
            x: 360,
            y: 260,
            angle: 0.0,
            age: 4,
            red: true,
            top: true,
        };
        let paint = |f: &ReflecFlight| {
            let mut out = vec![];
            super::flight(&mut out, f, Some(&skin), ColorSpace::Linear);
            out
        };
        let out = paint(&flight);
        assert_eq!(out.len(), 5);
        assert_eq!(out[0].flags, 1 | 8);
        assert_eq!(out[0].center, [360.0, 347.0]);
        assert!(out[0].uv_min[1] > out[0].uv_max[1]);
        assert!(out[1..].iter().all(|q| q.flags == 1024 | 8));
        flight.age = 7;
        assert_eq!(paint(&flight)[0].uv_min, out[0].uv_min);
        flight.age = 8;
        assert_eq!(paint(&flight)[0].flags, 1024 | 8);
        flight.age = 128;
        assert_eq!(paint(&flight)[0].uv_min, out[0].uv_min);
        flight.top = false;
        assert_eq!(paint(&flight)[0].flags, 1024 | 8);
    }

    #[test]
    fn four_side_and_top_combinations_use_the_exported_movie_palettes() {
        // The ordinary and TOP movies are fixed red/blue palettes. The chart side only
        // selects the particle set; it must not recolor the flight or its crest.
        let mut skin = Skin::builtin();
        skin.roles.clear();
        for (index, name) in [
            "ef_jr_a_00",
            "ef_jr_b_00",
            "eff_loop_31",
            "eff_loop_32",
            "eff_just_head_red",
            "eff_just_head_blue",
            "eff_just_red_00",
            "eff_just_red_01",
            "eff_just_red_02",
            "eff_just_blue_00",
            "eff_just_blue_01",
            "eff_just_blue_02",
        ]
        .into_iter()
        .enumerate()
        {
            skin.sprites.insert(
                name.into(),
                Sprite {
                    x: index as u32 * 8,
                    y: index as u32 * 4,
                    w: 64,
                    h: 64,
                },
            );
        }
        let uv = |name: &str| {
            let sprite = &skin.sprites[name];
            (
                [
                    sprite.x as f32 / skin.atlas_w as f32,
                    sprite.y as f32 / skin.atlas_h as f32,
                ],
                [
                    (sprite.x + sprite.w) as f32 / skin.atlas_w as f32,
                    (sprite.y + sprite.h) as f32 / skin.atlas_h as f32,
                ],
            )
        };
        let paint = |red, top| {
            let mut out = vec![];
            super::flight(
                &mut out,
                &ReflecFlight {
                    x: 360,
                    y: 260,
                    angle: 0.25,
                    age: 0,
                    red,
                    top,
                },
                Some(&skin),
                ColorSpace::Linear,
            );
            out
        };
        let ordinary_red = paint(true, false);
        let ordinary_blue = paint(false, false);
        let top_red = paint(true, true);
        let top_blue = paint(false, true);
        for out in [&ordinary_red, &ordinary_blue, &top_red, &top_blue] {
            assert_eq!(out.len(), 5, "tail + two orbits + two crest layers");
        }
        let same_art = |left: &[Instance], right: &[Instance]| {
            for (left, right) in left.iter().zip(right) {
                assert_eq!(left.center, right.center);
                assert_eq!(left.half, right.half);
                assert_eq!(left.color, right.color);
                assert_eq!(left.uv_min, right.uv_min);
                assert_eq!(left.uv_max, right.uv_max);
                assert_eq!(left.flags, right.flags);
            }
        };
        same_art(&ordinary_red, &ordinary_blue);
        same_art(&top_red, &top_blue);
        // The tail quad flips its V axis when it is placed behind the head.
        let tail_uv = |name: &str| {
            let (min, max) = uv(name);
            [min[0], max[1]]
        };
        assert_eq!(ordinary_red[0].uv_min, tail_uv("ef_jr_a_00"));
        assert_eq!(top_red[0].uv_min, tail_uv("ef_jr_b_00"));
        assert_eq!(ordinary_red[1].uv_min, uv("eff_loop_31").0);
        assert_eq!(top_red[1].uv_min, uv("eff_loop_32").0);
        assert_eq!(ordinary_red[3].uv_min, uv("eff_just_head_red").0);
        assert_eq!(ordinary_blue[3].uv_min, uv("eff_just_head_red").0);
        assert_eq!(top_red[3].uv_min, uv("eff_just_head_blue").0);
        assert_eq!(top_blue[3].uv_min, uv("eff_just_head_blue").0);
    }

    #[test]
    fn particles_follow_the_chart_side_not_the_flight_movie() {
        let mut skin = Skin::builtin();
        skin.roles.clear();
        for (index, name) in [
            "eff_just_red_00",
            "eff_just_red_01",
            "eff_just_red_02",
            "eff_just_blue_00",
            "eff_just_blue_01",
            "eff_just_blue_02",
        ]
        .into_iter()
        .enumerate()
        {
            skin.sprites.insert(
                name.into(),
                Sprite {
                    x: index as u32 * 6,
                    y: index as u32 * 3,
                    w: 40,
                    h: 40,
                },
            );
        }
        let mut out = vec![];
        super::particles(
            &mut out,
            &[
                ReflecParticle {
                    x: 100,
                    y: 200,
                    start: 10,
                    variant: 1,
                    red: true,
                },
                ReflecParticle {
                    x: 300,
                    y: 400,
                    start: 10,
                    variant: 2,
                    red: false,
                },
            ],
            12,
            Some(&skin),
            ColorSpace::Linear,
        );
        assert_eq!(out.len(), 2);
        let uv = |name: &str| {
            let sprite = &skin.sprites[name];
            [
                sprite.x as f32 / skin.atlas_w as f32,
                sprite.y as f32 / skin.atlas_h as f32,
            ]
        };
        assert_eq!(out[0].uv_min, uv("eff_just_red_01"));
        assert_eq!(out[1].uv_min, uv("eff_just_blue_02"));
        assert!((out[0].color[3] - 0.74).abs() < 1e-6);
        assert_eq!(out[0].color[3], out[1].color[3]);
    }
}
