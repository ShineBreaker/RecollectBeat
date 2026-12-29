//! The browser owns storage and decodes optional WebP sources. The compiler sees only
//! selected PNGs, keyed by both pack and relative path (never a global filename).
use super::app::js_error;
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn solve_layout(input: &str) -> Result<String, JsValue> {
    rbskin::layout::solve_json(input).map_err(js_error)
}

#[wasm_bindgen]
pub fn resolve_skin(input: &str) -> Result<String, JsValue> {
    rbskin::resolve_json(input).map_err(js_error)
}

#[wasm_bindgen]
#[derive(Default)]
pub struct SkinCompiler {
    sources: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    png: Vec<u8>,
}

#[wasm_bindgen]
impl SkinCompiler {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn source(&mut self, pack: String, path: String, png: Vec<u8>) {
        self.sources.entry(pack).or_default().insert(path, png);
    }

    pub fn compile(&mut self, resolved: &str, max_edge: u32) -> Result<String, JsValue> {
        let output = rbskin::compile_atlas(resolved, max_edge.min(4096), |pack, path| {
            self.sources
                .get(pack)
                .and_then(|files| files.get(path))
                .cloned()
                .ok_or_else(|| format!("missing sprite {pack}#{path}"))
        })
        .map_err(js_error)?;
        self.png = output.png;
        Ok(output.manifest)
    }

    pub fn take_png(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.png)
    }
}
