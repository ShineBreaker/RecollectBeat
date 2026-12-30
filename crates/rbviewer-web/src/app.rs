//! wasm-bindgen surface: one viewer object owned by JavaScript.
//!
//! The JavaScript side owns the wall/audio clock and the RAF loop. It calls `advance(time)` with
//! the authoritative play time; this module converts that to logic steps, renders the resulting
//! scene and returns JSON snapshots for the DOM overlay and the browser tests.

use log::{Level, LevelFilter, Metadata, Record};
use rbrender::{FeatureState, HitStyle, MultiFx, OpponentVisibility, Renderer};
use rbviewer_core::layout::PlayfieldPerspective;
use rbviewer_core::{
    CaptionRows, CollectionDisplay, FallMode, Mode, Options, Playback, PointerAction, PointerEvent,
    PointerTracker, Scene, SfxGate,
};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

use crate::wire;

mod telemetry;

pub(crate) fn js_error(message: impl Into<String>) -> JsValue {
    JsValue::from_str(&message.into())
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum FeatureToggle {
    Disabled,
    Enabled,
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum CollectionVisibility {
    Hidden,
    Shown,
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum OpponentVisibilityChoice {
    Hidden,
    Shown,
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum TextureSampling {
    Nearest,
    Linear,
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum HitStyleChoice {
    Standard,
    Alternate,
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum MultiFxChoice {
    Standard,
    Classic,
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
    let mut descriptor = wgpu::InstanceDescriptor {
        backends: wgpu::Backends::GL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    };
    // The browser compositor already orders canvas frames. GL fences only add two
    // fenceSync and three getSyncParameter calls per frame on this path.
    descriptor.backend_options.gl.fence_behavior = wgpu::GlFenceBehavior::AutoFinish;
    let instance = wgpu::Instance::new(descriptor);
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|e| js_error(format!("canvas surface: {e}")))?;
    let mut renderer = Renderer::new_web(&instance, surface, width, height)
        .await
        .map_err(|e| js_error(e.to_string()))?;
    // The browser loop is the presentation clock; do not let the surface queue an extra frame.
    renderer.set_maximum_frame_latency(1);
    Ok(renderer)
}

#[wasm_bindgen]
pub struct Viewer {
    renderer: Renderer,
    animation_import: super::animations::Import,
    preview_import: super::preview::PreviewImport,
    card_touch: Option<rbrender::animation::CardTouch>,
    card_pitch: Option<[f32; 2]>,
    playback: Option<Playback>,
    session: u64,
    hud_words: [i32; 64],
    builtin_swings: super::animations::Swings,
    swings: Option<super::animations::Swings>,
    animations_enabled: bool,
    sfx_gate: Option<SfxGate>,
    sfx_schedule: Option<Vec<f64>>,
    input: PointerTracker,
    options: Options,
    chart_name: String,
    last_scene: Option<Scene>,
    render_dirty: bool,
}

#[wasm_bindgen]
pub fn builtin_card_touch() -> String {
    serde_json::to_string(&rbrender::animation::builtin_card_touch())
        .unwrap_or_else(|_| "null".to_owned())
}

#[wasm_bindgen]
pub async fn create_viewer(canvas: HtmlCanvasElement) -> Result<Viewer, JsValue> {
    console_error_panic_hook::set_once();
    let _ = log::set_boxed_logger(Box::new(ConsoleLogger))
        .map(|()| log::set_max_level(LevelFilter::Warn));
    let options = Options::default();
    let mut renderer = create_renderer(canvas).await?;
    renderer.set_player_side(options.player_side);
    let mut viewer = Viewer {
        renderer,
        animation_import: Default::default(),
        preview_import: Default::default(),
        card_touch: None,
        card_pitch: None,
        playback: None,
        session: 0,
        hud_words: [0; 64],
        builtin_swings: Default::default(),
        swings: None,
        animations_enabled: true,
        sfx_gate: None,
        sfx_schedule: None,
        input: PointerTracker::new(),
        options,
        chart_name: String::new(),
        last_scene: None,
        render_dirty: true,
    };
    viewer.render();
    Ok(viewer)
}

#[wasm_bindgen]
impl Viewer {
    pub fn animation_archive(&mut self, archive: &str, json: &str) -> Result<String, JsValue> {
        self.animation_import.archive(archive, json, None)
    }
    pub fn selected_archive(
        &mut self,
        archive: &str,
        json: &str,
        bindings: &str,
    ) -> Result<String, JsValue> {
        self.animation_import.archive(archive, json, Some(bindings))
    }
    pub fn pending_gauges(&self) -> Result<String, JsValue> {
        self.animation_import.gauges()
    }
    pub fn bake_gauge(&self, role: &str) -> Result<Vec<f32>, JsValue> {
        self.animation_import.bake_gauge(role)
    }
    pub fn animation_image(
        &mut self,
        name: String,
        width: u32,
        height: u32,
        bytes: Vec<u8>,
    ) -> Result<(), JsValue> {
        self.animation_import.image(name, width, height, bytes)
    }
    pub fn finish_animation_archive(&mut self) -> Result<(), JsValue> {
        self.animation_import.finish_archive()
    }
    pub fn cancel_animation_import(&mut self) {
        self.animation_import = Default::default();
    }
    /// Translation of the dynamic card contents and opacity of the stationary shadow.
    pub fn card_touch_frames(&self) -> String {
        serde_json::to_string(&self.card_touch).unwrap_or_else(|_| "null".to_owned())
    }

    pub fn card_pitch(&self) -> Vec<f32> {
        self.card_pitch.into_iter().flatten().collect()
    }

    pub fn install_animations(&mut self) -> Result<usize, JsValue> {
        let mut import = std::mem::take(&mut self.animation_import);
        let touch = import.card_touch.take();
        let pitch = import.card_pitch;
        let swings = std::mem::take(&mut import.swings);
        let count = import.finish(&mut self.renderer)?;
        self.swings = Some(swings);
        self.card_touch = touch;
        self.card_pitch = pitch;
        self.sync_ready_duration()?;
        self.render();
        Ok(count)
    }

    /// Compile one arbitrary scene from an exported `.anim.json`. The return
    /// value lists the texture names that the page must submit as PNGs before
    /// `preview_install`.
    pub fn preview_load(&mut self, json: &str, scene: &str) -> Result<String, JsValue> {
        self.preview_import.load(json, scene)
    }

    pub fn preview_image(
        &mut self,
        name: String,
        width: u32,
        height: u32,
        bytes: Vec<u8>,
    ) -> Result<(), JsValue> {
        self.preview_import.image(name, width, height, bytes)
    }

    pub fn preview_install(&mut self, filter: TextureSampling) -> Result<String, JsValue> {
        let filter = match filter {
            TextureSampling::Nearest => rbrender::TextureFilter::Nearest,
            TextureSampling::Linear => rbrender::TextureFilter::Linear,
        };
        self.preview_import.finish(&mut self.renderer, filter)
    }

    pub fn preview_cancel(&mut self) {
        self.preview_import.cancel();
        self.renderer.clear_preview();
    }

    pub fn preview_draw(&self, tick: i32) -> Result<(), JsValue> {
        self.renderer.render_preview(tick).map_err(js_error)
    }
    /// Draw on the song browser's dedicated canvas using the menu clock.
    pub fn draw_card_selection(
        &mut self,
        tick: i32,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.renderer.resize(width, height);
        self.renderer.render_card_selection(tick).map_err(js_error)
    }
    pub fn enable_animations(&mut self, enabled: FeatureToggle) -> Result<(), JsValue> {
        self.animations_enabled = matches!(enabled, FeatureToggle::Enabled);
        self.renderer
            .set_animations_enabled(if matches!(enabled, FeatureToggle::Enabled) {
                FeatureState::Enabled
            } else {
                FeatureState::Disabled
            });
        self.sync_ready_duration()?;
        self.render();
        Ok(())
    }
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
        let mut playback = Playback::from_json(text, self.options).map_err(js_error)?;
        playback
            .set_ready_frames(self.renderer.ready_frames())
            .map_err(js_error)?;
        if let Some(difficulty) = rbviewer_core::Difficulty::ALL
            .into_iter()
            .find(|diff| diff.file_name() == name)
        {
            playback.set_difficulty(difficulty);
        }
        self.input.reset();
        self.sfx_gate = SfxGate::from_playback(&playback).map_err(js_error)?;
        self.sfx_schedule = None;
        self.session = self.session.wrapping_add(1);
        self.playback = Some(playback);
        self.chart_name = name.to_owned();
        self.render();
        Ok(self.loaded_json())
    }

    pub fn collection_key(&self, song: &str, chart: &str) -> String {
        rbviewer_core::CollectionRecord::chart_key(song, chart.as_bytes())
    }

    pub fn apply_collection(
        &mut self,
        json: &str,
        visibility: CollectionVisibility,
    ) -> Result<(), JsValue> {
        if let Some(play) = &mut self.playback {
            let record =
                serde_json::from_str(json).map_err(|e| js_error(format!("collection: {e}")))?;
            play.set_collection_record(
                &record,
                if matches!(visibility, CollectionVisibility::Shown) {
                    CollectionDisplay::Show
                } else {
                    CollectionDisplay::Hide
                },
            );
            self.render();
        }
        Ok(())
    }

    pub fn completed_collection(&self) -> Option<String> {
        let mut result = rbviewer_core::CollectionRecord::default();
        if !result.merge_play(self.playback.as_ref()?) {
            return None;
        }
        wire::to_json(&result).ok()
    }

    pub fn merge_collections(&self, previous: &str, incoming: &str) -> Result<String, JsValue> {
        let parse = |text| {
            serde_json::from_str::<rbviewer_core::CollectionRecord>(text)
                .map_err(|e| js_error(format!("collection: {e}")))
        };
        let mut record = parse(previous)?;
        record.merge(&parse(incoming)?);
        wire::to_json(&record)
    }

    pub fn clear_chart(&mut self) {
        self.input.reset();
        self.playback = None;
        self.sfx_gate = None;
        self.sfx_schedule = None;
        self.chart_name.clear();
        self.last_scene = None;
        self.render();
    }

    /// Change seed / player side / mode / HI-SPEED factor, keeping the current play time.
    /// `hi_speed` is the displayed ×1.0–×3.0 factor on the arcade 0.1 grid; the core maps it
    /// to the original raw level and geometry. The transport speed is separate, see `set_speed`.
    pub fn set_options(
        &mut self,
        seed: u32,
        player_side: u8,
        show_opponent: OpponentVisibilityChoice,
        mode: &str,
        hi_speed: f32,
    ) -> Result<String, JsValue> {
        let mode = Mode::parse(mode).ok_or_else(|| js_error(format!("unknown mode {mode}")))?;
        let mut mods = self.options.mods;
        mods.autoplay = mode == Mode::Auto;
        if mods.autoplay && mods.relax {
            mods.relax = false;
        }
        let options = Options {
            seed,
            player_side,
            show_opponent: matches!(show_opponent, OpponentVisibilityChoice::Shown),
            mode,
            fall_mode: self.options.fall_mode,
            hi_speed,
            gauge_mode: self.options.gauge_mode,
            judge_area_percent: self.options.judge_area_percent,
            mods,
        };
        options.validate().map_err(js_error)?;
        if let Some(playback) = &mut self.playback {
            playback.rebuild(options).map_err(js_error)?;
        }
        self.sfx_gate = self
            .playback
            .as_ref()
            .map(SfxGate::from_playback)
            .transpose()
            .map_err(js_error)?
            .flatten();
        self.sfx_schedule = None;
        self.input.reset();
        self.options = options;
        self.renderer.set_player_side(player_side);
        self.render();
        Ok(self.loaded_json())
    }

    /// Replace the active play mods while keeping the loaded chart and current play time.
    /// Enabling autoplay switches the playback mode to Auto; leaving Auto falls back to Game.
    pub fn set_mods(&mut self, json: &str) -> Result<String, JsValue> {
        let mods = rbviewer_core::Mods::from_json(json).map_err(js_error)?;
        let mode = if mods.autoplay {
            Mode::Auto
        } else if self.options.mode == Mode::Auto {
            Mode::Game
        } else {
            self.options.mode
        };
        let fall_mode = if mods.straight_fall {
            FallMode::Vertical
        } else {
            FallMode::Arcade
        };
        let options = Options {
            mode,
            mods,
            fall_mode,
            ..self.options
        }
        .normalized();
        options.validate().map_err(js_error)?;
        if let Some(playback) = &mut self.playback {
            playback.rebuild(options).map_err(js_error)?;
        }
        self.sfx_gate = self
            .playback
            .as_ref()
            .map(SfxGate::from_playback)
            .transpose()
            .map_err(js_error)?
            .flatten();
        self.sfx_schedule = None;
        self.input.reset();
        self.options = options;
        self.render();
        Ok(self.loaded_json())
    }

    /// Select the optional note fall projection and keep `mods.straight_fall` in sync.
    pub fn set_fall_mode(&mut self, mode: &str) -> Result<String, JsValue> {
        let fall_mode = match mode {
            "arcade" => FallMode::Arcade,
            "vertical" => FallMode::Vertical,
            _ => return Err(js_error(format!("unknown fall mode {mode}"))),
        };
        let straight_fall = fall_mode == FallMode::Vertical;
        if self.options.fall_mode == fall_mode && self.options.mods.straight_fall == straight_fall {
            return Ok(self.loaded_json());
        }
        if let Some(playback) = &mut self.playback {
            playback.set_fall_mode(fall_mode).map_err(js_error)?;
        }
        let mut options = self.options;
        options.fall_mode = fall_mode;
        options.mods.straight_fall = straight_fall;
        self.options = options.normalized();
        self.render();
        Ok(self.loaded_json())
    }

    pub fn run_report_json(&self, player_index: u8) -> Result<JsValue, JsValue> {
        self.playback
            .as_ref()
            .ok_or_else(|| js_error("no chart loaded"))?
            .run_report_json(player_index)
            .map(|report| JsValue::from_str(report.as_deref().unwrap_or("null")))
            .map_err(js_error)
    }

    pub fn profile_json(&self, rows: &str) -> Result<String, JsValue> {
        rbviewer_core::analysis::profile_json(rows).map_err(js_error)
    }

    pub fn analyze_chart_json(&self, text: &str, corpus_json: &str) -> Result<String, JsValue> {
        rbviewer_core::analysis::analyze_chart_json(text, corpus_json).map_err(js_error)
    }

    /// Select the gauge rule of the play request: `standard` (CLEAR GAUGE) or `hard`
    /// (HARD/HP HUD with DANGER). It is a play option, never derived from the difficulty.
    pub fn set_gauge_mode(&mut self, gauge: &str) -> Result<String, JsValue> {
        let gauge_mode = match gauge {
            "standard" => rbviewer_core::scene::GaugeMode::Standard,
            "hard" => rbviewer_core::scene::GaugeMode::Hard,
            other => return Err(js_error(format!("unknown gauge {other}"))),
        };
        if self.options.gauge_mode != gauge_mode {
            self.options.gauge_mode = gauge_mode;
            let options = self.options;
            if let Some(playback) = &mut self.playback {
                playback.rebuild(options).map_err(js_error)?;
            }
            self.sfx_gate = self
                .playback
                .as_ref()
                .map(SfxGate::from_playback)
                .transpose()
                .map_err(js_error)?
                .flatten();
            self.sfx_schedule = None;
            self.render();
        }
        Ok(self.loaded_json())
    }

    /// Whether the last render needs another submission attempt.
    pub fn needs_render(&self) -> bool {
        self.render_dirty
    }

    /// Accept a canvas sample inside the same projected playfield used for drawing.
    pub fn pointer(&mut self, id: u32, kind: &str, px: f32, py: f32, time_s: f64) -> bool {
        if self.options.mode != Mode::Game
            || !time_s.is_finite()
            || !self
                .playback
                .as_ref()
                .is_some_and(|p| p.accepts_input_at(time_s))
        {
            return false;
        }
        let Some((x, y)) = self
            .renderer
            .playfield_projection()
            .pixel_to_logical(px, py)
        else {
            return false;
        };
        let action = match kind {
            "down" => PointerAction::Down,
            "move" => PointerAction::Move,
            "up" => PointerAction::Up,
            _ => return false,
        };
        self.input.push(PointerEvent {
            pointer: id,
            action,
            x,
            y,
            time_s,
        });
        true
    }

    pub fn clear_input(&mut self) {
        self.input.reset();
    }

    /// Set the authoritative play time and draw. The caller may pass the same time while paused.
    pub fn advance(&mut self, time_s: f64) -> Result<(), JsValue> {
        self.step(time_s)?;
        self.draw_pending();
        Ok(())
    }

    pub fn step(&mut self, time_s: f64) -> Result<u32, JsValue> {
        if let Some(playback) = &mut self.playback {
            let previous = playback.time_s();
            playback
                .advance_to_with_input(time_s, Some(&mut self.input))
                .map_err(js_error)?;
            // The scene interpolates object positions inside a logic step, so any
            // clock movement is visible on a display faster than 60 Hz. Rendering
            // only at step crossings would freeze the interpolation two frames
            // out of three at 165 Hz.
            self.render_dirty |= playback.time_s() != previous;
            return Ok(playback.judgement_events().len() as u32);
        }
        Ok(0)
    }

    pub fn draw_pending(&mut self) {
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

    pub fn restart(&mut self) -> Result<f64, JsValue> {
        self.input.reset();
        if let Some(playback) = &mut self.playback {
            playback.restart().map_err(js_error)?;
        }
        self.render();
        Ok(self.playback.as_ref().map(|p| p.time_s()).unwrap_or(0.0))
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

    /// Install an optional imported skin atlas. `pixels` is RGBA8 top-to-bottom; the
    /// manifest and pixels are supplied by the player at runtime, outside the repo.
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

    pub fn set_fallback_skin(
        &mut self,
        manifest: &str,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.renderer
            .set_fallback_skin(manifest, pixels, width, height)
            .map_err(js_error)?;
        Ok(())
    }

    /// 0 = no milestone, 1 = FC, 2 = EXC. Use the same trigger as the field movie.
    pub fn milestone(&self) -> u8 {
        self.last_scene
            .as_ref()
            .and_then(|scene| scene.no_miss[0])
            .map_or(0, |event| 1 + u8::from(event.excellent))
    }

    /// Borrowed for this presentation only. JS rebinds the view after memory growth.
    pub fn hud_frame(&mut self, rate: f32) -> *const i32 {
        let Some(playback) = &self.playback else {
            return std::ptr::null();
        };
        let frame = rbviewer_core::hud::HudFrame::capture(playback, self.session)
            .with_transport(playback.time_s(), rate.into());
        let swings = self
            .swings
            .as_ref()
            .filter(|_| self.animations_enabled)
            .unwrap_or(&self.builtin_swings);
        self.hud_words = swings.sample(frame).words();
        self.hud_words.as_ptr()
    }

    pub fn set_skin_enabled(&mut self, enabled: FeatureToggle) {
        self.renderer
            .set_skin_enabled(if matches!(enabled, FeatureToggle::Enabled) {
                FeatureState::Enabled
            } else {
                FeatureState::Disabled
            });
        self.render();
    }

    /// Object size factor from the customize slider (音符大小): the web viewer keeps the
    /// original 1.0 step-0 baseline. Rendering-only, the judgement model never sees it.
    pub fn set_object_scale(&mut self, scale: f32) {
        self.renderer.set_object_scale(scale, 1.0);
        self.render();
    }

    /// Track perspective, lane cover and scene scale (倾斜轨道 / 挡板位置 / 场景缩放).
    /// Rendering-only; redraws immediately even while paused or before a chart is loaded.
    pub fn set_perspective(
        &mut self,
        enabled: bool,
        tilt_deg: f32,
        lane_cover_percent: f32,
        scene_scale: f32,
    ) {
        let perspective = PlayfieldPerspective {
            enabled,
            tilt_deg,
            lane_cover: lane_cover_percent / 100.0,
            scene_scale,
        }
        .sanitized();
        self.renderer.set_perspective(perspective);
        self.render();
    }

    pub fn set_hit_styles(&mut self, lower: HitStyleChoice, upper: HitStyleChoice) {
        self.renderer.set_hit_styles(
            if matches!(lower, HitStyleChoice::Alternate) {
                HitStyle::Alternate
            } else {
                HitStyle::Standard
            },
            if matches!(upper, HitStyleChoice::Alternate) {
                HitStyle::Alternate
            } else {
                HitStyle::Standard
            },
        );
        self.render();
    }

    pub fn set_background_style(&mut self, style: u32) {
        self.renderer.set_background_style(style);
        self.render();
    }

    pub fn set_frame_style(&mut self, style: u32) {
        self.renderer.set_frame_style(style);
        self.render();
    }

    /// Judgement-area overlay (corner brackets on the judgement zones); default off.
    pub fn set_judge_area_overlay(&mut self, enabled: FeatureToggle) {
        self.renderer
            .set_judge_area_overlay(if matches!(enabled, FeatureToggle::Enabled) {
                FeatureState::Enabled
            } else {
                FeatureState::Disabled
            });
        self.render();
    }

    /// Simultaneous-hit ring style (同時押しエフェクト): false is the flat gold ring
    /// (スタンダード), true the radiating flare ring (クラシック).
    pub fn set_multi_fx_classic(&mut self, style: MultiFxChoice) {
        self.renderer
            .set_multi_fx(if matches!(style, MultiFxChoice::Classic) {
                MultiFx::Classic
            } else {
                MultiFx::Standard
            });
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
            .map_err(js_error)?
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
        self.state_value().to_string()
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
            .unwrap_or_else(|| playback.runtime().field_bpm_at(playback.frame())));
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

    fn sync_ready_duration(&mut self) -> Result<(), JsValue> {
        if let Some(playback) = &mut self.playback {
            playback
                .set_ready_frames(self.renderer.ready_frames())
                .map_err(js_error)?;
        }
        Ok(())
    }

    fn render(&mut self) {
        let previous = self.last_scene.take();
        self.last_scene = self.playback.as_mut().map(|playback| {
            playback.scene_with_caption_rows_reusing_spares(CaptionRows::Separate, previous)
        });
        // Preview mode always shows both halves, so both judgement lines are visible even though
        // the "show opponent" product option is off.
        let opponent = if self.options.shows_opponent() {
            OpponentVisibility::Shown
        } else {
            OpponentVisibility::Hidden
        };
        self.render_dirty = !self.renderer.render(self.last_scene.as_ref(), opponent);
    }
}

fn add_playback_fields(value: &mut Value, playback: &Playback) {
    value["first_time"] = json!(playback.first_time());
    value["end_time"] = json!(playback.end_time());
    value["duration"] = json!(playback.duration_s());
    value["rampDuration"] = json!(playback.chart_duration_s());
    value["time"] = json!(playback.time_s());
    value["frame"] = json!(playback.frame());
}
