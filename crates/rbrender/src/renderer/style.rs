//! Resolve v2 metadata once at atlas installation. A missing `components` table
//! means a v1 atlas; an empty table means Studio explicitly selected defaults.
use super::spritesheet_fx::Sheet;
use super::{BoundSprite, Skin, PROJ_PLANAR, PROJ_SCREEN_ORTHO, PROJ_UPRIGHT, PROJ_UPRIGHT_TEXT};
use crate::animation::{Role, BINDINGS};
use rustc_hash::FxHashMap;
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(super) struct Metrics {
    pub logical_size: Option<[f32; 2]>,
    pub dpi_scale: Option<f32>,
    pub anchor: Option<[f32; 2]>,
    #[serde(rename = "blend", deserialize_with = "blend")]
    pub additive: Option<bool>,
    #[serde(rename = "filter", deserialize_with = "filter")]
    pub nearest: Option<bool>,
}

fn blend<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    Ok(match Option::<String>::deserialize(d)?.as_deref() {
        Some("add") => Some(true),
        Some("alpha") => Some(false),
        _ => None,
    })
}
fn filter<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    Ok(match Option::<String>::deserialize(d)?.as_deref() {
        Some("nearest") => Some(true),
        Some("linear") => Some(false),
        _ => None,
    })
}

pub(super) fn number(value: &Value) -> Option<f32> {
    value.as_f64().map(|n| n as f32).filter(|n| n.is_finite())
}

/// RGB channels in 0..1, or a six-digit hexadecimal sRGB colour.
pub(super) fn rgb(value: &Value) -> Option<[f32; 3]> {
    if let Some(s) = value.as_str() {
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() != 6 {
            return None;
        }
        let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
        return Some([r, g, b].map(|c| f32::from(c) / 255.));
    }
    let v = value.as_array()?;
    Some([number(v.first()?)?, number(v.get(1)?)?, number(v.get(2)?)?].map(|x| x.clamp(0., 1.)))
}

pub(super) fn projection(value: &Value) -> Option<u32> {
    Some(match value.as_str()? {
        "upright" => PROJ_UPRIGHT,
        "upright_text" => PROJ_UPRIGHT_TEXT,
        "planar" => PROJ_PLANAR,
        "screen" | "screen_ortho" => PROJ_SCREEN_ORTHO,
        _ => return None,
    })
}

pub(super) fn default_projection(role: Role) -> u32 {
    use Role::*;
    match role {
        Hit | HitAlternate | SlideHit | SlideHitAlternate | Keep | HoldLoop | WallRed
        | WallBlue | Damage => PROJ_UPRIGHT,
        JudgeJust | JudgeGreat | JudgeGood | JudgeMiss | JudgeKeep | Ready | FullComboYou
        | FullComboRival | ExcellentYou | ExcellentRival => PROJ_UPRIGHT_TEXT,
        Danger | DangerEff | FailedShutter | FinishBlack => PROJ_SCREEN_ORTHO,
        _ => PROJ_PLANAR,
    }
}

#[derive(Default)]
pub(super) struct Studio {
    metrics: FxHashMap<String, Metrics>,
    components: Option<Value>,
    sprite_slots: FxHashMap<String, String>,
    movies: FxHashMap<u32, u32>,
    sheets: FxHashMap<String, [Option<Sheet>; 2]>,
}

impl Studio {
    pub fn new(metrics: FxHashMap<String, Metrics>, components: Option<Value>) -> Self {
        let mut style = Self {
            metrics,
            components,
            ..Self::default()
        };
        let Some(slots) = style.components.as_ref() else {
            return style;
        };
        for &(role, _, _) in BINDINGS {
            let component = &slots[role.slot()];
            let effect = &component["effect"];
            if matches!(
                effect["engine"].as_str(),
                Some("none" | "builtin" | "spritesheet")
            ) || matches!(
                component["backdrop"]["engine"].as_str(),
                Some("layered_image" | "builtin")
            ) {
                continue;
            }
            let binding = &component["animations"][format!("{role:?}")];
            let legacy = component["legacy_archive"].as_str().is_some_and(|archive| {
                Role::legacy_bindings(archive)
                    .iter()
                    .any(|&(r, _)| r == role)
            });
            let primary = matches!(
                role,
                Role::Hit
                    | Role::Keep
                    | Role::SlideHit
                    | Role::Damage
                    | Role::ReflecFlight
                    | Role::JudgeJust
                    | Role::Ready
                    | Role::Frame1
                    | Role::Background
                    | Role::TopRingGlow
                    | Role::TopAssistBeam
            );
            if legacy || binding.is_object() || (primary && effect["engine"] == "afp") {
                let mode = projection(&component["params"]["proj_mode"])
                    .or_else(|| projection(&binding["proj_mode"]))
                    .or_else(|| projection(&effect["proj_mode"]))
                    .unwrap_or_else(|| default_projection(role));
                style.movies.insert(role as u32, mode);
            }
        }
        if let Some(slots) = slots.as_object() {
            for (slot, component) in slots {
                if let Some(sprites) = component["sprites"]
                    .as_object()
                    .filter(|_| component["params"].is_object())
                {
                    for key in sprites.keys() {
                        style.sprite_slots.insert(key.clone(), slot.clone());
                    }
                }
                if component["effect"]["engine"] == "spritesheet" {
                    style.sheets.insert(
                        slot.clone(),
                        std::array::from_fn(|i| Sheet::parse(slot, component, i == 1)),
                    );
                }
            }
        }
        style
    }

    pub fn component(&self, slot: &str) -> &Value {
        self.components.as_ref().map_or(&Value::Null, |v| &v[slot])
    }

    pub fn movie(&self, role: Role) -> Option<u32> {
        if self.components.is_none() {
            Some(default_projection(role))
        } else {
            self.movies.get(&(role as u32)).copied()
        }
    }

    pub fn selected_style(&self, role: Role, legacy: u32) -> u32 {
        if self.components.is_none() {
            return legacy;
        }
        let available = |r| self.movie(r).is_some();
        match role {
            Role::Frame1 => Role::STAGE_FRAMES
                .iter()
                .position(|&r| available(r))
                .map(|n| n as u32)
                .unwrap_or_else(|| {
                    if available(Role::FrameDown) {
                        0
                    } else {
                        u32::MAX
                    }
                }),
            Role::Background => [
                [Role::Background, Role::BackgroundClear],
                [Role::Background2, Role::Background2Clear],
                [Role::Background3, Role::Background3Clear],
            ]
            .iter()
            .position(|pair| pair.iter().any(|&r| available(r)))
            .map_or(u32::MAX, |n| n as u32),
            _ => legacy,
        }
    }

    pub fn sheet(&self, slot: &str, upper: bool) -> Option<&Sheet> {
        self.sheets.get(slot)?[usize::from(upper)].as_ref()
    }

    pub fn apply(&self, mut bound: BoundSprite, name: &str, alias: Option<&str>) -> BoundSprite {
        let mut m = self
            .metrics
            .get(name)
            .or_else(|| alias.and_then(|key| self.metrics.get(key)))
            .copied()
            .unwrap_or_default();
        let mut scale = 1.0;
        let mut width = 1.0;
        let mut height = 1.0;
        if let Some(slot) = self
            .sprite_slots
            .get(name)
            .or_else(|| alias.and_then(|key| self.sprite_slots.get(key)))
        {
            let params = &self.component(slot)["params"];
            if slot.starts_with("note.") || slot.starts_with("stage.") {
                scale = number(&params["scale"]).unwrap_or(1.0).clamp(0.01, 20.0);
            }
            if let Some(dpi) = number(&params["dpi_override"]) {
                m.dpi_scale = Some(dpi);
                m.logical_size = None;
            }
            if name.contains("body") {
                width = number(&params["body_width_scale"])
                    .or_else(|| number(&params["width_scale"]))
                    .unwrap_or(1.0)
                    .clamp(0.01, 20.0);
                if let Some(blend) = params["body_blend"].as_str() {
                    m.additive = Some(blend == "add");
                }
            }
            if slot == "stage.judge_line" {
                height = number(&params["line_height_scale"])
                    .unwrap_or(1.0)
                    .clamp(0.01, 20.0);
            }
            if let Some(filter) = params["filter"].as_str() {
                m.nearest = Some(filter == "nearest");
            }
        }
        let dpi = m.dpi_scale.unwrap_or(1.0).clamp(0.01, 1024.0);
        let [w, h] = m
            .logical_size
            .unwrap_or([bound.logical_w / dpi, bound.logical_h / dpi]);
        bound.logical_w = w * scale * width;
        bound.logical_h = h * scale * height;
        bound.sized = m.logical_size.is_some() || m.dpi_scale.is_some() || scale != 1.0;
        bound.anchor = m.anchor.unwrap_or([0.5; 2]);
        bound.additive = m.additive;
        bound.nearest = m.nearest;
        bound
    }
}

pub(super) fn component<'a>(skin: Option<&'a Skin>, slot: &str) -> &'a Value {
    skin.map_or(&Value::Null, |s| s.style.component(slot))
}

pub(super) fn disabled(skin: Option<&Skin>, slot: &str) -> bool {
    component(skin, slot)["effect"]["engine"] == "none"
}

#[cfg(test)]
mod tests;
