//! Background and judgement-line instance construction.

use rbviewer_core::layout::{BORDER_BOTTOM, BORDER_TOP, BORDER_X, HIT_ZONE_INSET, PLAY_H, PLAY_W};
use rbviewer_core::SceneGeo;

use super::primitives::{push_rect, push_rotated_rect, push_sprite};
use super::{Instance, Skin};

fn draw_judge_line(
    out: &mut Vec<Instance>,
    skin: &Skin,
    y: f32,
    bg_role: &str,
    line_role: &str,
    surface_srgb: bool,
) {
    if let Some(bg) = skin.role(bg_role) {
        push_sprite(
            out,
            PLAY_W / 2.0,
            y,
            bg.w as f32,
            bg.h as f32,
            bg,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, 0.92],
            surface_srgb,
        );
    }
    if let Some(line) = skin.role(line_role) {
        push_sprite(
            out,
            PLAY_W / 2.0,
            y,
            line.w as f32,
            line.h as f32,
            line,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, 1.0],
            surface_srgb,
        );
    }
}

/// Ring drawing parameters bundled to keep the builder signatures small: the note-size scale
/// (rings match the note size) and the chart-side palette of the half the ring sits in.
#[derive(Clone, Copy)]
pub(super) struct RingStyle {
    pub scale: f32,
    pub red: bool,
}

/// Which chart-side palette each screen half shows: `(upper_red, lower_red)`. The judgement
/// line and the neon bar inside the judgement rings follow the *chart side routed through the
/// half*, not the half itself: solo blue-side play mirrors the chart into the lower half, so
/// the lower line turns blue there (user-verified rule, docs/ui-design.md).
pub type HalfRed = (bool, bool);

#[allow(clippy::too_many_arguments)]
pub(super) fn build_background(
    out: &mut Vec<Instance>,
    show_opponent: bool,
    geo: SceneGeo,
    surface_srgb: bool,
    skin: Option<&Skin>,
    ring_xs: &[f32],
    ring_scale: f32,
    half_red: HalfRed,
) {
    // Every gameplay line comes from the scene's HI-SPEED geometry: the in-field lines are the
    // fixed arcade constants at every factor, only the entry bands recede with the speed.
    let line_local = geo.line_local as f32;
    let line_opponent = geo.line_opponent as f32;
    let aux_local = geo.aux_local as f32;
    let aux_opponent = geo.aux_opponent as f32;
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

    let opponent_line = line_opponent;
    // Role names are historical: `local` sprites are the red/pink palette and `opponent` the
    // blue one. The palette each half uses comes from `half_red`, not the local flag.
    let roles = |red: bool| {
        if red {
            ("judge_bg_local", "judge_line_local")
        } else {
            ("judge_bg_opponent", "judge_line_opponent")
        }
    };
    if let Some(skin) = skin {
        let (bg, line) = roles(half_red.1);
        draw_judge_line(out, skin, line_local, bg, line, surface_srgb);
        if show_opponent {
            let (bg, line) = roles(half_red.0);
            draw_judge_line(out, skin, opponent_line, bg, line, surface_srgb);
        }
    } else {
        // Local judgement area and entry line.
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
        let line_rgb = if half_red.1 {
            [1.0, 0.35, 0.56]
        } else {
            [0.40, 0.70, 1.0]
        };
        push_rect(
            out,
            PLAY_W / 2.0,
            line_local,
            PLAY_W - 2.0 * BORDER_X,
            3.0,
            0.0,
            [line_rgb[0], line_rgb[1], line_rgb[2], 0.92],
            surface_srgb,
        );
    }

    // Auxiliary (sub-judgement) markers. The original draws no full-width line at the aux
    // positions: the neon segment exists only inside the three judgement-point rings
    // (measured on gameplay captures, docs/sub-judge-line-spec.md), so nothing spans the field
    // here. Ring count/activation per difficulty is unknown, so the markers stay constant at
    // the three slot centres for now.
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
    for &x in ring_xs {
        push_sub_ring(
            out,
            skin,
            x,
            aux_local,
            false,
            RingStyle {
                scale: ring_scale,
                red: half_red.1,
            },
            [1.0, 1.0, 1.0, 0.9],
            surface_srgb,
        );
    }

    if show_opponent {
        if skin.is_none() {
            push_rect(
                out,
                PLAY_W / 2.0,
                opponent_line,
                PLAY_W - 2.0 * BORDER_X,
                2.0,
                0.0,
                [0.55, 0.75, 1.0, 0.55],
                surface_srgb,
            );
        }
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
        for &x in ring_xs {
            push_sub_ring(
                out,
                skin,
                x,
                aux_opponent,
                true,
                RingStyle {
                    scale: ring_scale,
                    red: half_red.0,
                },
                [1.0, 1.0, 1.0, 0.75],
                surface_srgb,
            );
        }
    }
}

/// The judgement-point ring on the auxiliary line: the `sub_ring` sprite when the skin packs
/// it, otherwise the old small fallback square so the marker never disappears entirely.
#[allow(clippy::too_many_arguments)]
fn push_sub_ring(
    out: &mut Vec<Instance>,
    skin: Option<&Skin>,
    x: f32,
    y: f32,
    upper: bool,
    style: RingStyle,
    tint: [f32; 4],
    surface_srgb: bool,
) {
    let ring_scale = style.scale;
    // Directional marker measured on the original: the triangle inside the ring points at the
    // half's judgement line — up in the upper half, down in the lower one.
    let role = if upper {
        "sub_ring_up"
    } else {
        "sub_ring_down"
    };
    if let Some((ring, sk)) =
        skin.and_then(|s| s.role(role).or_else(|| s.role("sub_ring")).map(|r| (r, s)))
    {
        // Ring sprites scale with the object size setting, like notes do — the original's
        // judgement-point rings are the same visual size as the notes themselves.
        push_sprite(
            out,
            x,
            y,
            ring.w as f32 * ring_scale,
            ring.h as f32 * ring_scale,
            ring,
            sk.atlas_w,
            sk.atlas_h,
            tint,
            surface_srgb,
        );
    } else {
        push_primitive_ring(out, x, y, upper, style, tint[3], surface_srgb);
    }
}

/// Procedural judgement-point ring, measured on the original gameplay captures: a dark
/// translucent disc with a thin white outline, an inset dark triangle pointing at the half's
/// judgement line, and a short neon horizontal bar crossing the ring in the judgement line's
/// colour (cyan on the upper half, magenta on the lower). The original draws no full-width
/// auxiliary line outside the rings, so this primitive stands in for both skin-less rendering
/// and for atlases that carry no ring sprite (the arcade itself has no ring texture: the rings
/// are not in `gmobject.ifs`).
fn push_primitive_ring(
    out: &mut Vec<Instance>,
    x: f32,
    y: f32,
    upper: bool,
    style: RingStyle,
    alpha: f32,
    surface_srgb: bool,
) {
    let red = style.red;
    let ring_scale = style.scale;
    // Neon bar follows the chart-side palette of the half (pink for the red side, cyan for
    // the blue), not the screen position.
    let neon = if red {
        [1.0, 0.30, 0.55]
    } else {
        [0.35, 0.78, 1.0]
    };
    let s = ring_scale;
    // Dark disc, then the white outline as a 2px annulus of two stacked circles.
    push_rect(
        out,
        x,
        y,
        64.0 * s,
        64.0 * s,
        32.0 * s,
        [0.01, 0.07, 0.03, alpha * 0.4],
        surface_srgb,
    );
    push_rect(
        out,
        x,
        y,
        64.0 * s,
        64.0 * s,
        32.0 * s,
        [0.88, 0.93, 0.90, alpha * 0.95],
        surface_srgb,
    );
    push_rect(
        out,
        x,
        y,
        58.0 * s,
        58.0 * s,
        29.0 * s,
        [0.01, 0.07, 0.03, alpha * 0.55],
        surface_srgb,
    );
    // Inset triangle pointing at the judgement line: two sloped edges plus a base bar.
    let dir = if upper { -1.0 } else { 1.0 };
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
