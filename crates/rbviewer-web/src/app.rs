//! wasm-bindgen surface: one viewer object owned by JavaScript.
//!
//! The JavaScript side owns the wall/audio clock and the RAF loop. It calls `advance(time)` with
//! the authoritative play time; this module converts that to logic steps, renders the resulting
//! scene and returns JSON snapshots for the DOM overlay and the browser tests.

use log::{Level, LevelFilter, Metadata, Record};
use rbrender::Renderer;
use rbviewer_core::{CaptureObs, Mode, Options, Playback, Scene};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

pub(crate) fn js_error(message: impl Into<String>) -> JsValue {
    JsValue::from_str(&message.into())
}

/// Forwards `log` records from `rbrender` (surface errors, device loss) to the browser console.
struct ConsoleLogger;

impl log::Log for ConsoleLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Warn
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = JsValue::from_str(&format!("{}: {}", record.target(), record.args()));
        match record.level() {
            Level::Error => web_sys::console::error_1(&message),
            _ => web_sys::console::warn_1(&message),
        }
    }

    fn flush(&self) {}
}

/// Creates the WebGL2 instance and canvas surface, then hands them to the shared renderer. The
/// surface step is the only part of the pipeline that is web-specific.
async fn create_renderer(canvas: HtmlCanvasElement) -> Result<Renderer, JsValue> {
    let width = canvas.width().max(1);
    let height = canvas.height().max(1);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::GL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|e| js_error(format!("canvas surface: {e}")))?;
    Renderer::new_web(&instance, surface, width, height)
        .await
        .map_err(|e| js_error(e.to_string()))
}

#[derive(Clone, Copy)]
enum CaptureCoordinates {
    /// The frame-level capture already contains integer pixel coordinates.
    Pixel,
    /// The route-level capture carries float positions and needs pixel rounding for `x`/`y`.
    Float,
}

impl CaptureCoordinates {
    fn pixels(self, row: &[f64; 7]) -> (i32, i32) {
        match self {
            CaptureCoordinates::Pixel => (row[2] as i32, row[3] as i32),
            CaptureCoordinates::Float => (row[2].round() as i32, row[3].round() as i32),
        }
    }
}

fn parse_capture_rows(
    observations_json: &str,
    coordinates: CaptureCoordinates,
) -> Result<Vec<CaptureObs>, JsValue> {
    let rows: Vec<[f64; 7]> = serde_json::from_str(observations_json)
        .map_err(|e| js_error(format!("invalid capture rows: {e}")))?;
    Ok(rows
        .iter()
        .map(|row| {
            let (x, y) = coordinates.pixels(row);
            CaptureObs {
                frame: row[0] as i32,
                note: row[1] as u32,
                x,
                y,
                ax: row[2] as f32,
                ay: row[3] as f32,
                c0m: row[4],
                counter: row[5] as i32,
                judged: row[6] != 0.0,
            }
        })
        .collect())
}

#[wasm_bindgen]
pub struct Viewer {
    renderer: Renderer,
    playback: Option<Playback>,
    options: Options,
    chart_name: String,
    last_scene: Option<Scene>,
    render_dirty: bool,
}

#[wasm_bindgen]
pub async fn create_viewer(canvas: HtmlCanvasElement) -> Result<Viewer, JsValue> {
    console_error_panic_hook::set_once();
    let _ = log::set_boxed_logger(Box::new(ConsoleLogger))
        .map(|()| log::set_max_level(LevelFilter::Warn));
    let renderer = create_renderer(canvas).await?;
    let mut viewer = Viewer {
        renderer,
        playback: None,
        options: Options::default(),
        chart_name: String::new(),
        last_scene: None,
        render_dirty: true,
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

    /// Renderer diagnostics, including recoverable surface errors and device-loss context.
    pub fn diagnostics_json(&self) -> String {
        self.renderer.diagnostics_json()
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

    /// Change seed / player side / mode / HI-SPEED factor, keeping the current play time.
    /// `hi_speed` scales the entry runway by receding the opponent half (1.0 is the
    /// arcade geometry); the transport speed is a separate control, see `set_speed`.
    pub fn set_options(
        &mut self,
        seed: u32,
        player_side: u8,
        show_opponent: bool,
        mode: &str,
        hi_speed: f32,
    ) -> Result<String, JsValue> {
        let mode = Mode::parse(mode).ok_or_else(|| js_error(format!("unknown mode {mode}")))?;
        let options = Options {
            seed,
            player_side,
            show_opponent,
            mode,
            hi_speed,
        };
        options.validate().map_err(js_error)?;
        if let Some(playback) = &mut self.playback {
            playback.rebuild(options).map_err(js_error)?;
        }
        self.options = options;
        self.render();
        Ok(self.loaded_json())
    }

    /// Whether the last render needs another submission attempt.
    pub fn needs_render(&self) -> bool {
        self.render_dirty
    }

    /// Set the authoritative play time and draw. The caller may pass the same time while paused.
    pub fn advance(&mut self, time_s: f64) {
        let previous_frame = self.playback.as_ref().map(Playback::frame);
        if let Some(playback) = &mut self.playback {
            playback.advance_to(time_s);
            self.render_dirty |= previous_frame != Some(playback.frame());
        }
        if self.render_dirty {
            self.render();
        }
    }

    /// Set the transport multiplier used for the visual scene and opponent guide line.
    pub fn set_speed(&mut self, speed: f32) {
        if let Some(playback) = &mut self.playback {
            playback.set_speed(speed);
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

    /// Judgement-ring x positions for the loaded difficulty; see `Renderer::set_ring_xs`.
    /// The page passes the difficulty key's split (b/m → two outer slots, h/w → three).
    pub fn set_ring_xs(&mut self, xs: Vec<f32>) {
        self.renderer.set_ring_xs(xs);
        self.render();
    }

    /// Install the optional original-arcade skin atlas. `pixels` is RGBA8 top-to-bottom; the
    /// manifest is generated by `scripts/export_skin.py`. The file itself lives outside the repo.
    pub fn set_skin(
        &mut self,
        manifest_json: &str,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<String, JsValue> {
        let report = self
            .renderer
            .set_skin(manifest_json, pixels, width, height)
            .map_err(js_error)?;
        self.render();
        Ok(report)
    }

    pub fn set_skin_enabled(&mut self, enabled: bool) {
        self.renderer.set_skin_enabled(enabled);
        self.render();
    }

    /// Object size factor from the customize slider (音符大小): 1.0 is the arcade default.
    /// Rendering-only, the judgement model never sees it.
    pub fn set_object_scale(&mut self, scale: f32) {
        self.renderer.set_object_scale(scale);
        self.render();
    }

    /// Simultaneous-hit ring style (同時押しエフェクト): false is the flat gold ring
    /// (スタンダード), true the radiating flare ring (クラシック).
    pub fn set_multi_fx_classic(&mut self, classic: bool) {
        self.renderer.set_multi_fx_classic(classic);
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

    /// Onset counts for the transport timeline, computed from the same runtime table the renderer
    /// and judgement use. `bins` is clamped to 1..=4096.
    pub fn timeline_json(&self, bins: u32) -> String {
        let bins = bins.clamp(1, 4096) as usize;
        match &self.playback {
            Some(playback) => json!({
                "bins": bins,
                "first_time": playback.first_time(),
                "end_time": playback.end_time(),
                "counts": playback.note_density(bins),
            })
            .to_string(),
            None => json!({
                "bins": bins,
                "first_time": 0.0,
                "end_time": 0.0,
                "counts": [],
            })
            .to_string(),
        }
    }

    /// Judgement events from `since` (an index into the append-only log) as compact rows:
    /// `[frame, player, note_index, kind, grade, x, y]`. The front end polls this each frame and
    /// resets `since` after a seek/rebuild.
    pub fn events_json(&self, since: u32) -> String {
        let events = self
            .playback
            .as_ref()
            .map(|playback| playback.judgement_events())
            .unwrap_or(&[]);
        let start = (since as usize).min(events.len());
        let rows: Vec<Value> = events[start..]
            .iter()
            .map(|event| {
                json!([
                    event.frame,
                    event.player,
                    event.note_index,
                    event.kind.as_str(),
                    event.grade.index(),
                    event.x,
                    event.y,
                ])
            })
            .collect();
        json!({"total": events.len(), "events": rows}).to_string()
    }

    /// Small snapshot for the HUD (called about ten times per second).
    pub fn state_json(&self) -> String {
        self.state_value().to_string()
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
        let observations = parse_capture_rows(observations_json, CaptureCoordinates::Pixel)?;
        let report = playback.compare_capture(&observations, frame_offset);
        self.render();
        serde_json::to_string(&report).map_err(|e| js_error(e.to_string()))
    }

    /// Compare the current chart with an arcade capture supplied as a JSON array of
    /// `[frame, note, ax, ay, c0m, counter, judged]` rows, using the game's float position and the
    /// route-level lag window. This is the run1a check (an uncapped capture, where frame numbers are
    /// not comparable); the native `arcade_run1` test runs the same method.
    pub fn validate_route_capture(&mut self, observations_json: &str) -> Result<String, JsValue> {
        let playback = self
            .playback
            .as_mut()
            .ok_or_else(|| js_error("no chart loaded"))?;
        let observations = parse_capture_rows(observations_json, CaptureCoordinates::Float)?;
        let report = playback.compare_route_float(&observations);
        self.render();
        serde_json::to_string(&report).map_err(|e| js_error(e.to_string()))
    }

    /// Full state plus the visible scene; used by the browser smoke test and for debugging.
    pub fn debug_json(&self) -> String {
        let mut value = self.state_value();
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
        let mut value = self.base_snapshot();
        if let Some(playback) = &self.playback {
            value["name"] = json!(self.chart_name);
            add_playback_fields(&mut value, playback);
            value["info"] = json!(playback.info());
        }
        value.to_string()
    }
}

impl Viewer {
    fn base_snapshot(&self) -> Value {
        json!({
            "loaded": self.playback.is_some(),
            "backend": self.renderer.backend(),
            "options": self.options.snapshot(),
        })
    }

    fn state_value(&self) -> Value {
        let mut value = self.base_snapshot();
        value["name"] = json!(self.chart_name);
        let Some(playback) = &self.playback else {
            return value;
        };
        add_playback_fields(&mut value, playback);
        let local = self
            .last_scene
            .as_ref()
            .map(|s| s.notes.iter().filter(|n| n.local).count())
            .unwrap_or(0);
        let total = self.last_scene.as_ref().map(|s| s.notes.len()).unwrap_or(0);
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
        value
    }

    fn render(&mut self) {
        self.last_scene = self.playback.as_ref().map(|p| p.scene());
        // Preview mode always shows both halves, so both judgement lines are visible even though
        // the "show opponent" product option is off.
        let show_opponent = self.options.shows_opponent();
        self.render_dirty = !self
            .renderer
            .render(self.last_scene.as_ref(), show_opponent);
    }
}

fn add_playback_fields(value: &mut Value, playback: &Playback) {
    value["first_time"] = json!(playback.first_time());
    value["end_time"] = json!(playback.end_time());
    value["duration"] = json!(playback.duration_s());
    value["time"] = json!(playback.time_s());
    value["frame"] = json!(playback.frame());
}
