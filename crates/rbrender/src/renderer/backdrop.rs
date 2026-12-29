//! Image backdrops are dynamic; the static background cache remains the source
//! of the original runway and lane decoration, not of transition state.
use super::primitives::push_bound_sprite_rotated;
use super::style::{component, number};
use super::{ColorSpace, Instance, Skin, CLAMP_SPRITE_EDGES};
use rbviewer_core::layout::{PLAY_H, PLAY_W};

pub(super) fn panel_opacity(skin: Option<&Skin>, fallback: Option<f32>) -> Option<f32> {
    number(&component(skin, "stage.panel")["params"]["panel_opacity"])
        .or(fallback)
        .map(|a| a.clamp(0., 1.))
}

/// The cover is a full-screen layer. A preset can still paint its chosen playfield over it.
/// Preserve the pre-Studio behavior when the renderer is driven by the old numeric picker.
pub(super) fn field_visible(cover_draw: bool, selection: &serde_json::Value) -> bool {
    !cover_draw
        || selection
            .get("pack")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|id| id != "builtin")
}

/// Returns false when no image can replace the cached panel.
pub(super) fn draw(
    out: &mut Vec<Instance>,
    skin: &Skin,
    change: Option<i32>,
    brightness: f32,
    opacity: f32,
    cached: &[Instance],
    srgb: ColorSpace,
) -> bool {
    let c = skin.style.component("stage.backdrop");
    let spec = &c["backdrop"];
    if spec["engine"] != "layered_image" {
        return false;
    }
    let Some(normal) = skin.bound("bg_playfield") else {
        return false;
    };
    let params = &c["params"];
    let fade = number(&params["transition_frames"])
        .or_else(|| number(&spec["transition_frames"]))
        .unwrap_or_default();
    let progress = change.map_or(0., |age| {
        if fade > 0. {
            (age as f32 / fade).clamp(0., 1.)
        } else {
            1.
        }
    });
    let clear = skin.bound("bg_playfield_clear");
    let brightness = (brightness * number(&params["brightness"]).unwrap_or(1.)).clamp(0., 1.);
    let hide = params["hide_procedural_decor"]
        .as_bool()
        .or_else(|| spec["hide_procedural_decor"].as_bool())
        .unwrap_or(false);
    if !hide {
        out.extend(cached.first().copied());
    }
    let mut draw = |mut b: super::BoundSprite, key: &str, alpha: f32, add: bool| {
        let layer = &spec[key];
        let alpha = alpha * opacity * number(&layer["alpha"]).unwrap_or(1.).clamp(0., 1.);
        if alpha <= 0. {
            return;
        }
        let [w, h] = match spec["fit"].as_str() {
            Some("stretch" | "field") => [PLAY_W, PLAY_H],
            Some(fit @ ("cover" | "contain")) => {
                let (x, y) = (PLAY_W / b.logical_w, PLAY_H / b.logical_h);
                let scale = if fit == "cover" { x.max(y) } else { x.min(y) };
                [b.logical_w * scale, b.logical_h * scale]
            }
            _ => [b.logical_w, b.logical_h],
        };
        if let Some(blend) = layer["blend"].as_str() {
            b.additive = Some(blend == "add");
        }
        push_bound_sprite_rotated(
            out,
            PLAY_W * 0.5,
            PLAY_H * 0.5,
            w,
            h,
            &b,
            [brightness, brightness, brightness, alpha],
            srgb,
            0.,
            add,
        );
        if let Some(quad) = out.last_mut() {
            quad.flags |= CLAMP_SPRITE_EDGES;
            quad.proj_mode = cached.first().map_or(0, |p| p.proj_mode);
        }
    };
    if progress < 1. || clear.is_none() {
        // Source-over already attenuates the normal image. Compensate when
        // the panel itself is translucent so the total alpha stays constant.
        let weight = if clear.is_some() {
            let top =
                progress * opacity * number(&spec["clear"]["alpha"]).unwrap_or(1.).clamp(0., 1.);
            (1. - progress) / (1. - top).max(f32::EPSILON)
        } else {
            1.
        };
        draw(normal, "normal", weight, false);
    }
    if progress > 0. {
        if let Some(clear) = clear {
            draw(clear, "clear", progress, false);
        }
        if let Some(overlay) = skin.bound("bg_clear_eff") {
            draw(overlay, "clear_overlay", progress, true);
        }
    }
    if !hide {
        out.extend_from_slice(cached.get(1..).unwrap_or_default());
    }
    true
}
