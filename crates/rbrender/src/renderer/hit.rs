//! Built-in ordinary hit and KEEP artwork for the pools in.
use super::primitives::push_bound_sprite_rotated;
use super::skin::HotRole;
use super::{BoundSprite, Instance, Skin};
use rbviewer_core::scene::{ImpactKind, SceneImpact};

pub(super) fn draw(
    out: &mut Vec<Instance>,
    impact: &SceneImpact,
    skin: &Skin,
    style: crate::HitStyle,
    srgb: super::ColorSpace,
) -> bool {
    let start = out.len();
    let alternate = style == crate::HitStyle::Alternate;
    let (x, y) = (impact.x as f32, impact.y as f32);
    let age = impact.age as u32;
    let mut draw = |bound: &BoundSprite, cy, w, h| {
        push_bound_sprite_rotated(out, x, cy, w, h, bound, [1.0; 4], srgb, 0.0, true);
    };
    let sparks = skin
        .hot_bound(HotRole::HitSparks)
        .and_then(|s| s.cell(age, 10, 3));
    if let Some(sparks) = &sparks {
        draw(sparks, y, 250.0, 266.0);
    }
    // Only the default ordinary hit adds the two upward columns. Their bottom
    // edges remain on the contact point even for an upper-half hit.
    if impact.kind == ImpactKind::Hit && !alternate && (1..12).contains(&age) {
        if let Some(column) = skin.hot_bound(HotRole::HitColumn) {
            let fade = age.saturating_sub(2);
            let fixed_tenth = |tenths: u32| ((tenths * 1024) / 10) as f32 / 1024.0;
            let w = 64.0 * fixed_tenth(20 - 2 * fade);
            for maximum in [5, 8] {
                let scale = if age <= 2 {
                    (age * maximum) as f32 * 0.5
                } else {
                    fixed_tenth(maximum * 10 + fade)
                };
                let h = 106.0 * scale;
                draw(column, y - h * 0.5, w, h);
            }
        }
    }
    for inst in &mut out[start..] {
        inst.proj_mode = super::PROJ_UPRIGHT;
    }
    sparks.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{ColorSpace, Sprite};
    use rustc_hash::FxHashMap;

    #[test]
    fn only_the_default_ordinary_hit_stretches_columns_above_the_contact() {
        let sprites: FxHashMap<_, _> = [
            (
                "spark".into(),
                Sprite {
                    x: 0,
                    y: 0,
                    w: 720,
                    h: 228,
                },
            ),
            (
                "beam".into(),
                Sprite {
                    x: 800,
                    y: 0,
                    w: 64,
                    h: 106,
                },
            ),
        ]
        .into_iter()
        .collect();
        let skin = Skin {
            roles: [
                ("hit_sparks".into(), *sprites.get("spark").unwrap()),
                ("hit_column".into(), *sprites.get("beam").unwrap()),
            ]
            .into_iter()
            .collect(),
            sprites,
            atlas_w: 1024,
            atlas_h: 256,
            score_panel: Default::default(),
            has_counter_row: false,
            fallback: None,
            hot: Default::default(),
        };
        for (upper, y) in [(true, 204), (false, 1098)] {
            let at = |age, kind, alternate| {
                let mut out = vec![];
                let e = SceneImpact {
                    x: 420,
                    y,
                    upper,
                    age,
                    kind,
                };
                draw(
                    &mut out,
                    &e,
                    &skin,
                    if alternate {
                        crate::HitStyle::Alternate
                    } else {
                        crate::HitStyle::Standard
                    },
                    ColorSpace::Linear,
                );
                out
            };
            for age in 0..40 {
                let default = at(age, ImpactKind::Hit, false);
                let alternate = at(age, ImpactKind::Hit, true);
                let keep = at(age, ImpactKind::Keep, false);
                assert_eq!(alternate.len(), usize::from(age < 30));
                assert_eq!(keep.len(), alternate.len());
                assert_eq!(
                    default.len(),
                    alternate.len() + 2 * usize::from((1..12).contains(&age))
                );
                if age < 30 {
                    assert_eq!(keep[0].uv_min, default[0].uv_min);
                    assert_eq!(default[0].flags, 9);
                    assert_eq!(alternate[0].uv_min, keep[0].uv_min);
                }
                for beam in default.iter().skip(1) {
                    assert_eq!(beam.center[1] + beam.half[1], y as f32);
                }
            }
            let second = at(2, ImpactKind::Hit, false);
            assert_eq!(second[1].half, [64.0, 265.0]);
            assert_eq!(second[2].half, [64.0, 424.0]);
        }
    }
}
