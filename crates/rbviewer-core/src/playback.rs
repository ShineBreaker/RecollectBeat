//! Playback cursor: external time in, the game's 60 Hz steps out.
//!
//! The caller owns the clock. `advance_to(time)` converts the time to a logic step, rebuilds the
//! engine when seeking backwards, and steps forward until the requested step is reached. Because
//! the step depends only on the supplied time and the engine is deterministic, sampling the same
//! play at 60, 120 or 165 Hz produces exactly the same state and judgement hash.

use rbchart::Chart;
#[cfg(test)]
use rbsim::Actor;
use rbsim::Runtime;

use crate::info::ChartInfo;
use crate::timing::{calibration, CalibrationStatus, TimingSummary, TimingTracker};
use crate::{frame_at_time, time_at_frame, LOGIC_HZ};

mod capture;
mod capture_route;
pub use capture::{CaptureObs, CaptureReport};
mod collection;
pub use collection::{CollectionDisplay, CollectionRecord};
mod contract;
pub use contract::{FallMode, GameState, Mode, Options, OptionsSnapshot, DEFAULT_SEED};
mod engine;
mod input;
mod reflec;
pub use input::{PointerAction, PointerEvent, PointerTracker};
mod scene;
mod scene_render;
mod sfx;
use engine::Engine;
use scene_render::{MotionHistory, NoteVisual};
pub use sfx::{automatic_sfx_schedule, local_touch_reach, AutomaticSfx, LocalSoundFrames, SfxGate};

/// Ordinary single-player stage timings (//).
pub const BUILTIN_READY_FRAMES: i32 = 131;
pub const STAGE_ENTRY_FRAMES: i32 = 74;
pub const CHART_PREROLL_FRAMES: i32 = 150;

pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// A chart plus its runtime table, an engine and a time cursor.
pub struct Playback {
    chart: Chart,
    info: ChartInfo,
    options: Options,
    opponent_opacity_percent: u8,
    infinite_just_reflec: bool,
    chart_duration_s: f64,
    legacy_scoring: bool,
    opponent_just_reflec: bool,
    opponent_level: u8,
    runtime: Runtime,
    visuals: Vec<NoteVisual>,
    engine: Engine,
    motion: MotionHistory,
    first_frame: i32,
    ready_frames: Option<i32>,
    end_frame: i32,
    time_s: f64,
    visual_speed: f32,
    point_events: Vec<Option<Vec<(bool, i32)>>>,
    point_event_cursor: usize,
    timing: TimingTracker,
    impact_pool: scene::ImpactPool,
    scene_spares: Vec<crate::scene::SceneNote>,
    judge_zones: Vec<crate::scene::SceneJudgeZone>,
    judge_outlines: Vec<crate::scene::SceneJudgeOutline>,
    difficulty: rbchart::Difficulty,
    finish_beams: [[(i32, i32); 5]; 2],
}

impl Playback {
    /// Load a chart and build the runtime table. The chart is validated here even though
    /// `Chart::from_json` already validated it, so a caller that constructed a `Chart` directly
    /// cannot skip the checks.
    pub fn new(chart: Chart, options: Options) -> Result<Playback, String> {
        options.validate()?;
        let options = options.normalized();
        let runtime =
            Runtime::build_with_speed(&chart, options.seed, options.player_side, options.hi_speed)?;
        let first_frame = runtime
            .notes()
            .iter()
            .map(|n| n.start_frames)
            .min()
            .unwrap_or(0)
            .min(0);
        let end_frame = compute_end_frame(&chart, &runtime, first_frame);
        let chart_length_s = f64::from(chart.length) / 1000.0;
        let chart_duration_s = if chart_length_s > 0.0 {
            chart_length_s
        } else {
            time_at_frame(end_frame).max(1.0)
        };
        let infinite_just_reflec = options.mods.infinite_just_reflec;
        let info = ChartInfo::from_chart(&chart)?;
        let synesthesia = options.mods.synesthesia;
        let visuals = runtime
            .notes()
            .iter()
            .map(|note| {
                let tint = synesthesia.then(|| {
                    scene_render::synesthesia_tint(runtime.beat_position_at(note.arrival()))
                });
                NoteVisual::new_with_mode(
                    note,
                    runtime.bpm_at(note.arrival()),
                    options.fall_mode,
                    tint,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let engine = Engine::build(
            &runtime,
            first_frame,
            options.mode,
            options.gauge_mode,
            options.judge_area(),
            options.mods,
            chart_duration_s,
        );
        let judge_zones = engine
            .judge_zones()
            .into_iter()
            .map(crate::scene::SceneJudgeZone::from)
            .collect();
        let judge_outlines = engine
            .judge_outlines()
            .into_iter()
            .map(crate::scene::SceneJudgeOutline::from)
            .collect();
        let finish_beams = scene::finish_beam_positions(&runtime)?;
        let point_events = vec![None; runtime.len()];
        let opponent_opacity_percent = if options.shows_opponent() { 100 } else { 0 };

        let mut playback = Playback {
            chart,
            info,
            opponent_opacity_percent,
            options,
            infinite_just_reflec,
            chart_duration_s,
            legacy_scoring: false,
            opponent_just_reflec: true,
            opponent_level: 10,
            runtime,
            visuals,
            engine,
            motion: MotionHistory::default(),
            first_frame,
            ready_frames: None,
            end_frame,
            time_s: time_at_frame(first_frame),
            visual_speed: 1.0,
            point_events,
            point_event_cursor: 0,
            timing: TimingTracker::new(),
            impact_pool: Default::default(),
            scene_spares: Vec::new(),
            judge_zones,
            judge_outlines,
            difficulty: rbchart::Difficulty::Basic,
            finish_beams,
        };
        playback.advance_to(playback.first_time())?;
        Ok(playback)
    }

    /// Parse a community JSON chart and load it in one step. Keeps the web crate independent of
    /// the chart crate.
    pub fn from_json(text: &str, options: Options) -> Result<Playback, String> {
        let chart = Chart::from_json(text)?;
        Playback::new(chart, options)
    }

    /// Change options while keeping the current play time. Rebuilding is cheap for the chart sizes
    /// the game uses (the runtime table is a linear pass over the notes).
    pub fn rebuild(&mut self, options: Options) -> Result<(), String> {
        let time = self.time_s;
        let chart = self.chart.clone();
        let mut next = Playback::new(chart, options)?;
        next.set_difficulty(self.difficulty);
        next.set_opponent_opacity_percent(self.opponent_opacity_percent);
        next.opponent_level = self.opponent_level;
        next.opponent_just_reflec = self.opponent_just_reflec;
        next.engine.set_opponent_level(next.opponent_level);
        next.engine
            .set_opponent_just_reflec(next.opponent_just_reflec);
        if self.legacy_scoring {
            next.set_legacy_scoring(true);
        }
        if let Some(frames) = self.ready_frames {
            next.set_ready_frames(frames)?;
        }
        next.advance_to(time)?;
        *self = next;
        Ok(())
    }

    /// Change only the rendered flight path, preserving simulation state and input history.
    pub fn set_fall_mode(&mut self, fall_mode: FallMode) -> Result<(), String> {
        if self.options.fall_mode == fall_mode {
            return Ok(());
        }
        for visual in &mut self.visuals {
            visual.fall_mode = fall_mode;
        }
        self.options.fall_mode = fall_mode;
        self.options.mods.straight_fall = fall_mode == FallMode::Vertical;
        self.engine.set_mods(self.options.mods);
        Ok(())
    }

    pub fn set_difficulty(&mut self, difficulty: rbchart::Difficulty) {
        self.difficulty = difficulty;
        if let Engine::Game(sim) = &mut self.engine {
            sim.set_difficulty(difficulty);
        }
        self.judge_zones = self
            .engine
            .judge_zones()
            .into_iter()
            .map(crate::scene::SceneJudgeZone::from)
            .collect();
        self.judge_outlines = self
            .engine
            .judge_outlines()
            .into_iter()
            .map(crate::scene::SceneJudgeOutline::from)
            .collect();
    }

    pub fn set_opponent_opacity_percent(&mut self, percent: u8) {
        self.opponent_opacity_percent = percent.min(100);
        self.options.show_opponent = self.opponent_opacity_percent > 0;
    }

    pub fn opponent_opacity_percent(&self) -> u8 {
        self.opponent_opacity_percent
    }

    pub fn set_opponent_level(&mut self, level: u8) -> Result<(), String> {
        self.opponent_level = level.clamp(1, 10);
        self.engine.set_opponent_level(self.opponent_level);
        if self.time_s == self.first_time() {
            self.restart()?;
        }
        Ok(())
    }

    pub fn opponent_level(&self) -> u8 {
        self.opponent_level
    }

    pub fn set_infinite_just_reflec(&mut self, enabled: bool) -> Result<(), String> {
        self.infinite_just_reflec = enabled;
        self.options.mods.infinite_just_reflec = enabled;
        self.engine.set_infinite_just_reflec(enabled);
        if self.time_s == self.first_time() {
            self.restart()?;
        }
        Ok(())
    }

    pub fn infinite_just_reflec(&self) -> bool {
        self.infinite_just_reflec
    }

    /// Pre-19-mod replay compatibility: ignore mod score multipliers and restore the 9999 cap.
    pub fn set_legacy_scoring(&mut self, legacy: bool) {
        self.legacy_scoring = legacy;
        self.engine.set_legacy_scoring(legacy);
    }

    pub fn legacy_scoring(&self) -> bool {
        self.legacy_scoring
    }

    pub fn set_opponent_just_reflec(&mut self, enabled: bool) {
        self.opponent_just_reflec = enabled;
        self.engine.set_opponent_just_reflec(enabled);
    }

    pub fn opponent_just_reflec(&self) -> bool {
        self.opponent_just_reflec
    }

    /// The READY component finishes before the chart clock leaves -150.
    /// The transport can seek through this interval without stepping the simulation.
    pub fn set_ready_frames(&mut self, frames: i32) -> Result<(), String> {
        let frames = frames.max(0);
        if self.ready_frames == Some(frames) {
            return Ok(());
        }
        let at_start = self.time_s == self.first_time();
        self.ready_frames = Some(frames);
        if at_start {
            self.restart()?;
        } else {
            self.advance_to(self.time_s)?;
        }
        Ok(())
    }

    fn presentation_frames(&self) -> Option<i32> {
        self.ready_frames
            .filter(|_| self.options.mode != Mode::Preview)
    }

    pub fn ready_tick(&self) -> Option<i32> {
        let duration = self.presentation_frames()?;
        let frame = frame_at_time(self.time_s);
        let remaining = i64::from(self.first_frame.min(-CHART_PREROLL_FRAMES)) - i64::from(frame);
        (remaining > 0 && remaining <= i64::from(duration)).then(|| duration - remaining as i32)
    }

    /// /: the stage display clock advances while the chart is parked for READY.
    pub(crate) fn stage_tick(&self) -> i32 {
        frame_at_time(self.time_s)
            .saturating_sub(self.first_frame())
            .max(0)
    }

    /// : the first visible line update is 2%, and the 50th reaches 100%.
    pub fn judge_line_entry_percent(&self) -> u8 {
        if self.presentation_frames().is_none() {
            return 100;
        }
        ((self.stage_tick().min(49) + 1) * 2) as u8
    }

    pub fn accepts_input_at(&self, time_s: f64) -> bool {
        !self.presentation_frames().is_some_and(|frames| frames > 0)
            || time_s >= time_at_frame(self.first_frame.min(-CHART_PREROLL_FRAMES))
    }

    /// Advance the cursor to `time_s` seconds. Values outside the playable span are clamped.
    pub fn advance_to(&mut self, time_s: f64) -> Result<(), String> {
        self.advance_to_with_input(time_s, None)
    }

    /// Advance the cursor to `time_s` seconds, feeding pointer events to the simulation.
    ///
    /// Every event whose due step lies in `(current, target]` is applied in its step; events
    /// due later stay queued in `input`. Seeking backwards rebuilds the engine and resets the
    /// tracker, since contact state from before the seek is meaningless. Input only reaches
    /// [`Mode::Game`]; AutoPlay and Preview ignore it.
    pub fn advance_to_with_input(
        &mut self,
        time_s: f64,
        mut input: Option<&mut PointerTracker>,
    ) -> Result<(), String> {
        if !time_s.is_finite() {
            return Ok(());
        }
        let time_s = time_s.clamp(self.first_time(), self.end_time());
        let target = frame_at_time(time_s).clamp(self.first_frame - 1, self.end_frame);
        if target < self.engine.frame() {
            self.reset_engine();
            if let Some(tracker) = input.as_deref_mut() {
                tracker.reset();
            }
        }
        self.engine.step_to(
            target,
            &self.runtime,
            self.options.player_side == 2,
            &mut self.motion,
            input,
        )?;
        self.time_s = time_s;
        self.refresh_visual_events();
        Ok(())
    }

    /// Go back to the first playable frame.
    pub fn restart(&mut self) -> Result<(), String> {
        self.reset_engine();
        self.advance_to(self.first_time())
    }

    fn reset_engine(&mut self) {
        self.engine = Engine::build(
            &self.runtime,
            self.first_frame,
            self.options.mode,
            self.options.gauge_mode,
            self.options.judge_area(),
            self.options.mods,
            self.chart_duration_s,
        );
        self.engine.set_opponent_level(self.opponent_level);
        self.engine
            .set_infinite_just_reflec(self.infinite_just_reflec);
        self.engine
            .set_opponent_just_reflec(self.opponent_just_reflec);
        if self.legacy_scoring {
            self.engine.set_legacy_scoring(true);
        }
        self.set_difficulty(self.difficulty);
        self.motion.clear();
        self.point_events.fill(None);
        self.point_event_cursor = 0;
        self.timing.reset();
        self.impact_pool = Default::default();
    }

    /// Set the viewer transport multiplier used by the scene and opponent guide line.
    /// Simulation remains on the authoritative 60 Hz chart clock.
    pub fn set_speed(&mut self, speed: f32) {
        if speed.is_finite() && speed > 0.0 {
            self.visual_speed = speed.clamp(0.05, 8.0);
        }
    }

    fn refresh_visual_events(&mut self) {
        let mode = self.options.mode;
        let events = self.engine.judgement_events();
        for (offset, event) in events[self.point_event_cursor..].iter().enumerate() {
            self.timing.push(event, mode);
            let note = self.runtime.note(event.note_index);
            if note.is_local() || self.options.shows_opponent() {
                self.impact_pool
                    .insert(self.point_event_cursor + offset, event, note);
            }
            let kept = match event.kind {
                rbsim::EventKind::PointKeep => true,
                rbsim::EventKind::PointMiss => false,
                _ => continue,
            };
            self.point_events[event.note_index]
                .get_or_insert_with(Vec::new)
                .push((kept, event.frame));
        }
        self.point_event_cursor = events.len();
    }

    /// Run from the first frame to the end without sampling the clock. Used by the determinism
    /// check and the native `rbviewer-hash` helper.
    pub fn run_to_end(&mut self) -> Result<Option<u64>, String> {
        self.advance_to(self.end_time())?;
        Ok(self.hash())
    }

    /// Judgement hash of the current game-mode state. `None` in preview mode.
    pub fn hash(&self) -> Option<u64> {
        self.engine.judgement_hash()
    }

    /// Cached timing-deviation summary of the current run (reset whenever the engine resets).
    pub fn timing_summary(&self) -> TimingSummary {
        self.timing.summary()
    }

    /// Calibration eligibility derived from this run's summary plus the caller's knowledge of
    /// whether song audio drove the clock and whether the run was contaminated mid-way.
    pub fn calibration_status(&self, audio_driven: bool, contaminated: bool) -> CalibrationStatus {
        calibration(&self.timing_summary(), audio_driven, contaminated)
    }

    pub(crate) fn hud_gauges(&self) -> [i32; 3] {
        self.engine.players().map_or([0; 3], |[local, rival]| {
            [
                local.clear_display,
                local.display_gauge,
                rival.display_gauge,
            ]
        })
    }

    pub(crate) fn timing_tracker(&self) -> &TimingTracker {
        &self.timing
    }

    pub(crate) fn display_speed(&self) -> f32 {
        self.visual_speed
    }

    pub fn game_state(&self) -> Option<GameState> {
        let Engine::Game(sim) = &self.engine else {
            return None;
        };
        let players = sim.players();
        Some(GameState {
            frame: self.engine.frame(),
            score: [players[0].score, players[1].score],
            score_target: [players[0].score_target(), players[1].score_target()],
            display_score: [players[0].display_score, players[1].display_score],
            combo: [players[0].combo, players[1].combo],
            max_combo: [players[0].max_combo, players[1].max_combo],
            judgement_units: [sim.player_units(0), sim.player_units(1)],
            reflec_launches: [players[0].reflec_launches, players[1].reflec_launches],
            reflec_limit: [players[0].reflec_limit, players[1].reflec_limit],
            gauge: [players[0].gauge, players[1].gauge],
            life: [players[0].life, players[1].life],
            achievement: players[0].achievement(),
            opponent_achievement: players[1].achievement(),
            // Non-zero gauge rules clear while the HARD life is still positive (both
            // players in dual play); the CLEAR gauge uses the difficulty-adjusted 7000
            // threshold (/).
            normal_clear: if sim.mod_failure().is_some() {
                false
            } else if self.options.gauge_mode.is_hard() {
                if self.options.player_side == 2 {
                    players.iter().all(|side| side.life.current > 0)
                } else {
                    players[0].life.current > 0
                }
            } else {
                players[0].clear_basis_points(self.difficulty) >= 7000
            },
            mod_failure: sim.mod_failure(),
            counters: [players[0].counters, players[1].counters],
            events: self.engine.judgement_events().len(),
            hash: self.engine.judgement_hash().unwrap_or_default(),
            timing: self.timing_summary(),
        })
    }

    pub fn mod_failure(&self) -> Option<rbsim::ModFailure> {
        self.engine.mod_failure()
    }

    /// Serialize the deterministic report for one simulation player. Preview has no judgement
    /// state and therefore returns None.
    pub fn run_report_json(&self, player_index: u8) -> Result<Option<String>, String> {
        let Engine::Game(sim) = &self.engine else {
            return Ok(None);
        };
        let index = usize::from(player_index);
        let player = sim
            .players()
            .get(index)
            .ok_or("player_index must be 0 or 1")?;
        let score_multiplier = if index == 0 {
            self.options.mods.score_multiplier()
        } else {
            1.0
        };
        let report = rbsim::RunReport::build(
            &self.chart,
            player,
            sim.log().events(),
            player_index,
            sim.player_units(index),
            self.options.mode == Mode::Auto,
            score_multiplier,
        )?;
        #[derive(serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Summary<'a> {
            #[serde(flatten)]
            report: rbsim::RunReport,
            player_side: u8,
            clear: bool,
            chart_hash: String,
            difficulty: &'a str,
            seed: u32,
            hi_speed: f32,
            gauge: &'static str,
            fall_mode: &'static str,
            judge_area_percent: u16,
            show_opponent: bool,
            chart_analysis: rbchart::analysis::ChartFeatures,
            timing: Option<crate::TimingSummary>,
            unranked: bool,
            #[serde(skip_serializing_if = "rbsim::ModsSnapshot::is_empty")]
            mods: rbsim::ModsSnapshot,
            #[serde(skip_serializing_if = "Option::is_none")]
            failure_reason: Option<&'static str>,
        }
        let chart_json = self.chart.to_json().map_err(|error| error.to_string())?;
        serde_json::to_string(&Summary {
            report,
            player_side: self.options.player_side,
            clear: if index == 0 {
                self.game_state().is_some_and(|state| state.normal_clear)
            } else if self.options.gauge_mode.is_hard() {
                player.life.current > 0
            } else {
                player.clear_basis_points(self.difficulty) >= 7000
            },
            chart_hash: format!("fnv1a:{:016x}", fnv1a(chart_json.as_bytes())),
            difficulty: self.difficulty.key(),
            seed: self.options.seed,
            hi_speed: self.options.hi_speed,
            gauge: self.options.gauge_mode.as_str(),
            fall_mode: self.options.fall_mode.as_str(),
            judge_area_percent: self.options.judge_area_percent,
            show_opponent: self.options.show_opponent,
            chart_analysis: rbchart::analysis::analyze_chart(&self.chart)?,
            timing: (index == 0 && self.options.mode == Mode::Game).then(|| self.timing.summary()),
            unranked: self.options.mode == Mode::Auto || self.options.mods.autoplay,
            mods: self.options.mods.to_snapshot(),
            failure_reason: sim.mod_failure().map(rbsim::ModFailure::as_str),
        })
        .map(Some)
        .map_err(|error| format!("run report serialization: {error}"))
    }

    pub fn chart(&self) -> &Chart {
        &self.chart
    }

    pub fn info(&self) -> &ChartInfo {
        &self.info
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    pub fn options(&self) -> Options {
        self.options
    }

    pub fn mode(&self) -> Mode {
        self.options.mode
    }

    /// 只读预测下一步判定对 `touches[touch_index]` 这次新按下的结果
    /// （见 [`rbsim::Sim::probe_local_press`]）；Preview 与无法保证精确的情形返回 `None`。
    pub fn probe_local_press(
        &self,
        touches: &[rbsim::Touch],
        touch_index: usize,
        due_frame: i32,
    ) -> Option<rbsim::LocalPressProbe> {
        match &self.engine {
            Engine::Game(sim) => sim.probe_local_press(touches, touch_index, due_frame),
            Engine::Preview(_) => None,
        }
    }

    /// 模拟引擎当前已进入的逻辑步（与 `frame()` 的演出帧区分：READY/预滚期间二者不同）。
    pub fn logic_frame(&self) -> i32 {
        self.engine.frame()
    }

    pub fn frame(&self) -> i32 {
        if let Some(frames) = self
            .presentation_frames()
            .filter(|_| self.time_s < time_at_frame(self.first_frame))
        {
            let frame = frame_at_time(self.time_s);
            if frames > 0 {
                frame.max(self.first_frame.min(-CHART_PREROLL_FRAMES))
            } else {
                frame
            }
        } else {
            self.engine.frame()
        }
    }

    pub fn time_s(&self) -> f64 {
        self.time_s
    }

    /// Position of the cursor inside the current logic step, in `[0, 1)`.
    ///
    /// A display faster than 60 Hz presents the same step on two or three consecutive
    /// frames (165 Hz distributes them 2/3/3), which shows as judder on moving objects.
    /// The scene extractor adds this fraction times the step velocity to the float position
    /// so motion stays continuous between logic steps. Exact step times snap to zero, so
    /// verification captures keep their bit-exact integer coordinates.
    pub fn step_fraction(&self) -> f32 {
        let scaled = self.time_s * LOGIC_HZ + 1e-9;
        let fraction = scaled - scaled.floor();
        if fraction < 1e-4 {
            0.0
        } else {
            fraction as f32
        }
    }

    pub fn first_frame(&self) -> i32 {
        match self.presentation_frames() {
            // Normal stage without a modal. The imported READY timeline
            // follows the stage setup while the song clock is still parked.
            Some(frames) if frames > 0 => self
                .first_frame
                .min(-CHART_PREROLL_FRAMES)
                .saturating_sub(frames)
                .saturating_sub(STAGE_ENTRY_FRAMES),
            Some(_) => self.first_frame.min(-120),
            None => self.first_frame,
        }
    }

    pub fn end_frame(&self) -> i32 {
        self.end_frame
    }

    pub fn first_time(&self) -> f64 {
        time_at_frame(self.first_frame())
    }

    pub fn end_time(&self) -> f64 {
        time_at_frame(self.end_frame)
    }

    pub fn duration_s(&self) -> f64 {
        self.end_time() - self.first_time()
    }

    /// Canonical chart duration for ramp rate mods (chart.length, or the fallback used when 0).
    pub fn chart_duration_s(&self) -> f64 {
        self.chart_duration_s
    }

    /// Judgement events produced so far. Game and AutoPlay use the same log; Preview has none.
    /// The front end polls this after each `advance_to` to drive hit sounds.
    pub fn judgement_events(&self) -> &[rbsim::JudgementEvent] {
        self.engine.judgement_events()
    }

    /// Object onsets per equal-width bin over `[first_time, end_time]`.
    ///
    /// The transport timeline draws this directly, so the density always describes the same
    /// runtime table the renderer and judgement use (reflections included). Objects outside the
    /// playable window are clamped into the edge bins; `bins` must be non-zero.
    pub fn note_density(&self, bins: usize) -> Vec<u32> {
        assert!(bins > 0, "density needs at least one bin");
        let first = self.first_time();
        let span = (self.end_time() - first).max(1e-9);
        let mut counts = vec![0u32; bins];
        for note in self.runtime.notes() {
            let t = time_at_frame(note.arrival());
            let index = ((t - first) / span * bins as f64).floor();
            let index = index.clamp(0.0, (bins - 1) as f64) as usize;
            counts[index] += 1;
        }
        counts
    }
}

fn compute_end_frame(chart: &Chart, runtime: &Runtime, first_frame: i32) -> i32 {
    let length_frames = rbsim::runtime::frames_from_millis(i64::from(chart.length));
    let mut last = length_frames;
    for note in runtime.notes() {
        last = last.max(note.arrival() + note.body_frames() + 120);
    }
    (last + 60).max(first_frame + 60)
}

#[cfg(test)]
mod tests;
