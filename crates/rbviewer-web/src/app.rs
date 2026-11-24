//! wasm-bindgen surface: one viewer object owned by JavaScript.
//!
//! The JavaScript side owns the wall/audio clock and the RAF loop. It calls `advance(time)` with
//! the authoritative play time; this module converts that to logic steps, renders the resulting
//! scene and returns JSON snapshots for the DOM overlay and the browser tests.

use rbviewer_core::{CaptureObs, Mode, Options, Playback, Scene};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

use crate::render::Renderer;

pub(crate) fn js_error(message: impl Into<String>) -> JsValue {
    JsValue::from_str(&message.into())
}

#[wasm_bindgen]
pub struct Viewer {
    renderer: Renderer,
    playback: Option<Playback>,
    options: Options,
    chart_name: String,
    last_scene: Option<Scene>,
}

#[wasm_bindgen]
pub async fn create_viewer(canvas: HtmlCanvasElement) -> Result<Viewer, JsValue> {
    console_error_panic_hook::set_once();
    let renderer = Renderer::new(canvas).await?;
    let mut viewer = Viewer {
        renderer,
        playback: None,
        options: Options::default(),
        chart_name: String::new(),
        last_scene: None,
    };
    viewer.render();
    Ok(viewer)
}

#[wasm_bindgen]
impl Viewer {
    /// Adapter/backend description, shown in the sidebar and used by the smoke test.
    pub fn backend(&self) -> String {
        self.renderer.backend().to_owned()
    }

    /// Parse, validate and load a community JSON chart. Returns the loaded-state JSON.
    pub fn set_chart(&mut self, text: &str, name: &str) -> Result<String, JsValue> {
        let playback = Playback::from_json(text, self.options).map_err(js_error)?;
        self.playback = Some(playback);
        self.chart_name = name.to_owned();
        self.render();
        Ok(self.loaded_json())
    }

    pub fn clear_chart(&mut self) {
        self.playback = None;
        self.chart_name.clear();
        self.last_scene = None;
        self.render();
    }

    /// Change seed / player side / mode, keeping the current play time.
    pub fn set_options(
        &mut self,
        seed: u32,
        player_side: u8,
        show_opponent: bool,
        mode: &str,
    ) -> Result<String, JsValue> {
        let mode = Mode::parse(mode).ok_or_else(|| js_error(format!("unknown mode {mode}")))?;
        if player_side > 1 {
            return Err(js_error("player_side must be 0 or 1"));
        }
        let options = Options {
            seed,
            player_side,
            show_opponent,
            mode,
        };
        if let Some(playback) = &mut self.playback {
            playback.rebuild(options).map_err(js_error)?;
        }
        self.options = options;
        self.render();
        Ok(self.loaded_json())
    }

    /// Set the authoritative play time and draw. The caller may pass the same time while paused.
    pub fn advance(&mut self, time_s: f64) {
        if let Some(playback) = &mut self.playback {
            playback.advance_to(time_s);
        }
        self.render();
    }

    pub fn restart(&mut self) -> f64 {
        if let Some(playback) = &mut self.playback {
            playback.restart();
        }
        self.render();
        self.playback.as_ref().map(|p| p.time_s()).unwrap_or(0.0)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.renderer.resize(width, height);
        self.render();
    }

    /// Run the whole chart once and return its judgement hash. Game mode only; the native
    /// `rbviewer-hash` helper prints the same value for the same chart and options.
    pub fn run_to_end(&mut self) -> Result<String, JsValue> {
        let playback = self
            .playback
            .as_mut()
            .ok_or_else(|| js_error("no chart loaded"))?;
        let hash = playback
            .run_to_end()
            .ok_or_else(|| js_error("judgement hash is only available in game mode"))?;
        let events = playback.game_state().map(|s| s.events).unwrap_or(0);
        let frame = playback.frame();
        let time = playback.time_s();
        self.render();
        Ok(json!({
            "hash": format!("0x{hash:016x}"),
            "frame": frame,
            "events": events,
            "time": time,
        })
        .to_string())
    }

    /// Small snapshot for the HUD (called about ten times per second).
    pub fn state_json(&self) -> String {
        let mut value = json!({
            "loaded": self.playback.is_some(),
            "name": self.chart_name,
            "backend": self.renderer.backend(),
            "options": self.options_json(),
        });
        let Some(playback) = &self.playback else {
            return value.to_string();
        };
        let local = self
            .last_scene
            .as_ref()
            .map(|s| s.notes.iter().filter(|n| n.local).count())
            .unwrap_or(0);
        let total = self.last_scene.as_ref().map(|s| s.notes.len()).unwrap_or(0);
        value["first_time"] = json!(playback.first_time());
        value["end_time"] = json!(playback.end_time());
        value["duration"] = json!(playback.duration_s());
        value["time"] = json!(playback.time_s());
        value["frame"] = json!(playback.frame());
        value["bpm"] = json!(self
            .last_scene
            .as_ref()
            .map(|s| s.bpm)
            .unwrap_or_else(|| playback.runtime().bpm_at(playback.frame())));
        value["hash"] = match playback.hash() {
            Some(hash) => json!(format!("0x{hash:016x}")),
            None => Value::Null,
        };
        value["visible"] = json!({ "local": local, "opponent": total - local });
        value["game"] = match playback.game_state() {
            Some(state) => json!(state),
            None => Value::Null,
        };
        value.to_string()
    }

    /// Compare the current chart with an arcade capture supplied as a JSON array of
    /// `[frame, note, x, y, c0m, counter, judged]` rows. Runs the same model/frame checks as the native
    /// `arcade` test; used by the browser verification.
    pub fn validate_capture(
        &mut self,
        observations_json: &str,
        frame_offset: i32,
    ) -> Result<String, JsValue> {
        let playback = self
            .playback
            .as_mut()
            .ok_or_else(|| js_error("no chart loaded"))?;
        let rows: Vec<[f64; 7]> = serde_json::from_str(observations_json)
            .map_err(|e| js_error(format!("invalid capture rows: {e}")))?;
        let observations: Vec<CaptureObs> = rows
            .iter()
            .map(|row| CaptureObs {
                frame: row[0] as i32,
                note: row[1] as u32,
                x: row[2] as i32,
                y: row[3] as i32,
                c0m: row[4],
                counter: row[5] as i32,
                judged: row[6] != 0.0,
            })
            .collect();
        let report = playback.compare_capture(&observations, frame_offset);
        self.render();
        serde_json::to_string(&report).map_err(|e| js_error(e.to_string()))
    }

    /// Full state plus the visible scene; used by the browser smoke test and for debugging.
    pub fn debug_json(&self) -> String {
        let mut value: Value = serde_json::from_str(&self.state_json()).unwrap_or(Value::Null);
        value["scene"] = match &self.last_scene {
            Some(scene) => json!(scene),
            None => Value::Null,
        };
        value["first_frame"] = json!(self.playback.as_ref().map(|p| p.first_frame()));
        value["end_frame"] = json!(self.playback.as_ref().map(|p| p.end_frame()));
        value.to_string()
    }

    /// Loaded chart summary, bounds and options.
    pub fn loaded_json(&self) -> String {
        let Some(playback) = &self.playback else {
            return json!({
                "loaded": false,
                "backend": self.renderer.backend(),
                "options": self.options_json(),
            })
            .to_string();
        };
        json!({
            "loaded": true,
            "name": self.chart_name,
            "backend": self.renderer.backend(),
            "first_time": playback.first_time(),
            "end_time": playback.end_time(),
            "duration": playback.duration_s(),
            "time": playback.time_s(),
            "frame": playback.frame(),
            "info": playback.info(),
            "options": self.options_json(),
        })
        .to_string()
    }
}

impl Viewer {
    fn options_json(&self) -> Value {
        json!({
            "seed": self.options.seed,
            "seed_hex": format!("0x{:08x}", self.options.seed),
            "player_side": self.options.player_side,
            "show_opponent": self.options.show_opponent,
            "mode": self.options.mode.as_str(),
        })
    }

    fn render(&mut self) {
        self.last_scene = self.playback.as_ref().map(|p| p.scene());
        self.renderer
            .render(self.last_scene.as_ref(), self.options.show_opponent);
    }
}
