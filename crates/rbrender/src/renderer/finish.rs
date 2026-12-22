//! Ordinary no-miss backdrop and final-slot beams (/,,
//! ). Each imported clip overrides its own fallback.
use super::primitives::{push_bound_sprite_rotated, push_rect, push_rotated_rect};
use super::skin::HotRole;
use super::{ColorSpace, Instance, Skin};
use crate::animation::Role;
use rbviewer_core::layout::{PLAY_H, PLAY_W};

pub(super) fn backdrop_age(ages: [Option<i32>; 2], duration: usize) -> Option<i32> {
    let age = match ages {
        [Some(a), Some(b)] if a.abs_diff(b) < duration as u32 => a.max(b),
        [Some(a), Some(b)] => a.min(b),
        [a, b] => a.or(b)?,
    };
    (age >= 0 && (age as usize) < duration).then_some(age)
}

pub(super) fn backdrop(out: &mut Vec<Instance>, age: i32) {
    let byte = match age {
        1..=9 => age * 128 / 10,
        10..=120 => 128,
        121..=178 => (179 - age) * 128 / 59,
        _ => return,
    };
    // The movie clips its oversize black quad to its 768x1360 viewport.
    push_rect(
        out,
        PLAY_W / 2.0,
        PLAY_H / 2.0,
        PLAY_W,
        PLAY_H,
        0.0,
        [0.0, 0.0, 0.0, byte as f32 / 255.0],
        ColorSpace::Linear,
    );
    if let Some(instance) = out.last_mut() {
        instance.flags = 64;
    }
}

pub(super) struct Beam {
    pub role: Role,
    hot: HotRole,
    rgb: [u8; 3],
}

pub(super) const BEAMS: [Beam; 5] = [
    Beam {
        role: Role::FinishBeamRed,
        hot: HotRole::FinishBeamRed,
        rgb: [255, 0, 172],
    },
    Beam {
        role: Role::FinishBeamBlue,
        hot: HotRole::FinishBeamBlue,
        rgb: [0, 194, 255],
    },
    Beam {
        role: Role::FinishBeamYellow,
        hot: HotRole::FinishBeamYellow,
        rgb: [255, 239, 0],
    },
    Beam {
        role: Role::FinishBeamGreen,
        hot: HotRole::FinishBeamGreen,
        rgb: [27, 194, 25],
    },
    Beam {
        role: Role::FinishBeamPurple,
        hot: HotRole::FinishBeamPurple,
        rgb: [162, 0, 255],
    },
];

impl Beam {
    pub(super) fn draw(
        &self,
        out: &mut Vec<Instance>,
        (x, y): (i32, i32),
        age: i32,
        half: super::Half,
        skin: Option<&Skin>,
        srgb: super::ColorSpace,
    ) {
        // AFP stores scale in units of 1/1024. Step 10 holds the ninth pose.
        let (sx, sy) = match age {
            1..=10 => (1024, 1024 * age.min(9) / 10),
            11..=59 => (1024 * (60 - age) / 50, 1024 + 1024 * (age - 10) / 500),
            _ => return,
        };
        let w = 72.0 * sx as f32 / 1024.0;
        let h = 720.0 * sy as f32 / 1024.0;
        let cy = y as f32 + if half.is_upper() { h / 2.0 } else { -h / 2.0 };
        let rotation = if half.is_upper() {
            std::f32::consts::PI
        } else {
            0.0
        };
        if let Some(bound) = skin.and_then(|sk| sk.hot_bound(self.hot)) {
            push_bound_sprite_rotated(
                out, x as f32, cy, w, h, bound, [1.0; 4], srgb, rotation, true,
            );
        } else {
            let [r, g, b] = self.rgb.map(|n| f32::from(n) / 255.0);
            push_rotated_rect(out, x as f32, cy, w, h, 0.0, [r, g, b, 1.0], srgb, rotation);
            if let Some(instance) = out.last_mut() {
                instance.flags = 256 | 8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{ColorSpace, Half};

    #[test]
    fn second_finish_restarts_the_scrim_only_after_it_ends() {
        assert_eq!(backdrop_age([Some(179), Some(0)], 180), Some(179));
        assert_eq!(backdrop_age([Some(180), Some(0)], 180), Some(0));
        assert_eq!(backdrop_age([Some(100), Some(5)], 7), Some(5));
        assert_eq!(backdrop_age([None, Some(180)], 180), None);
    }

    #[test]
    fn finish_beam_grows_from_either_judgement_position_then_collapses() {
        for upper in [false, true] {
            for (age, sx, sy) in [
                (1, 1024, 102),
                (9, 1024, 921),
                (10, 1024, 921),
                (11, 1003, 1026),
                (59, 20, 1124),
            ] {
                let mut out = Vec::new();
                BEAMS[1].draw(
                    &mut out,
                    (380, 600),
                    age,
                    if upper { Half::Upper } else { Half::Lower },
                    None,
                    ColorSpace::Linear,
                );
                let beam = &out[0];
                assert_eq!(
                    beam.half,
                    [36.0 * sx as f32 / 1024.0, 360.0 * sy as f32 / 1024.0]
                );
                assert_eq!(
                    beam.center[1] + if upper { -beam.half[1] } else { beam.half[1] },
                    600.0
                );
            }
        }
        let mut out = Vec::new();
        for age in [0, 60, 119, 120] {
            BEAMS[3].draw(
                &mut out,
                (20, 30),
                age,
                Half::Lower,
                None,
                ColorSpace::Linear,
            );
        }
        assert!(out.is_empty());
    }
}
