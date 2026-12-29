//! Background and judgement-line instance construction.

use rbviewer_core::layout::{BORDER_BOTTOM, BORDER_TOP, BORDER_X, HIT_ZONE_INSET, PLAY_W};
use rbviewer_core::SceneGeo;

use super::primitives::{push_rect, push_rotated_rect, push_sprite_rotated_uv_atlas};
use super::skin::HotRole;
use super::{ColorSpace, Instance, Skin};

///, /. Both sides share the clock-driven band
/// opacity. The thin foreground is drawn over it at full strength.
pub(super) fn draw_judge_line(
    out: &mut Vec<Instance>,
    skin: Option<&Skin>,
    y: f32,
    red: crate::Palette,
    [line, glow]: [f32; 2],
    surface_srgb: ColorSpace,
) {
    // Historical atlas names: local is pink, opponent is blue.
    let (band, centre, rgb) = if red.is_red() {
        (
            HotRole::JudgeBgLocal,
            HotRole::JudgeLineLocal,
            [1.0, 0.35, 0.56],
        )
    } else {
        (
            HotRole::JudgeBgOpponent,
            HotRole::JudgeLineOpponent,
            [0.40, 0.70, 1.0],
        )
    };
    let [r, g, b] = rgb;
    // : D3D9 saturates the vertex colour before applying the texture alpha.
    // During a pre-roll slowdown the line layer itself can exceed 100 percent.
    let intensity = super::style::number(
        &super::style::component(skin, "stage.judge_line")["params"]["glow_intensity"],
    )
    .unwrap_or(1.);
    let glow = (glow * intensity).clamp(0., 1.);
    // Span between the stage side rails so neither end protrudes past the track in 3D.
    let width = PLAY_W - 2.0 * BORDER_X;
    let x = PLAY_W / 2.0;
    for (role, alpha, additive) in [(band, glow, true), (centre, line, false)] {
        let start = out.len();
        if let Some(part) = skin.and_then(|sk| sk.hot_bound(role)) {
            let sprite_w = part.logical_w;
            // Wider textures keep 1:1 scale on the centre and trim their ends symmetrically.
            let uv = if sprite_w > width {
                let full = part.uv();
                let du = full[2] - full[0];
                let crop = (1.0 - width / sprite_w) * 0.5;
                [full[0] + du * crop, full[1], full[2] - du * crop, full[3]]
            } else {
                part.uv()
            };
            push_sprite_rotated_uv_atlas(
                out,
                x,
                y,
                width,
                part.logical_h,
                uv,
                [1.0, 1.0, 1.0, alpha],
                surface_srgb,
                0.0,
                additive,
                Some(part),
            );
            // : all four native line layers keep the texture's point filter.
            if let Some(sprite) = out.get_mut(start).filter(|_| part.nearest != Some(false)) {
                sprite.flags |= 32;
            }
        } else if additive {
            // The outside rims of the 72 px band brighten towards the edge.
            for (offset, rotation) in [(-27.0, std::f32::consts::PI), (27.0, 0.0)] {
                push_rotated_rect(
                    out,
                    x,
                    y + offset,
                    width,
                    18.0,
                    0.0,
                    [r, g, b, glow * 0.48],
                    surface_srgb,
                    rotation,
                );
                if let Some(instance) = out.last_mut() {
                    instance.flags = 2;
                }
            }
        } else {
            push_rect(out, x, y, width, 12.0, 0.0, [r, g, b, line], surface_srgb);
            push_rect(
                out,
                x,
                y,
                width,
                2.0,
                0.0,
                [1.0, 1.0, 1.0, line],
                surface_srgb,
            );
        }
        // selects blend 1 for the background, mapped to AFP 8.
        if additive && skin.and_then(|sk| sk.hot_bound(role)).is_none() {
            for instance in &mut out[start..] {
                instance.flags |= 8;
            }
        }
    }
}

/// Procedural playfield decor: lane dividers, the outer border, the hit-zone tint and the
/// entry lines. The base panel is not decor — hiding it would leave a hole.
#[allow(
    clippy::too_many_arguments,
    reason = "Background inputs pass independent scene, skin and projection inputs explicitly."
)]
pub(super) fn build_background(
    out: &mut Vec<Instance>,
    show_opponent: crate::OpponentVisibility,
    geo: SceneGeo,
    surface_srgb: ColorSpace,
    skin_enabled: crate::FeatureState,
    decor: crate::FeatureState,
    is_perspective: bool,
    far_horizon_y: f32,
) {
    if !is_perspective {
        build_background_2d(out, show_opponent, geo, surface_srgb, skin_enabled, decor);
        return;
    }

    // 3D tilted track: extend from the far horizon down past the bottom deck so the
    // homography maps the runway onto a seamless trapezoid that dissolves into the night sky.
    let far_mode = super::PROJ_PLANAR | super::PROJ_NO_HORIZON_FADE | super::PROJ_RUNWAY_FADE;
    let top_y = far_horizon_y.min(BORDER_TOP - 240.0);
    let line_local = geo.line_local as f32;
    let entry_local = geo.entry_local as f32;
    let entry_opponent = geo.entry_opponent as f32;
    let hit_zone_top = line_local - HIT_ZONE_INSET;
    let panel_bottom = BORDER_BOTTOM + 140.0;
    push_rect(
        out,
        PLAY_W * 0.5,
        (top_y + panel_bottom) * 0.5,
        PLAY_W,
        panel_bottom - top_y,
        0.0,
        [0.055, 0.075, 0.148, 0.88],
        surface_srgb,
    );
    out.last_mut().unwrap().proj_mode = far_mode;

    if decor.is_enabled() {
        // Seven lane dividers from the far horizon to the bottom border.
        for k in 0..=7 {
            let x = 96.0 + 96.0 * k as f32;
            push_rect(
                out,
                x,
                (top_y + BORDER_BOTTOM) * 0.5,
                1.5,
                BORDER_BOTTOM - top_y,
                0.0,
                [0.36, 0.42, 0.58, 0.14],
                surface_srgb,
            );
            out.last_mut().unwrap().proj_mode = far_mode;
        }

        // Liquid Glass outer rails: layered additive halo plus champagne-gold core.
        const GOLD_80: [f32; 3] = [0.910, 0.824, 0.608];
        const GOLD_98: [f32; 3] = [1.000, 0.984, 0.941];
        let rail_cy = (top_y + BORDER_BOTTOM) * 0.5;
        let rail_h = BORDER_BOTTOM - top_y;
        for x in [BORDER_X, PLAY_W - BORDER_X] {
            for (w, r, rgb, a, additive) in [
                (28.0, 14.0, GOLD_80, 0.06, true),
                (10.0, 5.0, GOLD_80, 0.22, true),
                (3.0, 1.5, GOLD_80, 0.85, false),
                (1.2, 0.6, GOLD_98, 0.85, false),
            ] {
                push_rect(
                    out,
                    x,
                    rail_cy,
                    w,
                    rail_h,
                    r,
                    [rgb[0], rgb[1], rgb[2], a],
                    surface_srgb,
                );
                if let Some(inst) = out.last_mut() {
                    inst.flags = if additive { 8 } else { 0 };
                    inst.proj_mode = far_mode;
                }
            }
        }

        // Soft bottom closing line below the console rail.
        for (h, r, a, additive) in [(14.0, 7.0, 0.10, true), (2.0, 0.0, 0.62, false)] {
            push_rect(
                out,
                PLAY_W * 0.5,
                BORDER_BOTTOM,
                PLAY_W - 2.0 * BORDER_X,
                h,
                r,
                [GOLD_80[0], GOLD_80[1], GOLD_80[2], a],
                surface_srgb,
            );
            if let Some(inst) = out.last_mut() {
                inst.flags = if additive { 8 } else { 0 };
                inst.proj_mode = far_mode;
            }
        }
    }

    // In-field hit-zone tint and entry lines (same anchors as 2D).
    if !skin_enabled.is_enabled() {
        push_rect(
            out,
            PLAY_W / 2.0,
            (hit_zone_top + line_local) / 2.0,
            PLAY_W - 2.0 * BORDER_X,
            line_local - hit_zone_top,
            0.0,
            [0.98, 0.35, 0.56, 0.045],
            surface_srgb,
        );
    }
    if decor.is_enabled() {
        push_rect(
            out,
            PLAY_W / 2.0,
            entry_local,
            PLAY_W - 2.0 * BORDER_X,
            1.0,
            0.0,
            [0.55, 0.62, 0.78, 0.12],
            surface_srgb,
        );
    }
    if decor.is_enabled() && show_opponent.is_shown() {
        push_rect(
            out,
            PLAY_W / 2.0,
            entry_opponent,
            PLAY_W - 2.0 * BORDER_X,
            1.0,
            0.0,
            [0.55, 0.62, 0.78, 0.10],
            surface_srgb,
        );
    }
}

/// Flat-2D playfield decor and base panel covering only the playable interior.
fn build_background_2d(
    out: &mut Vec<Instance>,
    show_opponent: crate::OpponentVisibility,
    geo: SceneGeo,
    surface_srgb: ColorSpace,
    skin_enabled: crate::FeatureState,
    decor: crate::FeatureState,
) {
    // fixed arcade constants at every factor, only the entry bands recede with the speed.
    let line_local = geo.line_local as f32;
    let entry_local = geo.entry_local as f32;
    let entry_opponent = geo.entry_opponent as f32;
    let hit_zone_top = line_local - HIT_ZONE_INSET;
    // Harmonized with DESIGN.md v2 NocturneDark (#101528).
    let panel = [0.063, 0.082, 0.157, 1.0];
    push_rect(
        out,
        PLAY_W / 2.0,
        (BORDER_TOP + BORDER_BOTTOM) * 0.5,
        PLAY_W,
        BORDER_BOTTOM - BORDER_TOP,
        0.0,
        panel,
        surface_srgb,
    );

    if decor.is_enabled() {
        // Lane guides: seven 96 px lanes from x=96 to x=672.
        for k in 0..=7 {
            let x = 96.0 + 96.0 * k as f32;
            push_rect(
                out,
                x,
                (BORDER_TOP + BORDER_BOTTOM) / 2.0,
                1.5,
                BORDER_BOTTOM - BORDER_TOP,
                0.0,
                [0.36, 0.42, 0.58, 0.14],
                surface_srgb,
            );
        }
        // Outer hairline border in brushed champagne gold.
        for (x, y, w, h) in [
            (PLAY_W / 2.0, BORDER_TOP, PLAY_W - 2.0 * BORDER_X, 2.0),
            (PLAY_W / 2.0, BORDER_BOTTOM, PLAY_W - 2.0 * BORDER_X, 2.0),
            (
                BORDER_X,
                (BORDER_TOP + BORDER_BOTTOM) * 0.5,
                2.0,
                BORDER_BOTTOM - BORDER_TOP,
            ),
            (
                PLAY_W - BORDER_X,
                (BORDER_TOP + BORDER_BOTTOM) * 0.5,
                2.0,
                BORDER_BOTTOM - BORDER_TOP,
            ),
        ] {
            push_rect(out, x, y, w, h, 0.0, [0.78, 0.65, 0.37, 0.28], surface_srgb);
        }
    }

    if decor.is_enabled() && !skin_enabled.is_enabled() {
        push_rect(
            out,
            PLAY_W / 2.0,
            (hit_zone_top + line_local) / 2.0,
            PLAY_W - 2.0 * BORDER_X,
            line_local - hit_zone_top,
            0.0,
            [0.98, 0.35, 0.56, 0.045],
            surface_srgb,
        );
    }

    if decor.is_enabled() {
        push_rect(
            out,
            PLAY_W / 2.0,
            entry_local,
            PLAY_W - 2.0 * BORDER_X,
            1.0,
            0.0,
            [0.55, 0.62, 0.78, 0.12],
            surface_srgb,
        );
    }
    if decor.is_enabled() && show_opponent.is_shown() {
        push_rect(
            out,
            PLAY_W / 2.0,
            entry_opponent,
            PLAY_W - 2.0 * BORDER_X,
            1.0,
            0.0,
            [0.55, 0.62, 0.78, 0.10],
            surface_srgb,
        );
    }
}

/// Fullscreen cover-fit quad (`background-size: cover`): covers the entire surface in
/// NDC via `PROJ_SCREEN_ORTHO` with symmetric UV cropping so the artwork never stretches.
pub(super) fn build_cover_quad(image: [u32; 2], screen: [u32; 2], brightness: f32) -> Instance {
    let image_aspect = image[0].max(1) as f32 / image[1].max(1) as f32;
    let screen_aspect = screen[0].max(1) as f32 / screen[1].max(1) as f32;
    let (u0, u1, v0, v1) = if image_aspect > screen_aspect {
        let crop = (1.0 - screen_aspect / image_aspect) * 0.5;
        (crop, 1.0 - crop, 0.0, 1.0)
    } else {
        let crop = (1.0 - image_aspect / screen_aspect) * 0.5;
        (0.0, 1.0, crop, 1.0 - crop)
    };
    let b = if brightness.is_finite() {
        brightness.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Instance {
        center: [0.5, 0.5],
        half: [0.5, 0.5],
        color: [b, b, b, 1.0],
        radius: 0.0,
        uv_min: [u0, v0],
        uv_max: [u1, v1],
        flags: 1,
        rotation_sin: 0.0,
        rotation_cos: 1.0,
        animation_id: 0,
        animation_tick: 0,
        proj_mode: super::PROJ_SCREEN_ORTHO,
        perspective: [0.0; 2],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::Sprite;
    use crate::Palette;

    #[test]
    fn partial_atlas_keeps_both_judge_line_layers() {
        // Only the red centre and the blue band are supplied by the skin.
        let red = Sprite {
            x: 0,
            y: 0,
            w: 16,
            h: 8,
        };
        let blue = Sprite {
            x: 0,
            y: 0,
            w: 16,
            h: 8,
        };
        let skin = Skin {
            style: Default::default(),
            atlas_w: 16,
            atlas_h: 8,
            sprites: [("red", red), ("blue", blue)]
                .map(|(name, sprite)| (name.into(), sprite))
                .into_iter()
                .collect(),
            roles: [
                ("judge_line_local".into(), red),
                ("judge_bg_opponent".into(), blue),
            ]
            .into_iter()
            .collect(),
            fallback: None,
            hot: Default::default(),
        };
        for glow in [1.0, 0.3] {
            let mut red = Vec::new();
            draw_judge_line(
                &mut red,
                Some(&skin),
                500.0,
                Palette::Red,
                [1.0, glow],
                ColorSpace::Linear,
            );
            assert_eq!(red.len(), 3);
            assert_eq!([red[0].center[1], red[1].center[1]], [473.0, 527.0]);
            let half_stage_w = (PLAY_W - 2.0 * BORDER_X) * 0.5;
            assert_eq!([red[0].half, red[1].half], [[half_stage_w, 9.0]; 2]);
            assert_eq!([red[0].color[3], red[1].color[3]], [glow * 0.48; 2]);
            assert_eq!((red[2].flags, red[2].color[3]), (1 | 32, 1.0));
            assert_eq!(red[2].half[0], half_stage_w);

            let mut blue = Vec::new();
            draw_judge_line(
                &mut blue,
                Some(&skin),
                200.0,
                Palette::Blue,
                [1.0, glow],
                ColorSpace::Linear,
            );
            assert_eq!(blue.len(), 3);
            assert_eq!((blue[0].flags, blue[0].color[3]), (1 | 8 | 32, glow));
            assert_eq!((blue[1].flags, blue[1].center[1]), (0, 200.0));
            assert_eq!(blue[0].half[0], half_stage_w);
        }
    }

    #[test]
    fn wide_judge_line_textures_crop_uv_to_stage_rails() {
        let band = Sprite {
            x: 10,
            y: 20,
            w: 798,
            h: 72,
        };
        let line = Sprite {
            x: 10,
            y: 100,
            w: 798,
            h: 16,
        };
        let skin = Skin {
            style: Default::default(),
            atlas_w: 1024,
            atlas_h: 256,
            sprites: [("band".to_string(), band), ("line".to_string(), line)]
                .into_iter()
                .collect(),
            roles: [
                ("judge_bg_local".to_string(), band),
                ("judge_line_local".to_string(), line),
            ]
            .into_iter()
            .collect(),
            fallback: None,
            hot: Default::default(),
        };
        let mut out = Vec::new();
        draw_judge_line(
            &mut out,
            Some(&skin),
            1098.0,
            Palette::Red,
            [1.0, 1.0],
            ColorSpace::Linear,
        );
        let half_stage_w = (PLAY_W - 2.0 * BORDER_X) * 0.5;
        assert_eq!(out.len(), 2);
        for (inst, sprite, flags) in [(&out[0], band, 1 | 8 | 32), (&out[1], line, 1 | 32)] {
            assert_eq!(inst.half[0], half_stage_w);
            assert!((inst.center[0] - inst.half[0] - BORDER_X).abs() < 1e-4);
            assert!((inst.center[0] + inst.half[0] - (PLAY_W - BORDER_X)).abs() < 1e-4);
            assert_eq!(inst.flags, flags);
            let u0 = sprite.x as f32 / 1024.0;
            let du = sprite.w as f32 / 1024.0;
            let expected_crop = (1.0 - (PLAY_W - 2.0 * BORDER_X) / sprite.w as f32) * 0.5 * du;
            assert!((inst.uv_min[0] - (u0 + expected_crop)).abs() < 1e-6);
            assert!((inst.uv_max[0] - (u0 + du - expected_crop)).abs() < 1e-6);
            assert_eq!(inst.uv_min[1], sprite.y as f32 / 256.0);
            assert_eq!(inst.uv_max[1], (sprite.y + sprite.h) as f32 / 256.0);
        }
    }

    #[test]
    fn flat_2d_background_is_unchanged_and_ignores_horizon() {
        let geo = SceneGeo::default();
        for opponent in [
            crate::OpponentVisibility::Hidden,
            crate::OpponentVisibility::Shown,
        ] {
            for decor in [crate::FeatureState::Enabled, crate::FeatureState::Disabled] {
                let mut a = Vec::new();
                let mut b = Vec::new();
                build_background(
                    &mut a,
                    opponent,
                    geo,
                    ColorSpace::Linear,
                    crate::FeatureState::Disabled,
                    decor,
                    false,
                    BORDER_TOP,
                );
                build_background(
                    &mut b,
                    opponent,
                    geo,
                    ColorSpace::Linear,
                    crate::FeatureState::Disabled,
                    decor,
                    false,
                    -2000.0,
                );
                assert_eq!(a, b);
                assert_eq!(
                    a[0].center,
                    [PLAY_W * 0.5, (BORDER_TOP + BORDER_BOTTOM) * 0.5]
                );
                assert_eq!(
                    a[0].half,
                    [PLAY_W * 0.5, (BORDER_BOTTOM - BORDER_TOP) * 0.5]
                );
                assert_eq!(a[0].color, [0.063, 0.082, 0.157, 1.0]);
                assert!(a.iter().all(|i| i.proj_mode == super::super::PROJ_PLANAR));
                if decor.is_enabled() {
                    // 1 panel + 8 guides (0..=7) + 4 hairlines + 1 hit tint + 1 local entry (+ 1 rival).
                    let expected = 15 + usize::from(opponent.is_shown());
                    assert_eq!(a.len(), expected);
                    assert_eq!(a[1].center, [96.0, (BORDER_TOP + BORDER_BOTTOM) * 0.5]);
                    assert_eq!(a[1].half, [0.75, (BORDER_BOTTOM - BORDER_TOP) * 0.5]);
                } else {
                    assert_eq!(a.len(), 1);
                }
            }
        }
    }

    #[test]
    fn perspective_background_extends_track_rails_with_alpha_runway_fade() {
        let geo = SceneGeo::default();
        for (far_y, expected_top) in [(-600.0, -600.0), (40.0, BORDER_TOP - 240.0)] {
            let mut out = Vec::new();
            build_background(
                &mut out,
                crate::OpponentVisibility::Shown,
                geo,
                ColorSpace::Linear,
                crate::FeatureState::Disabled,
                crate::FeatureState::Enabled,
                true,
                far_y,
            );
            let far_flag = super::super::PROJ_NO_HORIZON_FADE;
            let runway_flag = super::super::PROJ_RUNWAY_FADE;
            let runway_mode = super::super::PROJ_PLANAR | far_flag | runway_flag;
            let panel = &out[0];
            assert_eq!(panel.center[1] - panel.half[1], expected_top);
            assert_eq!(panel.center[1] + panel.half[1], BORDER_BOTTOM + 140.0);
            assert_eq!(panel.color, [0.055, 0.075, 0.148, 0.88]);
            assert_eq!(panel.proj_mode, runway_mode);

            // Seven lane dividers from top_y to BORDER_BOTTOM.
            for (k, lane) in out.iter().skip(1).take(7).enumerate() {
                assert_eq!(lane.center[0], 96.0 + 96.0 * k as f32);
                assert_eq!(lane.center[1] - lane.half[1], expected_top);
                assert_eq!(lane.center[1] + lane.half[1], BORDER_BOTTOM);
                assert_eq!(lane.proj_mode, runway_mode);
            }

            // Liquid Glass outer rails on both BORDER_X sides with additive glow and bright core.
            for rail_x in [BORDER_X, PLAY_W - BORDER_X] {
                let rails: Vec<_> = out
                    .iter()
                    .filter(|i| {
                        i.center[0] == rail_x
                            && (i.center[1] - i.half[1] - expected_top).abs() < 1e-3
                    })
                    .collect();
                assert!(rails.len() >= 4);
                assert!(rails.iter().any(|i| i.flags & 8 != 0));
                assert!(rails.iter().any(|i| i.flags & 8 == 0 && i.color[3] >= 0.8));
                assert!(rails.iter().all(|i| i.proj_mode == runway_mode));
            }

            // The far runway now dissolves through shader alpha; no opaque overlay mask remains.
            assert!(out.iter().all(|i| i.flags != 2));
        }
    }

    #[test]
    fn cover_quad_crops_symmetrically_without_stretching() {
        // Landscape screen (16:9) with a square cover: full width, symmetric vertical crop.
        let landscape = build_cover_quad([1000, 1000], [1920, 1080], 1.0);
        assert_eq!(landscape.center, [0.5, 0.5]);
        assert_eq!(landscape.half, [0.5, 0.5]);
        assert_eq!(landscape.proj_mode, super::super::PROJ_SCREEN_ORTHO);
        assert_eq!(landscape.flags, 1);
        assert!((landscape.uv_min[0]).abs() < 1e-6);
        assert!((landscape.uv_max[0] - 1.0).abs() < 1e-6);
        assert!(landscape.uv_min[1] > 0.0 && landscape.uv_max[1] < 1.0);
        let v_sum = landscape.uv_min[1] + landscape.uv_max[1];
        assert!((v_sum - 1.0).abs() < 1e-6);
        let v_span = landscape.uv_max[1] - landscape.uv_min[1];
        assert!((v_span - 9.0 / 16.0).abs() < 1e-5);

        // Portrait screen (9:16) with a square cover: full height, symmetric horizontal crop.
        let portrait = build_cover_quad([1000, 1000], [1080, 1920], 0.4);
        assert_eq!(portrait.color, [0.4, 0.4, 0.4, 1.0]);
        assert!((portrait.uv_min[1]).abs() < 1e-6 && (portrait.uv_max[1] - 1.0).abs() < 1e-6);
        let u_span = portrait.uv_max[0] - portrait.uv_min[0];
        assert!((u_span - 9.0 / 16.0).abs() < 1e-5);
        assert!((portrait.uv_min[0] + portrait.uv_max[0] - 1.0).abs() < 1e-6);

        // Brightness is clamped into [0, 1] and non-finite falls back to 1.0.
        assert_eq!(build_cover_quad([64, 64], [64, 64], 2.0).color[0], 1.0);
        assert_eq!(build_cover_quad([64, 64], [64, 64], -1.0).color[0], 0.0);
        assert_eq!(build_cover_quad([64, 64], [64, 64], f32::NAN).color[0], 1.0);
    }
}
