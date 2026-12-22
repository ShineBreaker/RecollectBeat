//! Built-in art for the two slide hit pools (, / ).
use super::primitives::push_bound_sprite_rotated;
use super::skin::HotRole;
use super::{BoundSprite, Instance, Skin};
use rbviewer_core::scene::SceneImpact;

pub(super) fn draw(
    out: &mut Vec<Instance>,
    hit: &SceneImpact,
    sk: &Skin,
    style: crate::HitStyle,
    srgb: super::ColorSpace,
) -> bool {
    let alternate = style == crate::HitStyle::Alternate;
    let flash = sk.hot_bound(HotRole::SlideBurstFlash);
    let column = sk.hot_bound(HotRole::SlideBurstColumn);
    let orbit = sk.hot_bound(HotRole::SlideBurstOrbit);
    let streaks = sk.hot_bound(HotRole::SlideBurstStreaks);
    let embers = sk.hot_bound(HotRole::SlideBurstEmbers);
    if flash.is_none()
        && column.is_none()
        && orbit.is_none()
        && (alternate || (streaks.is_none() && embers.is_none()))
    {
        return false;
    }
    let age = hit.age;
    if !(0..59).contains(&age) {
        return true;
    }
    let t = age as f32;
    let rise = (t / 8.0).min(1.0);
    let fade = ((59.0 - t) / 51.0).min(1.0);
    let draw = |out: &mut Vec<Instance>, bound: &BoundSprite, x, y, w, h, opacity, angle: f32| {
        push_bound_sprite_rotated(
            out,
            hit.x as f32 + x,
            hit.y as f32 + y,
            w,
            h,
            bound,
            [1.0, 1.0, 1.0, opacity],
            srgb,
            -angle.to_radians(),
            true,
        );
    };

    // The amber pillars share fixed bottom anchors. They point up on both halves.
    if let Some(column) = column {
        const RISE: [f32; 9] = [
            0.0, 0.7324, 1.9756, 3.3262, 4.6572, 5.8828, 6.9277, 7.6875, 8.0,
        ];
        let height = 106.0
            * if age <= 8 {
                RISE[age as usize]
            } else {
                // The broad shaft eases back to half height as its light dies away.
                let u = 1.0 - fade;
                8.0 - 4.0 * u * u * (3.0 - 2.0 * u)
            };
        draw(
            out,
            column,
            5.0,
            39.0 - height * 0.5,
            320.0,
            height,
            fade,
            0.0,
        );
        let height = 106.0 * (1.4 * rise + 1.0 - fade);
        draw(
            out,
            column,
            5.0,
            36.0 - height * 0.5,
            51.2,
            height,
            0.298 * fade,
            0.0,
        );
    }

    if let Some(flash) = flash {
        let scale = t.min(10.0) * 0.2 + (t - 10.0).max(0.0) * (0.2 / 49.0);
        draw(
            out,
            flash,
            0.0,
            -1.0,
            320.0 * scale,
            240.0 * scale,
            ((59.0 - t) / 29.0).min(1.0),
            t * (19.9 / 59.0),
        );
    }

    if let Some(orbit) = orbit {
        // The second style keeps a single orbit at the point of contact.
        // The first style sends successive rings up in three different orientations.
        // Measured at the centre of each projected 280x280 particle plane.
        // xy and both axes are normalised by centre depth, in movie pixels.
        let rings = [
            (
                0,
                [-5.2982, -12.5326],
                15.6718,
                [193.2381, -60.9226],
                102.7122,
                [-0.050526, -0.256489],
            ),
            (
                5,
                [-5.3150, -15.7169],
                31.4429,
                [193.8504, 54.0586],
                132.5921,
                [0.065196, -0.227509],
            ),
            (
                8,
                [-25.0131, -17.0333],
                46.2674,
                [194.21, -45.4444],
                158.2751,
                [-0.077915, -0.191299],
            ),
        ];
        for &(delay, [x, y], speed, axis_x, height, depth) in
            &rings[..if alternate { 1 } else { 3 }]
        {
            let frame = age - delay;
            if (0..31).contains(&frame) {
                let pose = if frame < 22 {
                    frame / 2
                } else {
                    11 + (frame - 22) / 3
                };
                if let Some(cell) = orbit.cell(pose as u32, 7, 2) {
                    let travel = if alternate {
                        0.0
                    } else {
                        speed * frame.min(10) as f32
                    };
                    // The nested mask starts at (1,11) in the 280px square.
                    // Re-centre the surviving plane before perspective division.
                    let inset = [1. / 280., 11. / 280.];
                    let w = 1. + depth[0] * inset[0] + depth[1] * inset[1];
                    let sx = (1. - inset[0]) / w;
                    let sy = (1. - inset[1]) / w;
                    let x = (x + axis_x[0] * inset[0]) / w;
                    let y = (y - travel + axis_x[1] * inset[0] + height * inset[1]) / w;
                    draw(out, &cell, x, y, 1.0, 1.0, 1.0, 0.0);
                    let Some(quad) = out.last_mut() else {
                        continue;
                    };
                    quad.flags |= 128;
                    let depth = [depth[0] * sx, depth[1] * sy];
                    quad.perspective = depth;
                    quad.half = [axis_x[0] * sx - x * depth[0], axis_x[1] * sx - y * depth[0]];
                    quad.rotation_sin = -x * depth[1];
                    quad.rotation_cos = height * sy - y * depth[1];
                    for (axis, ratio) in inset.into_iter().enumerate() {
                        quad.uv_min[axis] += (quad.uv_max[axis] - quad.uv_min[axis]) * ratio;
                    }
                }
            }
        }
    }

    if !alternate {
        const EXTRA: [(f32, f32, f32, f32); 16] = [
            // Width and height of the twin pillars, then of the straight streaks.
            (1., 0., 1., 0.),
            (1.73, 1.33, 1., 0.18),
            (2.80, 3.30, 1., 0.45),
            (3.83, 5.18, 1., 0.71),
            (4.64, 6.67, 1., 0.91),
            (5., 7.34, 1., 0.91),
            (2.89, 15.33, 0.65, 2.41),
            (2.17, 18.06, 0.53, 2.89),
            (2., 18.72, 0.5, 3.),
            (1.86, 18.73, 0.47, 3.),
            (1.61, 18.75, 0.41, 3.),
            (1.32, 18.78, 0.33, 3.),
            (1.02, 18.80, 0.26, 3.),
            (0.72, 18.83, 0.18, 3.),
            (0.42, 18.85, 0.11, 3.),
            (0.16, 18.88, 0.04, 3.),
        ];
        if let Some(&(w, h, streak_w, streak_h)) = EXTRA.get(age as usize) {
            if let Some(column) = column {
                let h = 106.0 * h;
                for _ in 0..2 {
                    draw(out, column, -6.0, 44.0 - h * 0.5, 64.0 * w, h, 1.0, 0.0);
                }
            }
            if let Some(streaks) = streaks {
                let h = 450.0 * streak_h;
                draw(
                    out,
                    streaks,
                    0.0,
                    -2.0 - h * 0.5,
                    100.0 * streak_w,
                    h,
                    1.0,
                    0.0,
                );
            }
        }
        if let Some(embers) = embers {
            for (delay, x, y, mirror) in [
                (0, 0., -22., false),
                (2, 77., -32., false),
                (4, -74., -32., true),
            ] {
                let frame = age - delay;
                if (0..22).contains(&frame) {
                    let pose = frame as u32 / 2;
                    if let Some(cell) = embers.cell(pose, 6, 2) {
                        let h = if matches!(pose, 0 | 1 | 6 | 7) {
                            225.0
                        } else {
                            300.0
                        };
                        draw(out, &cell, x, y, 150.0, h, 1.0, 0.0);
                        if mirror {
                            let Some(quad) = out.last_mut() else {
                                continue;
                            };
                            std::mem::swap(&mut quad.uv_min[0], &mut quad.uv_max[0]);
                        }
                    }
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::ColorSpace;
    use crate::HitStyle;
    use rbviewer_core::scene::ImpactKind;

    fn burst(age: i32, alternate: bool, skin: &Skin) -> Vec<Instance> {
        let hit = SceneImpact {
            kind: ImpactKind::Slide,
            age,
            upper: false,
            x: 0,
            y: 0,
        };
        let mut out = vec![];
        assert!(draw(
            &mut out,
            &hit,
            skin,
            if alternate {
                HitStyle::Alternate
            } else {
                HitStyle::Standard
            },
            ColorSpace::Linear
        ));
        out
    }

    #[test]
    fn slide_styles_dispatch_separate_ring_and_particle_tracks() {
        let skin = Skin::builtin();
        for (tick, count) in [(0, 1), (5, 2), (8, 3), (30, 3), (31, 2), (36, 1), (39, 0)] {
            let default = burst(tick, false, &skin);
            let alternate = burst(tick, true, &skin);
            let rings = |out: &[Instance]| out.iter().filter(|q| q.flags & 128 != 0).count();
            assert_eq!(rings(&default), count);
            assert_eq!(rings(&alternate), usize::from(tick < 31));
            if tick == 8 {
                assert!(default.iter().any(|q| q.uv_min[0] > q.uv_max[0]));
                assert!(!alternate.iter().any(|q| q.uv_min[0] > q.uv_max[0]));
            }
        }
        for alternate in [true, false] {
            assert!(!burst(58, alternate, &skin).is_empty());
            assert!(burst(59, alternate, &skin).is_empty());
        }
    }

    #[test]
    fn installed_slide_rings_match_the_four_projected_corners() {
        let Some(root) = std::env::var_os("RB_FULL_ANIM_DIR") else {
            return;
        };
        let skin = Skin::builtin();
        for (pack, alternate) in [("gmexp_00", false), ("gmexp_01", true)] {
            let path = std::path::Path::new(&root).join(format!("{pack}.anim.json"));
            let clip = crate::animation::Animation::from_json(
                &std::fs::read_to_string(path).unwrap(),
                "exp1_bigbang",
            )
            .unwrap();
            for age in [0, 5, 8, 15, 21, 30] {
                let quads = burst(age, alternate, &skin);
                let actual: Vec<_> = quads.iter().filter(|q| q.flags & 128 != 0).collect();
                let expected: Vec<_> = clip.draws[clip.frames.sample(age)]
                    .iter()
                    .filter(|draw| {
                        draw.texture
                            .is_some_and(|i| clip.textures[i].starts_with("ef_b_"))
                    })
                    .collect();
                assert_eq!(actual.len(), expected.len(), "{pack} step {age}");
                for (quad, ring) in actual.into_iter().zip(expected) {
                    let vertices =
                        &clip.vertices[ring.vertices.start as usize..ring.vertices.end as usize];
                    for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                        let w = 1. + quad.perspective[0] * x + quad.perspective[1] * y;
                        let px = quad.center[0] + (quad.half[0] * x + quad.rotation_sin * y) / w;
                        let py = quad.center[1] + (quad.half[1] * x + quad.rotation_cos * y) / w;
                        let error = vertices
                            .iter()
                            .map(|v| {
                                (v.position[0] * clip.size[0] * 0.5 - px)
                                    .hypot(v.position[1] * clip.size[1] * 0.5 - py)
                            })
                            .fold(f32::INFINITY, f32::min);
                        assert!(
                            error < 0.05,
                            "{pack} age {age} corner ({px},{py}) differs by {error}"
                        );
                    }
                }
            }
        }
    }
}
