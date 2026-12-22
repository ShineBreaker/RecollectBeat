//! Built-in border MISS, placed by and the hit pool (/).
use super::primitives::{push_bound_sprite_rotated, push_rotated_rect};
use super::skin::HotRole;
use super::{BoundSprite, Instance, Skin};
use rbviewer_core::scene::SceneImpact;

/// : binds the side's bitmap, restarts the
/// whole band on each miss. Both timelines hold the fourth scale during decay.
pub(super) fn stage_band(
    out: &mut Vec<Instance>,
    half: super::Half,
    palette: crate::Palette,
    age: i32,
    skin: Option<&Skin>,
    srgb: super::ColorSpace,
) {
    use rbviewer_core::layout::{BORDER_BOTTOM, BORDER_TOP, PLAY_W};
    const OPACITY: [u8; 30] = [
        0, 51, 102, 152, 203, 195, 188, 180, 172, 164, 156, 148, 140, 132, 126, 118, 110, 102, 94,
        86, 78, 70, 63, 55, 47, 39, 31, 23, 15, 7,
    ];
    let Some(&opacity) = OPACITY.get(age as usize).filter(|&&a| a > 0) else {
        return;
    };
    let upper = half.is_upper();
    let red = palette.is_red();
    let scales = if upper {
        [624, 980, 1336, 1692, 2048]
    } else {
        [624, 977, 1331, 1684, 2037]
    };
    let height = 140.0 * scales[age.min(4) as usize] as f32 / 1024.0;
    let x = PLAY_W / 2.0;
    let y = if upper {
        BORDER_TOP + height / 2.0
    } else {
        BORDER_BOTTOM - height / 2.0
    };
    let alpha = f32::from(opacity) / 255.0;
    let role = if red {
        HotRole::DamageEffRed
    } else {
        HotRole::DamageEffBlue
    };
    if let Some(bound) = skin.and_then(|sk| sk.hot_bound(role)) {
        push_bound_sprite_rotated(
            out,
            x,
            y,
            798.0,
            height,
            bound,
            [1.0, 1.0, 1.0, alpha],
            srgb,
            0.0,
            true,
        );
        let Some(quad) = out.last_mut() else {
            return;
        };
        quad.flags |= 32;
        // The rival flips only the vertical axis. A custom asymmetric bitmap
        // keeps its left and right details in the same columns on both sides.
        if upper {
            std::mem::swap(&mut quad.uv_min[1], &mut quad.uv_max[1]);
        }
    } else {
        let color = if red {
            [0.73, 0.22, 0.32, alpha]
        } else {
            [0.22, 0.43, 0.73, alpha]
        };
        let rotation = if upper { std::f32::consts::PI } else { 0.0 };
        push_rotated_rect(out, x, y, 798.0, height, 0.0, color, srgb, rotation);
        if let Some(quad) = out.last_mut() {
            quad.flags = 2 | 8;
        }
    }
}

pub(super) fn draw(
    out: &mut Vec<Instance>,
    impact: &SceneImpact,
    skin: Option<&Skin>,
    srgb: super::ColorSpace,
) {
    // The movie occupies the pool for 30 steps. Both luminous layers are
    // invisible from step 20 and the black additive quad contributes no RGB.
    if !(0..20).contains(&impact.age) {
        return;
    }
    let age = impact.age as u32;
    let pose = if age < 6 { age } else { 6 + (age - 6) / 2 };
    let (x, y) = (impact.x as f32, impact.y as f32);
    let direction = if impact.upper { 1.0 } else { -1.0 };
    let draw_half = |out: &mut Vec<_>, bound: &BoundSprite, size: f32, alpha| {
        // Both pools translate the same artwork. Crop the UVs and quad
        // together so a detail at +x stays at +x on the opposite edge.
        push_bound_sprite_rotated(
            out,
            x,
            y + direction * size / 4.0,
            size,
            size / 2.0,
            bound,
            [1.0, 1.0, 1.0, alpha],
            srgb,
            0.0,
            true,
        );
        let Some(quad) = out.last_mut() else {
            return;
        };
        let middle = (quad.uv_min[1] + quad.uv_max[1]) * 0.5;
        if impact.upper {
            quad.uv_min[1] = middle;
        } else {
            quad.uv_max[1] = middle;
        }
    };
    let sparks = skin.and_then(|s| s.hot_bound(HotRole::MissSparks)?.cell(pose, 7, 2));
    if let Some(cell) = sparks {
        draw_half(out, &cell, 240.0, 1.0);
    } else {
        // A skin without the spark sheet still gets the inward amber halo.
        let radius = if age == 0 { 44.0 } else { 100.0 };
        let opacity = (20 - age) as f32 / 20.0;
        let angle = if impact.upper {
            std::f32::consts::PI
        } else {
            0.0
        };
        push_rotated_rect(
            out,
            x,
            y + direction * radius / 2.0,
            radius * 2.0,
            radius,
            0.0,
            [1.0, 0.73, 0.3, opacity * 0.7],
            srgb,
            angle,
        );
        if let Some(quad) = out.last_mut() {
            quad.flags = 4 | 8;
        }
    }
    if age == 0 {
        return;
    }
    if let Some(flare) = skin.and_then(|s| s.hot_bound(HotRole::MissFlare)) {
        let (scale, alpha) = if age <= 10 {
            (age.min(9) as f32 / 10.0, 1.0)
        } else {
            let fade = age - 10;
            const ALPHAS: [u8; 9] = [229, 203, 178, 152, 128, 102, 76, 51, 25];
            (
                ((50 + fade) * 1024 / 50) as f32 / 1024.0,
                f32::from(ALPHAS[fade as usize - 1]) / 255.0,
            )
        };
        draw_half(out, flare, 180.0 * scale, alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::skin::{resolve_roles, SkinManifest};
    use crate::renderer::{ColorSpace, Half, Sprite};
    use crate::Palette;
    use rbviewer_core::layout::{BORDER_BOTTOM, BORDER_TOP};
    use rbviewer_core::scene::ImpactKind;

    #[test]
    fn stage_damage_flips_only_the_vertical_uv_and_keeps_each_edge_anchored() {
        let mut skin = Skin::builtin();
        skin.sprites.insert(
            "damage_eff_blue".into(),
            Sprite {
                x: 16,
                y: 29,
                w: 70,
                h: 13,
            },
        );
        for (age, top_scale, bottom_scale, byte) in
            [(1, 980, 977, 51), (4, 2048, 2037, 203), (29, 2048, 2037, 7)]
        {
            let mut quads = vec![];
            for upper in [true, false] {
                stage_band(
                    &mut quads,
                    if upper { Half::Upper } else { Half::Lower },
                    Palette::Blue,
                    age,
                    Some(&skin),
                    ColorSpace::Linear,
                );
            }
            let [top, bottom] = quads.as_slice() else {
                panic!("both bands must be visible");
            };
            assert_eq!(top.uv_min[0], bottom.uv_min[0]);
            assert_eq!(top.uv_max[0], bottom.uv_max[0]);
            assert_eq!(
                (top.uv_min[1], top.uv_max[1]),
                (bottom.uv_max[1], bottom.uv_min[1])
            );
            for (part, scale) in [(top, top_scale), (bottom, bottom_scale)] {
                assert_eq!(part.half[1], 70.0 * scale as f32 / 1024.0);
                assert_eq!(part.color[3], byte as f32 / 255.0);
                assert_eq!(part.rotation_cos, 1.0);
            }
            assert_eq!(top.center[1] - top.half[1], BORDER_TOP);
            assert_eq!(bottom.center[1] + bottom.half[1], BORDER_BOTTOM);
        }
    }

    #[test]
    fn both_edges_sample_opposite_halves_of_the_same_spark_cell() {
        let manifest: SkinManifest =
            serde_json::from_str(include_str!("../../../../assets/skin/atlas.json")).unwrap();
        let roles = resolve_roles(manifest.roles, &manifest.sprites);
        let skin = Skin {
            atlas_w: manifest.atlas.width,
            atlas_h: manifest.atlas.height,
            roles,
            sprites: manifest.sprites,
            score_panel: Default::default(),
            has_counter_row: false,
            fallback: None,
            hot: Default::default(),
        };
        let draw_at = |age, upper| {
            let miss = SceneImpact {
                kind: ImpactKind::Damage,
                age,
                upper,
                x: 384,
                y: if upper { BORDER_TOP } else { BORDER_BOTTOM } as i32,
            };
            let mut quads = Vec::new();
            draw(&mut quads, &miss, Some(&skin), ColorSpace::Linear);
            quads
        };
        for age in 0..20 {
            let top = draw_at(age, true);
            let bottom = draw_at(age, false);
            assert_eq!(top.len(), if age == 0 { 1 } else { 2 });
            assert_eq!(top.len(), bottom.len());
            for (a, b) in top.iter().zip(bottom) {
                assert_eq!(a.flags, 1 | 8);
                assert_eq!(a.uv_min[0], b.uv_min[0]);
                assert_eq!(a.uv_min[1], b.uv_max[1]);
                assert_eq!(a.rotation_cos, 1.0);
                assert_eq!(b.rotation_cos, 1.0);
                assert_eq!(a.center[1] - a.half[1], BORDER_TOP);
                assert_eq!(b.center[1] + b.half[1], BORDER_BOTTOM);
            }
        }
        let flare = |age| draw_at(age, false)[1];
        assert_eq!(flare(9).half, flare(10).half);
        assert!(flare(11).half[0] > flare(10).half[0]);
        assert_eq!(flare(19).color[3], 25.0 / 255.0);
        assert!(draw_at(20, true).is_empty());
        assert_eq!(draw_at(6, false)[0].uv_min, draw_at(7, false)[0].uv_min);
        assert_ne!(draw_at(7, false)[0].uv_min, draw_at(8, false)[0].uv_min);
    }
}
