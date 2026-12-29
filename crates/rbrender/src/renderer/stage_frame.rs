//! Original DESIGN.md v2 full-screen-adaptive stage frame and outer extension.
//!
//! Draws clean Nocturne top canopy and bottom console rails with subtle champagne-gold
//! trim and beat-reactive Liquid Glass accent bars. There are no left/right side pillars,
//! leaving the full playfield width (`0..PLAY_W`) open between `BORDER_TOP` and
//! `BORDER_BOTTOM`. When an imported `gmframe` layer is active, the default canopy/deck
//! frame yields to it and only the full-screen outer extension continues seamlessly past
//! `y = 0` and `y = 1360`.

use rbviewer_core::layout::{BORDER_BOTTOM, BORDER_TOP, PLAY_H, PLAY_W};

use super::primitives::{push_rect, push_rotated_rect};
use super::{ColorSpace, Instance};
use crate::OpponentVisibility;

// DESIGN.md v2 palette (linear-friendly normalized sRGB constants).
const NOCTURNE_DEEP: [f32; 4] = [0.043, 0.059, 0.118, 1.0]; // #0B0F1E
const NOCTURNE_CANOPY: [f32; 4] = [0.051, 0.071, 0.141, 0.94]; // #0D1224
const NOCTURNE_DECK: [f32; 4] = [0.055, 0.078, 0.157, 0.94]; // #0E1428
const GOLD_80: [f32; 3] = [0.910, 0.824, 0.608]; // #E8D29B
const GOLD_60: [f32; 3] = [0.780, 0.651, 0.369]; // #C7A65E
const GOLD_98: [f32; 3] = [1.000, 0.984, 0.941]; // #FFFBF0
const LOCAL_PINK: [f32; 3] = [0.929, 0.169, 0.518]; // #ED2B84
const OPPONENT_BLUE: [f32; 3] = [0.094, 0.580, 0.925]; // #1894EC

fn side_rgb(red: bool) -> [f32; 3] {
    if red {
        LOCAL_PINK
    } else {
        OPPONENT_BLUE
    }
}

fn rgba(rgb: [f32; 3], a: f32) -> [f32; 4] {
    [rgb[0], rgb[1], rgb[2], a]
}

/// Emits seamless full-screen Nocturne extensions above `y = 0` and below `y = PLAY_H`
/// when a tall portrait display leaves vertical slack outside the 768x1360 logical field.
pub(super) fn push_outer_extension(
    out: &mut Vec<Instance>,
    (y_top, y_bottom): (f32, f32),
    half_red: (bool, bool),
    has_imported_frame: bool,
    beat_pulse: f32,
    surface_srgb: ColorSpace,
) {
    let pulse = beat_pulse.clamp(0.0, 1.0);
    let local_rgb = side_rgb(half_red.1);
    let rival_rgb = side_rgb(half_red.0);

    // Top full-screen extension (y_top .. 0).
    if y_top < -0.5 {
        let span = -y_top;
        let cy = y_top * 0.5;
        push_rect(
            out,
            PLAY_W * 0.5,
            cy,
            PLAY_W,
            span,
            0.0,
            NOCTURNE_DEEP,
            surface_srgb,
        );

        // Soft vertical fade rising from the canopy seam into NocturneDeep.
        let fade_h = span.min(180.0);
        push_rotated_rect(
            out,
            PLAY_W * 0.5,
            -fade_h * 0.5,
            PLAY_W,
            fade_h,
            0.0,
            [
                NOCTURNE_CANOPY[0],
                NOCTURNE_CANOPY[1],
                NOCTURNE_CANOPY[2],
                0.85,
            ],
            surface_srgb,
            0.0,
        );
        if let Some(inst) = out.last_mut() {
            inst.flags = 2;
        }

        // Delicate ambient rival tint near the upper canopy edge.
        let glow_h = span.min(90.0);
        push_rotated_rect(
            out,
            PLAY_W * 0.5,
            -glow_h * 0.5,
            PLAY_W * 0.72,
            glow_h,
            0.0,
            rgba(rival_rgb, 0.055 + 0.04 * pulse),
            surface_srgb,
            0.0,
        );
        if let Some(inst) = out.last_mut() {
            inst.flags = 2 | 8;
        }

        let (seam_h, seam_alpha) = if has_imported_frame {
            (1.5, 0.28)
        } else {
            (1.2, 0.18)
        };
        push_rect(
            out,
            PLAY_W * 0.5,
            -1.0,
            PLAY_W - 48.0,
            seam_h,
            0.0,
            rgba(GOLD_60, seam_alpha),
            surface_srgb,
        );
    }

    // Bottom full-screen extension (PLAY_H .. y_bottom).
    if y_bottom > PLAY_H + 0.5 {
        let span = y_bottom - PLAY_H;
        let cy = PLAY_H + span * 0.5;
        push_rect(
            out,
            PLAY_W * 0.5,
            cy,
            PLAY_W,
            span,
            0.0,
            NOCTURNE_DEEP,
            surface_srgb,
        );

        let fade_h = span.min(200.0);
        push_rotated_rect(
            out,
            PLAY_W * 0.5,
            PLAY_H + fade_h * 0.5,
            PLAY_W,
            fade_h,
            0.0,
            [NOCTURNE_DECK[0], NOCTURNE_DECK[1], NOCTURNE_DECK[2], 0.88],
            surface_srgb,
            std::f32::consts::PI,
        );
        if let Some(inst) = out.last_mut() {
            inst.flags = 2;
        }

        // Soft breathing player-side Liquid Glass aura wash into the lower bezel.
        let glow_h = span.min(110.0);
        push_rotated_rect(
            out,
            PLAY_W * 0.5,
            PLAY_H + glow_h * 0.5,
            PLAY_W * 0.78,
            glow_h,
            0.0,
            rgba(local_rgb, 0.075 + 0.055 * pulse),
            surface_srgb,
            std::f32::consts::PI,
        );
        if let Some(inst) = out.last_mut() {
            inst.flags = 2 | 8;
        }

        let (seam_h, seam_alpha) = if has_imported_frame {
            (1.5, 0.30)
        } else {
            (1.2, 0.20)
        };
        push_rect(
            out,
            PLAY_W * 0.5,
            PLAY_H + 1.0,
            PLAY_W - 48.0,
            seam_h,
            0.0,
            rgba(GOLD_60, seam_alpha),
            surface_srgb,
        );
    }
}

/// Screen-space immersive night backdrop for tilted-perspective and landscape 2D views.
///
/// Runs in `outer_frame_instances` under `PROJ_SCREEN_ORTHO` (`logical` in `[0..1] x [0..1]`)
/// before any portrait extension so side wings and letterbox margins share the NocturneDeep
/// sky with restrained beat-reactive ambience instead of dead black bars.
pub(super) fn push_immersive_background(
    out: &mut Vec<Instance>,
    half_red: (bool, bool),
    beat_pulse: f32,
    surface_srgb: ColorSpace,
) {
    let pulse = beat_pulse.clamp(0.0, 1.0);
    let local_rgb = side_rgb(half_red.1);
    let rival_rgb = side_rgb(half_red.0);

    let mut push_screen = |cx: f32,
                           cy: f32,
                           w: f32,
                           h: f32,
                           rotation_sin: f32,
                           rotation_cos: f32,
                           color: [f32; 4],
                           flags: u32| {
        push_rect(out, cx, cy, w, h, 0.0, color, surface_srgb);
        if let Some(inst) = out.last_mut() {
            inst.flags = flags;
            inst.proj_mode = super::PROJ_SCREEN_ORTHO;
            inst.rotation_sin = rotation_sin;
            inst.rotation_cos = rotation_cos;
        }
    };

    // 1. Solid NocturneDeep base covering the entire physical surface (no edge AA seam).
    push_screen(0.5, 0.5, 1.0, 1.0, 0.0, 1.0, NOCTURNE_DEEP, 64);

    // 2. Soft vertical starry-sky gradient: deeper zenith, faint indigo lift toward the runway.
    push_screen(0.5, 0.5, 1.0, 1.3, 0.0, 1.0, [0.075, 0.105, 0.225, 0.52], 2);
    // Faint cool horizon bloom just above the runway so the far track melts into the sky.
    push_screen(
        0.5,
        0.22,
        1.0,
        0.42,
        0.0,
        1.0,
        rgba(OPPONENT_BLUE, 0.035),
        2 | 8,
    );

    // 3. Side Liquid Glass ambience washes: full-height quarter-turned tapers whose local +y
    // points at the nearest screen edge, so the shader fades them smoothly to zero toward the
    // centre without any rectangular seam, gently breathing with the beat.
    for (left, rgb, strength) in [(true, rival_rgb, 0.042), (false, local_rgb, 0.052)] {
        for (span, k) in [(0.46, 0.55), (0.26, 1.0)] {
            let (cx, rotation_sin) = if left {
                (span * 0.5, -1.0)
            } else {
                (1.0 - span * 0.5, 1.0)
            };
            push_screen(
                cx,
                0.5,
                1.0,
                span,
                rotation_sin,
                0.0,
                rgba(rgb, (strength + 0.03 * pulse) * k),
                2 | 8,
            );
        }
    }
}

/// Emits the built-in top canopy and bottom console deck inside the 768x1360 logical
/// playfield. Leaves the full playfield width (`0..PLAY_W`) open between `BORDER_TOP` and
/// `BORDER_BOTTOM` so there are no left/right side borders.
pub(super) fn push_default_stage_frame(
    out: &mut Vec<Instance>,
    half_red: (bool, bool),
    show_opponent: OpponentVisibility,
    beat_pulse: f32,
    surface_srgb: ColorSpace,
) {
    let pulse = beat_pulse.clamp(0.0, 1.0);
    let local_rgb = side_rgb(half_red.1);
    let rival_rgb = side_rgb(half_red.0);

    // 1. Top architectural canopy (y = 0 .. BORDER_TOP).
    push_rect(
        out,
        PLAY_W * 0.5,
        BORDER_TOP * 0.5,
        PLAY_W,
        BORDER_TOP,
        0.0,
        NOCTURNE_CANOPY,
        surface_srgb,
    );
    // Subtle downward bevel shadow inside the canopy edge.
    push_rotated_rect(
        out,
        PLAY_W * 0.5,
        BORDER_TOP - 10.0,
        PLAY_W,
        20.0,
        0.0,
        rgba(GOLD_60, 0.09),
        surface_srgb,
        0.0,
    );
    if let Some(inst) = out.last_mut() {
        inst.flags = 2;
    }
    if show_opponent.is_shown() {
        // Subtle rival-side breathing aura bar strictly above BORDER_TOP.
        push_rect(
            out,
            PLAY_W * 0.5,
            BORDER_TOP - 8.0,
            528.0,
            2.5,
            1.25,
            rgba(rival_rgb, 0.28 + 0.22 * pulse),
            surface_srgb,
        );
        if let Some(inst) = out.last_mut() {
            inst.flags |= 8;
        }
    }
    // Primary top cornice rail (y = 78..80, never intruding past y = 80).
    push_rect(
        out,
        PLAY_W * 0.5,
        BORDER_TOP - 1.0,
        PLAY_W,
        2.0,
        0.0,
        rgba(GOLD_60, 0.65),
        surface_srgb,
    );
    push_rect(
        out,
        PLAY_W * 0.5,
        BORDER_TOP - 2.5,
        PLAY_W - 48.0,
        1.0,
        0.0,
        rgba(GOLD_98, 0.24),
        surface_srgb,
    );
    // Symmetrical wing chamfer accents flanking the center title space.
    for cx in [92.0, PLAY_W - 92.0] {
        push_rect(
            out,
            cx,
            BORDER_TOP - 10.0,
            116.0,
            1.5,
            0.0,
            rgba(GOLD_80, 0.34),
            surface_srgb,
        );
    }
    // Subtle top center crest diamond (strictly above BORDER_TOP).
    push_rotated_rect(
        out,
        PLAY_W * 0.5,
        BORDER_TOP - 12.0,
        10.0,
        10.0,
        1.0,
        rgba(GOLD_80, 0.62),
        surface_srgb,
        std::f32::consts::FRAC_PI_4,
    );
    push_rotated_rect(
        out,
        PLAY_W * 0.5,
        BORDER_TOP - 12.0,
        5.0,
        5.0,
        0.5,
        rgba(GOLD_98, 0.72),
        surface_srgb,
        std::f32::consts::FRAC_PI_4,
    );

    // 2. Bottom arcade console deck (y = BORDER_BOTTOM .. PLAY_H).
    let deck_h = PLAY_H - BORDER_BOTTOM;
    let deck_cy = BORDER_BOTTOM + deck_h * 0.5;
    push_rect(
        out,
        PLAY_W * 0.5,
        deck_cy,
        PLAY_W,
        deck_h,
        0.0,
        NOCTURNE_DECK,
        surface_srgb,
    );
    // Subtle upward bevel glow along the lower ledge.
    push_rotated_rect(
        out,
        PLAY_W * 0.5,
        BORDER_BOTTOM + 12.0,
        PLAY_W,
        24.0,
        0.0,
        rgba(GOLD_80, 0.11),
        surface_srgb,
        std::f32::consts::PI,
    );
    if let Some(inst) = out.last_mut() {
        inst.flags = 2;
    }
    // Player-side breathing Liquid Glass console aura bar strictly below BORDER_BOTTOM.
    push_rect(
        out,
        PLAY_W * 0.5,
        BORDER_BOTTOM + 8.0,
        528.0,
        3.0,
        1.5,
        rgba(local_rgb, 0.34 + 0.28 * pulse),
        surface_srgb,
    );
    if let Some(inst) = out.last_mut() {
        inst.flags |= 8;
    }
    // Primary bottom console rail (y = 1222..1224).
    push_rect(
        out,
        PLAY_W * 0.5,
        BORDER_BOTTOM + 1.0,
        PLAY_W,
        2.0,
        0.0,
        rgba(GOLD_80, 0.70),
        surface_srgb,
    );
    push_rect(
        out,
        PLAY_W * 0.5,
        BORDER_BOTTOM + 2.8,
        PLAY_W - 48.0,
        1.0,
        0.0,
        rgba(GOLD_98, 0.22),
        surface_srgb,
    );
    // Symmetrical lower wing accents.
    for cx in [92.0, PLAY_W - 92.0] {
        push_rect(
            out,
            cx,
            BORDER_BOTTOM + 14.0,
            116.0,
            1.5,
            0.0,
            rgba(GOLD_80, 0.30),
            surface_srgb,
        );
    }
    // Bottom center crest diamond (strictly below BORDER_BOTTOM).
    push_rotated_rect(
        out,
        PLAY_W * 0.5,
        BORDER_BOTTOM + 16.0,
        10.0,
        10.0,
        1.0,
        rgba(GOLD_80, 0.62),
        surface_srgb,
        std::f32::consts::FRAC_PI_4,
    );
    push_rotated_rect(
        out,
        PLAY_W * 0.5,
        BORDER_BOTTOM + 16.0,
        5.0,
        5.0,
        0.5,
        rgba(GOLD_98, 0.75),
        surface_srgb,
        std::f32::consts::FRAC_PI_4,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(inst: &Instance) -> (f32, f32, f32, f32) {
        let rx = inst.half[0] * inst.rotation_cos.abs() + inst.half[1] * inst.rotation_sin.abs();
        let ry = inst.half[0] * inst.rotation_sin.abs() + inst.half[1] * inst.rotation_cos.abs();
        (
            inst.center[0] - rx,
            inst.center[0] + rx,
            inst.center[1] - ry,
            inst.center[1] + ry,
        )
    }

    #[test]
    fn default_stage_frame_leaves_the_playable_interior_clear() {
        let mut out = Vec::new();
        push_default_stage_frame(
            &mut out,
            (false, true),
            OpponentVisibility::Shown,
            0.8,
            ColorSpace::Linear,
        );
        assert!(!out.is_empty());
        for inst in &out {
            let (x0, x1, y0, y1) = bounds(inst);
            let in_top_canopy = y1 <= BORDER_TOP + 0.5;
            let in_bottom_deck = y0 >= BORDER_BOTTOM - 0.5;
            assert!(
                in_top_canopy || in_bottom_deck,
                "frame quad intrudes into playfield band: ({x0}..{x1}, {y0}..{y1})"
            );
        }
    }

    #[test]
    fn outer_extension_is_empty_without_vertical_slack_and_fills_tall_margins() {
        let mut exact = Vec::new();
        push_outer_extension(
            &mut exact,
            (0.0, PLAY_H),
            (false, true),
            false,
            0.5,
            ColorSpace::Linear,
        );
        assert!(exact.is_empty());

        let mut tall = Vec::new();
        push_outer_extension(
            &mut tall,
            (-180.0, PLAY_H + 180.0),
            (false, true),
            false,
            0.5,
            ColorSpace::Linear,
        );
        assert!(tall.iter().any(|i| bounds(i).2 <= -179.0));
        assert!(tall.iter().any(|i| bounds(i).3 >= PLAY_H + 179.0));
        assert!(
            tall.iter().all(|i| {
                let (x0, x1, _, _) = bounds(i);
                x1 - x0 > PLAY_W * 0.5
            }),
            "outer extension must not draw narrow left/right side pillars"
        );
    }

    #[test]
    fn immersive_background_fills_screen_ortho_and_breathes_with_pulse() {
        let mut low = Vec::new();
        let mut high = Vec::new();
        push_immersive_background(&mut low, (false, true), 0.0, ColorSpace::Linear);
        push_immersive_background(&mut high, (false, true), 1.0, ColorSpace::Linear);
        assert!(low.len() <= 16);
        assert_eq!(low.len(), high.len());
        assert!(low
            .iter()
            .all(|i| i.proj_mode == super::super::PROJ_SCREEN_ORTHO));
        let base = &low[0];
        assert_eq!((base.center, base.half), ([0.5, 0.5], [0.5, 0.5]));
        assert_eq!(base.color, NOCTURNE_DEEP);
        let (x0, x1, y0, y1) = bounds(base);
        assert_eq!((x0, x1, y0, y1), (0.0, 1.0, 0.0, 1.0));
        // Side washes breathe with beat_pulse while the base stays fixed.
        assert!(low.iter().zip(&high).any(|(a, b)| b.color[3] > a.color[3]));
        // Axis-aligned layers span the full screen width (no vertical cutoff), while the
        // quarter-turned wings cover the full height and brighten from x=0 / x=1 inward.
        let (mut left_wings, mut right_wings) = (0, 0);
        for inst in &low[1..] {
            let (x0, x1, y0, y1) = bounds(inst);
            if inst.rotation_cos.abs() < 1e-6 {
                assert!(inst.rotation_sin.abs() > 0.99);
                assert!(y0 <= 0.0 && y1 >= 1.0, "wing spans full height: {y0}..{y1}");
                if inst.center[0] < 0.5 {
                    left_wings += 1;
                    assert!(x0.abs() < 1e-6 && x1 > x0, "left wing hugs x=0: {x0}..{x1}");
                } else {
                    right_wings += 1;
                    assert!(
                        (x1 - 1.0).abs() < 1e-6 && x1 > x0,
                        "right wing hugs x=1: {x0}..{x1}"
                    );
                }
            } else {
                assert_eq!((inst.rotation_sin, inst.rotation_cos), (0.0, 1.0));
                assert!(
                    x0 <= 0.0 && x1 >= 1.0,
                    "axis-aligned layer must span full width: {x0}..{x1}"
                );
            }
        }
        assert_eq!((left_wings, right_wings), (2, 2));
    }
}
