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
    pub(super) atlas_w: u32,
    pub(super) atlas_h: u32,
    pub(super) enabled: bool,
}

impl Skin {
    pub(super) fn role(&self, role: &str) -> Option<&Sprite> {
        self.roles
            .get(role)
            .and_then(|name| self.sprites.get(name.as_str()))
    }

    pub(super) fn role_or(&self, role: &str, fallback_name: &str) -> Option<&Sprite> {
        self.role(role).or_else(|| self.sprites.get(fallback_name))
    }
}
