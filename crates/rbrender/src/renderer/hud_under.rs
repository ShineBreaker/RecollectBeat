//! Screen-space HUD quads drawn beneath gameplay notes.
//!
//! Two entry kinds share one ordered array. Texture snapshots (`id` + normalized rect) draw an
//! uploaded bitmap; native widgets (`widget` + normalized rect + optional `style`/`props`) are
//! expanded by [`super::hud_native`] from the live `HudFrame`, so the frequent HUD components
//! upload nothing during play. Both kinds share the same rectangle, draw order, rotation and
//! alpha fields.

use serde::Deserialize;

use super::{Instance, PROJ_SCREEN_ORTHO};

/// Maximum number of behind-notes HUD quads accepted from the player layout.
const MAX_HUD_UNDER_QUADS: usize = 256;

/// Reserved texture id whose span binds the default skin atlas binding (shapes and skin sprites).
pub(super) const HUD_ATLAS_ID: u32 = 0;

fn default_alpha() -> f32 {
    1.0
}

/// One normalized screen-space quad supplied by the Android host.
///
/// `x`/`y` are the top-left corner of the unrotated rectangle in `0..1` screen coordinates
/// (origin top-left, x right, y down). `w`/`h` are fractions of the screen width/height,
/// `angle` rotates clockwise in degrees around the center, and `alpha` scales the whole bitmap.
/// `id` addresses a texture uploaded with [`super::Renderer::set_hud_under_image`].
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub(super) struct HudUnderQuad {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub angle: f32,
    #[serde(default = "default_alpha")]
    pub alpha: f32,
}

impl HudUnderQuad {
    fn sanitized(mut self) -> Option<Self> {
        let finite = self.x.is_finite()
            && self.y.is_finite()
            && self.w.is_finite()
            && self.h.is_finite()
            && self.angle.is_finite()
            && self.alpha.is_finite();
        if !finite || self.w <= 0.0 || self.h <= 0.0 || self.id > i32::MAX as u32 {
            return None;
        }
        self.alpha = self.alpha.clamp(0.0, 1.0);
        Some(self)
    }
}

/// The twelve frequent gameplay HUD components drawn natively from `HudFrame`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HudWidget {
    Score,
    RivalScore,
    Combo,
    RivalCombo,
    ClearLifeGauge,
    JustReflecGauge,
    RivalJrGauge,
    JudgeCounts,
    AccuracyRank,
    SongProgress,
    TimingErrorBar,
    TimingText,
}

impl HudWidget {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "score" => Self::Score,
            "rival_score" => Self::RivalScore,
            "combo" => Self::Combo,
            "rival_combo" => Self::RivalCombo,
            "clear_life_gauge" => Self::ClearLifeGauge,
            "just_reflec_gauge" => Self::JustReflecGauge,
            "rival_jr_gauge" => Self::RivalJrGauge,
            "judge_counts" => Self::JudgeCounts,
            "accuracy_rank" => Self::AccuracyRank,
            "song_progress" => Self::SongProgress,
            "timing_error_bar" => Self::TimingErrorBar,
            "timing_text" => Self::TimingText,
            _ => return None,
        })
    }
}

/// Skin-driven drawing style of one native widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HudStyle {
    /// `arcade_bitmap` / `arcade_afp`: prefer the skin's HUD glyph roles.
    Arcade,
    /// `minimal`: values only, no labels.
    Minimal,
    /// Everything else (`modern_glass`, unknown): labels plus the built-in font.
    Modern,
}

impl HudStyle {
    fn parse(name: Option<&str>) -> Self {
        match name {
            Some("arcade_bitmap") | Some("arcade_afp") => Self::Arcade,
            Some("minimal") => Self::Minimal,
            _ => Self::Modern,
        }
    }

    pub(super) fn is_arcade(self) -> bool {
        self == Self::Arcade
    }

    pub(super) fn is_minimal(self) -> bool {
        self == Self::Minimal
    }
}

/// Optional per-widget presentation parameters mirrored from the Compose props.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct HudProps {
    #[serde(default)]
    pub red: Option<bool>,
    #[serde(default)]
    pub vertical: Option<bool>,
    #[serde(default)]
    pub show_rank: Option<bool>,
    #[serde(default)]
    pub show_accuracy: Option<bool>,
    #[serde(default)]
    pub show_bar: Option<bool>,
    #[serde(default)]
    pub shape: Option<String>,
    #[serde(default)]
    pub range_ms: Option<i32>,
    #[serde(default)]
    pub show_ur: Option<bool>,
    /// 界面语言代码（`zh` / `en` / `ja`），决定内置点阵字体的本地化标签。
    #[serde(default)]
    pub locale: Option<String>,
}

/// One natively drawn behind-notes widget.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct HudNativeWidget {
    pub widget: HudWidget,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub angle: f32,
    pub alpha: f32,
    pub style: HudStyle,
    pub props: HudProps,
}

impl HudNativeWidget {
    fn sanitized(mut self) -> Option<Self> {
        let finite = self.x.is_finite()
            && self.y.is_finite()
            && self.w.is_finite()
            && self.h.is_finite()
            && self.angle.is_finite()
            && self.alpha.is_finite();
        if !finite || self.w <= 0.0 || self.h <= 0.0 {
            return None;
        }
        self.alpha = self.alpha.clamp(0.0, 1.0);
        Some(self)
    }
}

/// One draw-ordered entry of the behind-notes layer.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum HudUnderEntry {
    Texture(HudUnderQuad),
    Widget(HudNativeWidget),
}

pub(super) struct HudUnderTexture {
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
}

/// Parses the JSON array sent by `nativeSetHudUnderQuads`. Entries carry either `"id"` (uploaded
/// snapshot) or `"widget"` (native component). Any invalid entry rejects the whole document so a
/// broken layout update keeps the previous list instead of partially hiding the HUD.
pub(super) fn parse_hud_under_quads(json: &str) -> Result<Vec<HudUnderEntry>, String> {
    let raw: Vec<serde_json::Value> =
        serde_json::from_str(json).map_err(|error| format!("invalid hud under quads: {error}"))?;
    if raw.len() > MAX_HUD_UNDER_QUADS {
        return Err(format!(
            "too many hud under quads: {} > {MAX_HUD_UNDER_QUADS}",
            raw.len()
        ));
    }
    let mut entries = Vec::with_capacity(raw.len());
    for value in raw {
        let entry = if value.get("widget").is_some() {
            parse_widget(value)?
        } else {
            let quad: HudUnderQuad = serde_json::from_value(value)
                .map_err(|error| format!("invalid hud under quad: {error}"))?;
            quad.sanitized()
                .map(HudUnderEntry::Texture)
                .ok_or_else(|| "invalid hud under quad geometry".to_owned())?
        };
        entries.push(entry);
    }
    Ok(entries)
}

fn parse_widget(value: serde_json::Value) -> Result<HudUnderEntry, String> {
    let name = value
        .get("widget")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "hud widget entry needs a string name".to_owned())?;
    let widget = HudWidget::parse(name).ok_or_else(|| format!("unknown hud widget {name:?}"))?;
    let number = |key: &str, default: f32| -> f32 {
        value
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .map_or(default, |v| v as f32)
    };
    let style = HudStyle::parse(value.get("style").and_then(serde_json::Value::as_str));
    let props = match value.get("props") {
        Some(props) => serde_json::from_value::<HudProps>(props.clone())
            .map_err(|error| format!("invalid hud widget props: {error}"))?,
        None => HudProps::default(),
    };
    let widget = HudNativeWidget {
        widget,
        x: number("x", f32::NAN),
        y: number("y", f32::NAN),
        w: number("w", f32::NAN),
        h: number("h", 0.0),
        angle: number("angle", 0.0),
        alpha: number("alpha", 1.0),
        style,
        props,
    };
    widget
        .sanitized()
        .map(HudUnderEntry::Widget)
        .ok_or_else(|| "invalid hud widget geometry".to_owned())
}

/// Emits textured screen-orthographic instances in draw order with the resting x position.
///
/// Ordinary instances have `animation_id == 0`; their ignored `animation_tick` carries the HUD
/// texture id so the renderer can bind the matching texture when it splits the draw range.
#[cfg(test)]
pub(super) fn push_hud_under(out: &mut Vec<Instance>, quads: &[HudUnderQuad]) {
    for quad in quads {
        push_quad_shifted(out, quad, 0.0);
    }
}

/// Same as [`push_hud_under`] for one quad, shifted by the normalized HUD shake offset.
pub(super) fn push_quad_shifted(out: &mut Vec<Instance>, quad: &HudUnderQuad, dx: f32) {
    let angle = quad.angle.to_radians();
    let (sin, cos) = angle.sin_cos();
    out.push(Instance {
        center: [quad.x + quad.w * 0.5 + dx, quad.y + quad.h * 0.5],
        half: [quad.w * 0.5, quad.h * 0.5],
        color: [1.0, 1.0, 1.0, quad.alpha],
        radius: 0.0,
        uv_min: [0.0, 0.0],
        uv_max: [1.0, 1.0],
        flags: 1,
        rotation_sin: sin,
        rotation_cos: cos,
        perspective: [0.0, 0.0],
        animation_id: 0,
        animation_tick: quad.id as i32,
        proj_mode: PROJ_SCREEN_ORTHO,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textures(entries: Vec<HudUnderEntry>) -> Vec<HudUnderQuad> {
        entries
            .into_iter()
            .map(|entry| match entry {
                HudUnderEntry::Texture(quad) => quad,
                other => panic!("expected a texture entry, got {other:?}"),
            })
            .collect()
    }

    #[test]
    fn quad_json_parses_normalized_coordinates_and_rejects_invalid_geometry() {
        let quads = textures(
            parse_hud_under_quads(
                r#"[{"id":7,"x":0.1,"y":0.2,"w":0.3,"h":0.1,"angle":90,"alpha":0.5}]"#,
            )
            .expect("valid quad"),
        );
        assert_eq!(
            quads,
            [HudUnderQuad {
                id: 7,
                x: 0.1,
                y: 0.2,
                w: 0.3,
                h: 0.1,
                angle: 90.0,
                alpha: 0.5,
            }]
        );
        let defaults = textures(
            parse_hud_under_quads(r#"[{"id":1,"x":0,"y":0,"w":1,"h":1}]"#)
                .expect("defaults angle and alpha"),
        );
        assert_eq!((defaults[0].angle, defaults[0].alpha), (0.0, 1.0));
        assert!(parse_hud_under_quads("not json").is_err());
        assert!(parse_hud_under_quads(r#"[{"id":1,"x":0,"y":0,"w":0,"h":1}]"#).is_err());
        assert!(parse_hud_under_quads(r#"[{"id":1,"x":0,"y":0,"w":1,"h":1,"angle":0}]"#).is_ok());
        let clamped = textures(
            parse_hud_under_quads(r#"[{"id":1,"x":0,"y":0,"w":1,"h":1,"alpha":2.0}]"#)
                .expect("alpha is clamped"),
        );
        assert_eq!(clamped[0].alpha, 1.0);
    }

    #[test]
    fn native_widget_entries_parse_alongside_texture_entries_in_order() {
        let entries = parse_hud_under_quads(
            r#"[
                {"widget":"score","x":0.1,"y":0.2,"w":0.3,"h":0.1,"angle":15,"alpha":0.8,
                 "style":"arcade_bitmap","props":{"red":false}},
                {"id":4,"x":0.5,"y":0.5,"w":0.2,"h":0.2},
                {"widget":"judge_counts","x":0.0,"y":0.0,"w":0.2,"h":0.2,
                 "props":{"vertical":true}},
                {"widget":"song_progress","x":0.0,"y":0.9,"w":0.5,"h":0.02,
                 "props":{"shape":"ring"}}
            ]"#,
        )
        .expect("mixed entries");
        assert_eq!(entries.len(), 4);
        match &entries[0] {
            HudUnderEntry::Widget(widget) => {
                assert_eq!(widget.widget, HudWidget::Score);
                assert_eq!(widget.style, HudStyle::Arcade);
                assert_eq!(widget.angle, 15.0);
                assert_eq!(widget.alpha, 0.8);
                assert_eq!(widget.props.red, Some(false));
            }
            other => panic!("expected a widget entry, got {other:?}"),
        }
        match &entries[1] {
            HudUnderEntry::Texture(quad) => assert_eq!(quad.id, 4),
            other => panic!("expected a texture entry, got {other:?}"),
        }
        match &entries[2] {
            HudUnderEntry::Widget(widget) => assert_eq!(widget.props.vertical, Some(true)),
            other => panic!("expected a widget entry, got {other:?}"),
        }
        match &entries[3] {
            HudUnderEntry::Widget(widget) => {
                assert_eq!(widget.props.shape.as_deref(), Some("ring"));
            }
            other => panic!("expected a widget entry, got {other:?}"),
        }
    }

    #[test]
    fn unknown_or_malformed_widget_entries_reject_the_whole_document() {
        assert!(
            parse_hud_under_quads(r#"[{"widget":"combo_nope","x":0,"y":0,"w":1,"h":1}]"#).is_err()
        );
        assert!(parse_hud_under_quads(r#"[{"widget":"score","x":0,"y":0,"w":0,"h":1}]"#).is_err());
        assert!(parse_hud_under_quads(r#"[{"widget":7,"x":0,"y":0,"w":1,"h":1}]"#).is_err());
        assert!(
            parse_hud_under_quads(
                r#"[{"widget":"score","x":0,"y":0,"w":1,"h":1,"props":{"vertical":1}}]"#
            )
            .is_err(),
            "props with a wrong type are rejected"
        );
    }

    #[test]
    fn pushed_quad_is_centered_and_screen_orthographic() {
        let mut out = Vec::new();
        push_hud_under(
            &mut out,
            &[HudUnderQuad {
                id: 9,
                x: 0.1,
                y: 0.2,
                w: 0.4,
                h: 0.2,
                angle: 90.0,
                alpha: 0.5,
            }],
        );
        let quad = out[0];
        assert_eq!(quad.center, [0.3, 0.3]);
        assert_eq!(quad.half, [0.2, 0.1]);
        assert_eq!(quad.color, [1.0, 1.0, 1.0, 0.5]);
        assert_eq!(quad.uv_min, [0.0, 0.0]);
        assert_eq!(quad.uv_max, [1.0, 1.0]);
        assert_eq!(quad.flags, 1);
        assert_eq!(quad.proj_mode, PROJ_SCREEN_ORTHO);
        assert_eq!(quad.animation_id, 0);
        assert_eq!(quad.animation_tick, 9);
        assert!((quad.rotation_sin - 1.0).abs() < 1e-6);
        assert!(quad.rotation_cos.abs() < 1e-6);
    }

    #[test]
    fn shifted_quad_moves_only_on_x() {
        let mut out = Vec::new();
        push_quad_shifted(
            &mut out,
            &HudUnderQuad {
                id: 2,
                x: 0.25,
                y: 0.5,
                w: 0.1,
                h: 0.1,
                angle: 0.0,
                alpha: 1.0,
            },
            0.02,
        );
        assert!((out[0].center[0] - 0.32).abs() < 1e-6);
        assert_eq!(out[0].center[1], 0.55);
    }
}
