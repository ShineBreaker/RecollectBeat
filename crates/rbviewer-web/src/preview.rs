//! Staging for the scene inspector. A preview compiles exactly one arbitrary
//! AFP scene, decodes only that scene's textures, and then hands both to the
//! shared renderer. It intentionally does not use the gameplay role bindings.

use super::app::js_error;
use rbrender::animation::{Animation, AnimationImage};
use std::collections::BTreeMap;
use std::sync::Arc;
use wasm_bindgen::prelude::*;

#[derive(Default)]
pub(crate) struct PreviewImport {
    animation: Option<Animation>,
    images: BTreeMap<String, Arc<AnimationImage>>,
}

impl PreviewImport {
    pub fn load(&mut self, json: &str, scene: &str) -> Result<String, JsValue> {
        let animation = Animation::from_json(json, scene)
            .map_err(|error| js_error(format!("{scene}: {error}")))?;
        let textures = animation.textures.clone();
        self.animation = Some(animation);
        self.images.clear();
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
            return Err(js_error("invalid preview texture dimensions"));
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

    pub fn finish(
        &mut self,
        renderer: &mut rbrender::Renderer,
        linear: bool,
    ) -> Result<String, JsValue> {
        let animation = self
            .animation
            .take()
            .ok_or_else(|| js_error("no preview scene loaded"))?;
        let images = animation
            .textures
            .iter()
            .map(|name| {
                self.images
                    .get(name)
                    .cloned()
                    .ok_or_else(|| js_error(format!("missing preview texture {name}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (frames, size, origin) = renderer
            .install_preview(animation, images, linear)
            .map_err(js_error)?;
        self.images.clear();
        Ok(serde_json::json!({
            "frames": frames,
            "size": size,
            "origin": origin,
        })
        .to_string())
    }

    pub fn cancel(&mut self) {
        self.animation = None;
        self.images.clear();
    }
}
