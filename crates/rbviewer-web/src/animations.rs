//! Staging for one skin import. All CPU assets are dropped once the GPU upload completes.
use super::app::js_error;
use rbrender::animation::{
    compile_archive, Animation, AnimationAsset, AnimationAssets, AnimationImage, Role,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

#[derive(Default)]
pub(crate) struct Import {
    pub card_touch: Option<rbrender::animation::CardTouch>,
    pub card_pitch: Option<[f32; 2]>,
    pending: Vec<(Role, Animation)>,
    images: BTreeMap<String, Arc<AnimationImage>>,
    assets: AnimationAssets,
}
impl Import {
    pub fn archive(&mut self, archive: &str, json: &str) -> Result<String, JsValue> {
        let compiled = compile_archive(json, archive).map_err(js_error)?;
        if archive == "music" {
            self.card_touch = compiled.card_touch;
            self.card_pitch = compiled.card_pitch;
        }
        if compiled.hud_swing.is_some() {
            self.assets.hud_swing = compiled.hud_swing;
        }
        if compiled.hard_hud_swing.is_some() {
            self.assets.hard_hud_swing = compiled.hard_hud_swing;
            self.assets.hard_bar_swing = compiled.hard_bar_swing;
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
            self.assets
                .insert(role, AnimationAsset { animation, images });
        }
        self.images.clear();
        Ok(())
    }
    pub fn finish(self, renderer: &mut rbrender::Renderer) -> Result<usize, JsValue> {
        renderer.set_animations(&self.assets).map_err(js_error)?;
        Ok(self.assets.len())
    }
}
