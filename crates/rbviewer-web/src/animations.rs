//! Staging for one skin import. All CPU assets are dropped once the GPU upload completes.
use super::app::js_error;
use rbrender::animation::{
    compile_archive, compile_archive_with_bindings, Animation, AnimationAsset, AnimationAssets,
    AnimationImage, HudSwing, Role,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

pub(crate) struct Swings([HudSwing; 3]);

impl Default for Swings {
    fn default() -> Self {
        Self([
            HudSwing::builtin(),
            HudSwing::builtin_hard(),
            HudSwing::builtin_hard_bar(),
        ])
    }
}

impl Swings {
    pub fn sample(&self, frame: rbviewer_core::hud::HudFrame) -> rbviewer_core::hud::HudFrame {
        let delta = |index: usize| {
            let curve = &self.0[index];
            curve.at(frame.bigbang_hit_age()) - curve.at(-1)
        };
        let body = delta(usize::from(frame.is_hard()));
        frame.with_shake(body, if frame.is_hard() { delta(2) } else { body })
    }
}

#[derive(serde::Deserialize)]
struct Selection {
    slots: Vec<String>,
    roles: BTreeMap<String, String>,
    #[serde(default)]
    optional: BTreeSet<String>,
}

#[derive(Default)]
pub(crate) struct Import {
    pub swings: Swings,
    pub card_touch: Option<rbrender::animation::CardTouch>,
    pub card_pitch: Option<[f32; 2]>,
    pending: Vec<(Role, Animation)>,
    images: BTreeMap<String, Arc<AnimationImage>>,
    assets: AnimationAssets,
}
impl Import {
    pub fn archive(
        &mut self,
        archive: &str,
        json: &str,
        selection: Option<&str>,
    ) -> Result<String, JsValue> {
        let compiled = if let Some(text) = selection {
            let selection: Selection =
                serde_json::from_str(text).map_err(|e| js_error(e.to_string()))?;
            let mut bindings = Role::legacy_bindings(archive);
            bindings.retain(|(role, _)| selection.slots.iter().any(|slot| slot == role.slot()));
            for (name, scene) in &selection.roles {
                let role =
                    Role::named(name).ok_or_else(|| js_error(format!("unknown role: {name}")))?;
                bindings.retain(|(r, _)| *r != role);
                bindings.push((role, scene));
            }
            let result =
                compile_archive_with_bindings(json, archive, &bindings).map_err(js_error)?;
            for name in selection
                .roles
                .keys()
                .filter(|name| !selection.optional.contains(*name))
            {
                if !result
                    .clips
                    .iter()
                    .any(|(r, _)| Some(*r) == Role::named(name))
                {
                    return Err(js_error(format!("missing scene for {name}")));
                }
            }
            result
        } else {
            compile_archive(json, archive).map_err(js_error)?
        };
        if archive == "music" {
            self.card_touch = compiled.card_touch;
            self.card_pitch = compiled.card_pitch;
        }
        if let Some(curve) = compiled.hud_swing {
            self.swings.0[0] = curve;
        }
        if let Some(curve) = compiled.hard_hud_swing {
            self.swings.0[1] = curve;
        }
        if let Some(curve) = compiled.hard_bar_swing {
            self.swings.0[2] = curve;
        }
        self.pending = compiled.clips;
        self.images.clear();
        let textures: BTreeSet<_> = self
            .pending
            .iter()
            .flat_map(|(_, clip)| &clip.textures)
            .collect();
        serde_json::to_string(&textures).map_err(|error| js_error(error.to_string()))
    }
    pub fn image(
        &mut self,
        name: String,
        width: u32,
        height: u32,
        bytes: Vec<u8>,
    ) -> Result<(), JsValue> {
        if width == 0
            || height == 0
            || (width as u64) * (height as u64) != bytes.len() as u64 / 4
            || !bytes.len().is_multiple_of(4)
        {
            return Err(js_error("invalid animation texture dimensions"));
        }
        self.images.insert(
            name,
            Arc::new(AnimationImage {
                width,
                height,
                pixels: bytes,
            }),
        );
        Ok(())
    }
    pub fn gauges(&self) -> Result<String, JsValue> {
        let gauges: BTreeMap<_, _> = self
            .pending
            .iter()
            .filter(|(role, _)| role.slot() == "hud.style")
            .map(|(role, clip)| (format!("{role:?}"), &clip.textures))
            .collect();
        serde_json::to_string(&gauges).map_err(|e| js_error(e.to_string()))
    }

    /// Pre-bake gauge frames once, not every RAF. The header indexes 22-float triangles.
    pub fn bake_gauge(&self, name: &str) -> Result<Vec<f32>, JsValue> {
        let (_, clip) = self
            .pending
            .iter()
            .find(|(role, _)| Some(*role) == Role::named(name) && role.slot() == "hud.style")
            .ok_or_else(|| js_error("unknown gauge"))?;
        let frames = clip.frame_count();
        if !(1..=4096).contains(&frames) {
            return Err(js_error("invalid gauge length"));
        }
        let mut data = vec![0.; frames + 1];
        const LIMIT: usize = 4_000_000;
        for tick in 0..frames {
            data[tick] = data.len() as f32;
            clip.visit_triangles(tick as i32, |texture, blend, mult, add, vertices| {
                if data.len() >= LIMIT {
                    return;
                }
                data.extend([texture.map_or(-1., |i| i as f32), f32::from(blend)]);
                data.extend(mult);
                data.extend(add);
                for [x, y, u, v] in vertices {
                    data.extend([(x + 1.) * 0.5, (y + 1.) * 0.5, u, v]);
                }
            });
            if data.len() >= LIMIT {
                return Err(js_error("oversized gauge"));
            }
        }
        data[frames] = data.len() as f32;
        Ok(data)
    }

    pub fn finish_archive(&mut self) -> Result<(), JsValue> {
        for (role, animation) in self.pending.drain(..) {
            let images = animation
                .textures
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    self.images
                        .get(name)
                        .cloned()
                        .or_else(|| animation.missing_variant(index))
                        .ok_or_else(|| js_error(format!("missing texture {name}")))
                })
                .collect::<Result<_, _>>()?;
            if role.slot() != "hud.style" {
                self.assets
                    .insert(role, AnimationAsset { animation, images });
            }
        }
        self.images.clear();
        Ok(())
    }
    pub fn finish(self, renderer: &mut rbrender::Renderer) -> Result<usize, JsValue> {
        renderer.set_animations(&self.assets).map_err(js_error)?;
        Ok(self.assets.len())
    }
}
