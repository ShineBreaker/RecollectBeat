//! Background and judgement-line instance construction.

use rbviewer_core::layout::{PLAY_H, PLAY_W};
use rbviewer_core::SceneGeo;

use super::primitives::{push_rect, push_sprite};
use super::{Instance, Skin};

const BORDER_TOP: f32 = 80.0;
const BORDER_BOTTOM: f32 = 1222.0;
const BORDER_X: f32 = 36.0;
// The hit-window top edge as an offset above the local judgement line (1098 - 976 = 122 at
// hi-speed 1). The judgement windows scale with the geometry, so the tint does too.
const HIT_ZONE_INSET: f32 = 122.0;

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

    // Auxiliary and entry lines, and the top slot markers.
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
        push_rect(
            out,
            x,
            aux_local,
            14.0,
            14.0,
            4.0,
            [0.30, 0.85, 0.95, 0.45],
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
            aux_opponent,
            PLAY_W - 2.0 * BORDER_X,
            1.5,
            0.0,
            [0.55, 0.75, 1.0, 0.30],
            surface_srgb,
        );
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
            push_rect(
                out,
                x,
                aux_opponent,
                12.0,
                12.0,
                4.0,
                [0.55, 0.75, 1.0, 0.38],
                surface_srgb,
            );
        }
    }
}
