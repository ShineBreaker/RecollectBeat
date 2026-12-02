//! Background and judgement-line instance construction.

use rbviewer_core::layout::{BORDER_BOTTOM, BORDER_TOP, BORDER_X, HIT_ZONE_INSET, PLAY_H, PLAY_W};
use rbviewer_core::SceneGeo;

use super::primitives::{push_rect, push_sprite};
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

pub(super) fn build_background(
    out: &mut Vec<Instance>,
    show_opponent: bool,
    geo: SceneGeo,
    surface_srgb: bool,
    skin: Option<&Skin>,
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
    if let Some(skin) = skin {
        draw_judge_line(
            out,
            skin,
            line_local,
            "judge_bg_local",
            "judge_line_local",
            surface_srgb,
        );
        if show_opponent {
            draw_judge_line(
                out,
                skin,
                opponent_line,
                "judge_bg_opponent",
                "judge_line_opponent",
                surface_srgb,
            );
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
        push_rect(
            out,
            PLAY_W / 2.0,
            line_local,
            PLAY_W - 2.0 * BORDER_X,
            3.0,
            0.0,
            [1.0, 0.85, 0.35, 0.92],
            surface_srgb,
        );
    }

    // Auxiliary (sub-judgement) lines. With a skin these use the neon `sub_line` sprite close to
    // the arcade visual weight; without one the thin fallback strip stays. Ring count/activation
    // per difficulty is unknown (needs original-game sampling, docs/sub-judge-line-spec.md), so
    // the markers stay constant at the three slot centres for now.
    if let Some((sub, sk)) = skin.and_then(|s| s.role("sub_line").map(|r| (r, s))) {
        push_sprite(
            out,
            PLAY_W / 2.0,
            aux_local,
            sub.w as f32,
            sub.h as f32,
            sub,
            sk.atlas_w,
            sk.atlas_h,
            [1.0, 1.0, 1.0, 1.0],
            surface_srgb,
        );
    } else {
        push_rect(
            out,
            PLAY_W / 2.0,
            aux_local,
            PLAY_W - 2.0 * BORDER_X,
            1.5,
            0.0,
            [0.30, 0.85, 0.95, 0.42],
            surface_srgb,
        );
    }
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
    for x in [128.0, 384.0, 640.0] {
        push_sub_ring(out, skin, x, aux_local, [1.0, 1.0, 1.0, 0.9], surface_srgb);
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
        if let Some((sub, sk)) = skin.and_then(|s| s.role("sub_line").map(|r| (r, s))) {
            push_sprite(
                out,
                PLAY_W / 2.0,
                aux_opponent,
                sub.w as f32,
                sub.h as f32,
                sub,
                sk.atlas_w,
                sk.atlas_h,
                [1.0, 1.0, 1.0, 0.8],
                surface_srgb,
            );
        } else {
            push_rect(
                out,
                PLAY_W / 2.0,
                aux_opponent,
                PLAY_W - 2.0 * BORDER_X,
                1.5,
                0.0,
                [0.55, 0.75, 1.0, 0.30],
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
        for x in [128.0, 384.0, 640.0] {
            push_sub_ring(
                out,
                skin,
                x,
                aux_opponent,
                [1.0, 1.0, 1.0, 0.75],
                surface_srgb,
            );
        }
    }
}

/// The judgement-point ring on the auxiliary line: the `sub_ring` sprite when the skin packs
/// it, otherwise the old small fallback square so the marker never disappears entirely.
fn push_sub_ring(
    out: &mut Vec<Instance>,
    skin: Option<&Skin>,
    x: f32,
    y: f32,
    tint: [f32; 4],
    surface_srgb: bool,
) {
    if let Some((ring, sk)) = skin.and_then(|s| s.role("sub_ring").map(|r| (r, s))) {
        push_sprite(
            out,
            x,
            y,
            ring.w as f32,
            ring.h as f32,
            ring,
            sk.atlas_w,
            sk.atlas_h,
            tint,
            surface_srgb,
        );
    } else {
        push_rect(
            out,
            x,
            y,
            14.0,
            14.0,
            4.0,
            [0.30, 0.85, 0.95, tint[3] * 0.5],
            surface_srgb,
        );
    }
}
