//! Background and judgement-line instance construction.

use rbviewer_core::layout::{BORDER_BOTTOM, BORDER_TOP, BORDER_X, HIT_ZONE_INSET, PLAY_H, PLAY_W};
use rbviewer_core::SceneGeo;

use super::primitives::{push_rect, push_rotated_rect, push_sprite};
use super::{Instance, Skin};

/// K107, 0x1014f550 / 0x1014f640. Both sides share the clock-driven band
/// opacity. The thin foreground is drawn over it at full strength.
pub(super) fn draw_judge_line(
    out: &mut Vec<Instance>,
    skin: Option<&Skin>,
    y: f32,
    red: bool,
    [line, glow]: [f32; 2],
    surface_srgb: bool,
) {
    // Historical atlas names: local is pink, opponent is blue.
    let (band, centre, rgb) = if red {
        (
            ("judge_bg_local", "line_normal_red_bg"),
            ("judge_line_local", "line_normal_red"),
            [1.0, 0.35, 0.56],
        )
    } else {
        (
            ("judge_bg_opponent", "line_normal_blue_bg"),
            ("judge_line_opponent", "line_normal_blue"),
            [0.40, 0.70, 1.0],
        )
    };
    let [r, g, b] = rgb;
    // K143: D3D9 saturates the vertex colour before applying the texture alpha.
    // During a pre-roll slowdown the line layer itself can exceed 100 percent.
    let glow = glow.min(1.0);
    // Both native layers span 798 pixels about x=384; the viewport crops the ends.
    let width = 798.0;
    let x = PLAY_W / 2.0;
    for (role, alpha, additive) in [(band, glow, true), (centre, line, false)] {
        let start = out.len();
        if let Some((sk, part)) = skin.and_then(|sk| Some((sk, sk.role_or(role.0, role.1)?))) {
            push_sprite(
                out,
                x,
                y,
                part.w as f32,
                part.h as f32,
                part,
                sk.atlas_w,
                sk.atlas_h,
                [1.0, 1.0, 1.0, alpha],
                surface_srgb,
            );
            // K148: all four native line layers keep the texture's point filter.
            if let Some(sprite) = out.get_mut(start) {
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
                out.last_mut().unwrap().flags = 2;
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
        // 0x1014f640 selects blend 1 for the background, mapped to AFP 8.
        if additive {
            for instance in &mut out[start..] {
                instance.flags |= 8;
            }
        }
    }
}

/// Procedural playfield decor: lane dividers, the outer border, the hit-zone tint and the
/// entry lines. The base panel is not decor — hiding it would leave a hole.
pub(super) fn build_background(
    out: &mut Vec<Instance>,
    show_opponent: bool,
    geo: SceneGeo,
    surface_srgb: bool,
    skin_enabled: bool,
    decor: bool,
) {
    // Every gameplay line comes from the scene's HI-SPEED geometry: the in-field lines are the
    // fixed arcade constants at every factor, only the entry bands recede with the speed.
    let line_local = geo.line_local as f32;
    let entry_local = geo.entry_local as f32;
    let entry_opponent = geo.entry_opponent as f32;
    let hit_zone_top = line_local - HIT_ZONE_INSET;
    let panel = [0.065, 0.075, 0.105, 1.0];
    push_rect(
        out,
        PLAY_W / 2.0,
        PLAY_H / 2.0,
        PLAY_W,
        PLAY_H,
        0.0,
        panel,
        surface_srgb,
    );

    if decor {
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
                [0.35, 0.42, 0.55, 0.16],
                surface_srgb,
            );
        }
        // Outer border.
        for (x, y, w, h) in [
            (PLAY_W / 2.0, BORDER_TOP, PLAY_W - 2.0 * BORDER_X, 2.0),
            (PLAY_W / 2.0, BORDER_BOTTOM, PLAY_W - 2.0 * BORDER_X, 2.0),
            (BORDER_X, PLAY_H / 2.0, 2.0, BORDER_BOTTOM - BORDER_TOP),
            (
                PLAY_W - BORDER_X,
                PLAY_H / 2.0,
                2.0,
                BORDER_BOTTOM - BORDER_TOP,
            ),
        ] {
            push_rect(out, x, y, w, h, 0.0, [0.45, 0.52, 0.66, 0.38], surface_srgb);
        }
    }

    if decor && !skin_enabled {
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

    if decor {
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
    if decor && show_opponent {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::Sprite;

    #[test]
    fn partial_atlas_keeps_both_judge_line_layers() {
        // Only the red centre and the blue band are supplied by the skin.
        let skin = Skin {
            score_panel: Default::default(),
            has_counter_row: false,
            atlas_w: 16,
            atlas_h: 8,
            sprites: ["red", "blue"]
                .map(|name| {
                    (
                        name.into(),
                        Sprite {
                            x: 0,
                            y: 0,
                            w: 16,
                            h: 8,
                        },
                    )
                })
                .into(),
            roles: [
                ("judge_line_local".into(), "red".into()),
                ("judge_bg_opponent".into(), "blue".into()),
            ]
            .into(),
        };
        for glow in [1.0, 0.3] {
            let mut red = Vec::new();
            draw_judge_line(&mut red, Some(&skin), 500.0, true, [1.0, glow], false);
            assert_eq!(red.len(), 3);
            assert_eq!([red[0].center[1], red[1].center[1]], [473.0, 527.0]);
            assert_eq!([red[0].half, red[1].half], [[399.0, 9.0]; 2]);
            assert_eq!([red[0].color[3], red[1].color[3]], [glow * 0.48; 2]);
            assert_eq!((red[2].flags, red[2].color[3]), (1 | 32, 1.0));

            let mut blue = Vec::new();
            draw_judge_line(&mut blue, Some(&skin), 200.0, false, [1.0, glow], false);
            assert_eq!(blue.len(), 3);
            assert_eq!((blue[0].flags, blue[0].color[3]), (1 | 8 | 32, glow));
            assert_eq!((blue[1].flags, blue[1].center[1]), (0, 200.0));
        }
    }
}
