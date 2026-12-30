//! Screen-space HUD snapshot quads drawn beneath gameplay notes.

use serde::Deserialize;

use super::{Instance, PROJ_SCREEN_ORTHO};

/// Maximum number of behind-notes HUD quads accepted from the player layout.
const MAX_HUD_UNDER_QUADS: usize = 256;

fn default_alpha() -> f32 {
    1.0
}

/// One normalized screen-space quad supplied by the Android host.
///
/// `x`/`y` are the top-left corner of the unrotated rectangle in `0..1` screen coordinates
/// (origin top-left, x right, y down). `w`/`h` are fractions of the screen width/height,
/// `angle` rotates clockwise in degrees around the center, and `alpha` scales the whole
/// bitmap. `id` addresses a texture uploaded with [`super::Renderer::set_hud_under_image`].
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

pub(super) struct HudUnderTexture {
    pub _texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
}

/// Parses the JSON array sent by `nativeSetHudUnderQuads`. Any invalid entry rejects the whole
/// document so a broken layout update keeps the previous quads instead of partially hiding them.
pub(super) fn parse_hud_under_quads(json: &str) -> Result<Vec<HudUnderQuad>, String> {
    let raw: Vec<HudUnderQuad> =
        serde_json::from_str(json).map_err(|error| format!("invalid hud under quads: {error}"))?;
    if raw.len() > MAX_HUD_UNDER_QUADS {
        return Err(format!(
            "too many hud under quads: {} > {MAX_HUD_UNDER_QUADS}",
            raw.len()
        ));
    }
    raw.into_iter()
        .map(HudUnderQuad::sanitized)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "invalid hud under quad geometry".to_owned())
}

/// Emits textured screen-orthographic instances in draw order. Ordinary instances have
/// `animation_id == 0`; their ignored `animation_tick` carries the HUD texture id so the
/// renderer can bind the matching texture when it splits the draw range.
pub(super) fn push_hud_under(out: &mut Vec<Instance>, quads: &[HudUnderQuad]) {
    for quad in quads {
        let angle = quad.angle.to_radians();
        let (sin, cos) = angle.sin_cos();
        out.push(Instance {
            center: [quad.x + quad.w * 0.5, quad.y + quad.h * 0.5],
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quad_json_parses_normalized_coordinates_and_rejects_invalid_geometry() {
        let quads = parse_hud_under_quads(
            r#"[{"id":7,"x":0.1,"y":0.2,"w":0.3,"h":0.1,"angle":90,"alpha":0.5}]"#,
        )
        .expect("valid quad");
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
        let defaults = parse_hud_under_quads(r#"[{"id":1,"x":0,"y":0,"w":1,"h":1}]"#)
            .expect("defaults angle and alpha");
        assert_eq!((defaults[0].angle, defaults[0].alpha), (0.0, 1.0));
        assert!(parse_hud_under_quads("not json").is_err());
        assert!(parse_hud_under_quads(r#"[{"id":1,"x":0,"y":0,"w":0,"h":1}]"#).is_err());
        assert!(parse_hud_under_quads(r#"[{"id":1,"x":0,"y":0,"w":1,"h":1,"angle":0}]"#).is_ok());
        assert!(
            parse_hud_under_quads(r#"[{"id":1,"x":0,"y":0,"w":1,"h":1,"alpha":2.0}]"#)
                .expect("alpha is clamped")[0]
                .alpha
                == 1.0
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
}
