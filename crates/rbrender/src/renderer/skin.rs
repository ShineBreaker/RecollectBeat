//! Skin atlas data and role lookup.
//!
//! The atlas pixels remain owned by wgpu. This module owns only the validated manifest model and
//! the role-to-sprite lookup used by background and note drawing.

use std::collections::HashMap;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, Deserialize)]
pub(super) struct Sprite {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) w: u32,
    pub(super) h: u32,
}

impl Sprite {
    /// Row-major animation cells within one packed atlas sprite.
    pub(super) fn cell(&self, index: u32, columns: u32, rows: u32) -> Option<Self> {
        let w = self.w / columns;
        let h = self.h / rows;
        (w > 0 && h > 0 && index / columns < rows).then(|| Self {
            x: self.x + (index % columns) * w,
            y: self.y + (index / columns) * h,
            w,
            h,
        })
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct AtlasSize {
    pub(super) width: u32,
    pub(super) height: u32,
}

#[derive(Debug, Deserialize)]
pub(super) struct SkinManifest {
    pub(super) atlas: AtlasSize,
    pub(super) sprites: HashMap<String, Sprite>,
    #[serde(default)]
    pub(super) roles: HashMap<String, String>,
}

pub(super) struct Skin {
    pub(super) sprites: HashMap<String, Sprite>,
    pub(super) roles: HashMap<String, String>,
    pub(super) has_counter_row: bool,
    pub(super) score_panel: super::score::ScorePanel,
    pub(super) atlas_w: u32,
    pub(super) atlas_h: u32,
}

impl Skin {
    #[cfg(test)]
    pub(super) fn builtin() -> Self {
        let manifest: SkinManifest =
            serde_json::from_str(include_str!("../../../../assets/skin/atlas.json")).unwrap();
        Self {
            sprites: manifest.sprites,
            roles: manifest.roles,
            atlas_w: manifest.atlas.width,
            atlas_h: manifest.atlas.height,
            has_counter_row: false,
            score_panel: Default::default(),
        }
    }

    pub(super) fn role(&self, role: &str) -> Option<&Sprite> {
        self.roles
            .get(role)
            .and_then(|name| self.sprites.get(name.as_str()))
    }

    pub(super) fn role_or(&self, role: &str, fallback_name: &str) -> Option<&Sprite> {
        self.role(role).or_else(|| self.sprites.get(fallback_name))
    }
}
