//! One play session: a loaded song, the playback cursor driven by the clock model, pointer
//! input and the audio sink. Owned by the simulation thread; the JNI bridge only sends commands.
//!
//! Chart time runs from the silent lead-in to the chart end. Every touch is converted to chart
//! time through the same clock model the cursor uses, so a touch is judged in the logic step in
//! which it physically happened, not the one in which the render thread happened to read it.

use rbsim::Grade;
use rbtime::{Anchor, ClockModel, MonotonicClock, MonotonicNs, SystemMonotonic};
use rbviewer_core::layout::{Fit, PlayfieldPerspective, PlayfieldProjection, PlayfieldView};
use rbviewer_core::playback::{
    CollectionDisplay, BUILTIN_READY_FRAMES, CHART_PREROLL_FRAMES, STAGE_ENTRY_FRAMES,
};
use rbviewer_core::replay::{validate_trace_for_chart, InputTrace, TraceEvent};
use rbviewer_core::{
    time_at_frame, CaptionRows, LocalSoundFrames, Mode, Options, Playback, PointerAction,
    PointerEvent, PointerTracker, Scene, AUDIO_OFFSET_MAX_MS, AUDIO_OFFSET_MIN_MS, DEFAULT_SEED,
};

use crate::input::{RawTouch, TouchAction};
use crate::song::LoadedSong;

mod sfx;
mod state;

#[cfg(test)]
mod tests;

use sfx::{PrevoicedSound, ScheduledSfx, SfxTelemetry};
pub use sfx::{SoundOutcome, SoundSide};

/// Frames of the failed-play shutter (`gmparts/shutter`) before the result screen.
/// sets the fail flag and the 120-frame shutter keeps its last pose.
pub const FAILED_SHUTTER_FRAMES: i32 = 118;

/// Default lead for a chart starting at or after the ordinary preroll. Imported
/// READY clips and earlier chart onsets can give a session a different lead.
pub const LEAD_S: f64 = (STAGE_ENTRY_FRAMES + BUILTIN_READY_FRAMES + CHART_PREROLL_FRAMES) as f64
    / rbviewer_core::LOGIC_HZ;

/// Arcade gauge ceiling (`rbsim::score` clamps to this value).
pub const GAUGE_MAX: i32 = 500;

/// Resolve the playback tempo map and pitch policy for a play mod set.
pub fn tempo_for_mods(
    mods: rbsim::Mods,
    chart_duration_s: f64,
) -> (rbtime::TempoMap, rbaudio::PitchMode) {
    let Some(rate) = mods.rate else {
        return (rbtime::TempoMap::identity(), rbaudio::PitchMode::Preserve);
    };
    let pitch = match rate.pitch {
        rbsim::PitchMode::Preserve => rbaudio::PitchMode::Preserve,
        rbsim::PitchMode::FollowRate => rbaudio::PitchMode::FollowRate,
    };
    let tempo = match rate.kind {
        rbsim::RateKind::WindUp | rbsim::RateKind::WindDown => rbtime::TempoMap::linear_ramp(
            f64::from(rate.initial),
            f64::from(rate.final_rate),
            chart_duration_s,
        ),
        _ => rbtime::TempoMap::constant(f64::from(rate.rate)),
    };
    (tempo, pitch)
}

/// What the session needs from an audio output. Implementations: [`SilentSink`] and, once the
/// audio crate is wired in, the real mixer/output pair.
pub trait AudioSink {
    /// Queue a judgement sound effect at the given linear gain; returns whether the output's
    /// bank holds `key`. Silent sinks have no bank and return false.
    fn trigger_sfx(&self, key: &str, gain: f32) -> bool {
        let _ = (key, gain);
        false
    }
    /// Queue a one-shot at a stream frame. Real sinks use the mixer timeline; simple sinks
    /// retain the immediate behavior so portable tests can observe the trigger.
    fn schedule_sfx(&self, key: &str, gain: f32, stream_frame: u64) -> bool {
        let _ = stream_frame;
        self.trigger_sfx(key, gain)
    }
    /// Start a keyed looping effect (long-note keeps); re-keying an active loop is a no-op.
    fn loop_sfx(&self, loop_id: &str, key: &str, gain: f32) {
        let _ = (loop_id, key, gain);
    }
    fn schedule_loop_sfx(&self, loop_id: &str, key: &str, gain: f32, stream_frame: u64) {
        let _ = stream_frame;
        self.loop_sfx(loop_id, key, gain);
    }
    /// Release one keyed loop (plays out the current iteration); unknown ids are ignored.
    fn release_sfx_loop(&self, loop_id: &str) {
        let _ = loop_id;
    }
    fn release_sfx_loop_at(&self, loop_id: &str, stream_frame: u64) {
        let _ = stream_frame;
        self.release_sfx_loop(loop_id);
    }
    /// Whether this sink's stream position actually drives the chart clock. Real device audio
    /// reports true; silent and recorder sinks keep the monotonic fallback and report false.
    fn drives_clock(&self) -> bool {
        false
    }
    /// Silence or restore the song without affecting sound effects.
    fn set_song_muted(&self, muted: bool) {
        let _ = muted;
    }
    /// Install or clear synthesized Nightcore drum beats aligned to `lead_s` and `tempo`.
    fn set_nightcore_beats(&self, beats: &[(f64, u8)], lead_s: f64, tempo: rbtime::TempoMap) {
        let _ = (beats, lead_s, tempo);
    }
    /// Drop every keyed loop at once (session end/restart).
    fn release_all_sfx_loops(&self) {}
    /// Buffer underrun/overrun callbacks the sink's output stream has seen; silent sinks 0.
    fn xruns(&self) -> u64 {
        0
    }
    fn sample_rate(&self) -> u32;
    /// Install the song at frame 0 without advancing output.
    fn prepare(&mut self);
    /// Start advancing from frame 0 after all pre-scheduled effects are queued; returns the
    /// first clock anchor.
    fn start(&mut self, now_ns: MonotonicNs) -> Anchor;
    /// The newest anchor since the last call, if the output reported one.
    fn latest_anchor(&self) -> Option<Anchor>;
    fn pause(&mut self);
    /// Resume from the paused position; `chart_frames` is the stream frame the song resumes at.
    fn resume(&mut self, now_ns: MonotonicNs, chart_frames: u64) -> Anchor;
    fn stop(&mut self);
}

/// No audio device or no audio file: the monotonic clock is the authority and the chart runs at
/// the nominal rate from an anchor placed at the play instant.
pub struct SilentSink {
    rate: u32,
}

/// Presentation toggle of the opponent half. Dual play overrides this at the call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpponentVisibility {
    Shown,
    Hidden,
}

impl OpponentVisibility {
    fn is_shown(self) -> bool {
        self == Self::Shown
    }
}

/// Whether the engine judges chart objects automatically instead of from touch input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoPlay {
    On,
    Off,
}

impl AutoPlay {
    fn is_on(self) -> bool {
        self == Self::On
    }
}

/// Portable play-session configuration shared by the render thread, tests and the JNI loader.
#[derive(Debug, Clone, Copy)]
pub struct SessionSetup {
    pub player_side: u8,
    pub hi_speed: f32,
    pub gauge_mode: rbsim::GaugeMode,
    pub opponent: OpponentVisibility,
    pub opponent_opacity_percent: u8,
    pub rival_sfx_enabled: bool,
    pub autoplay: AutoPlay,
    pub infinite_just_reflec: bool,
    pub opponent_level: u8,
    pub opponent_just_reflec: bool,
    pub judge_area_percent: u16,
    pub audio_offset_ms: i32,
    pub fall_mode: rbviewer_core::FallMode,
    pub ready_frames: i32,
    pub mods: rbsim::Mods,
}

impl SilentSink {
    pub fn new(rate: u32) -> SilentSink {
        SilentSink { rate }
    }
}

impl AudioSink for SilentSink {
    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn prepare(&mut self) {}

    fn start(&mut self, now_ns: MonotonicNs) -> Anchor {
        Anchor {
            monotonic_ns: now_ns,
            audio_frames: 0,
        }
    }

    fn latest_anchor(&self) -> Option<Anchor> {
        None
    }

    fn pause(&mut self) {}

    fn resume(&mut self, now_ns: MonotonicNs, chart_frames: u64) -> Anchor {
        Anchor {
            monotonic_ns: now_ns,
            audio_frames: chart_frames,
        }
    }

    fn stop(&mut self) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Ready,
    Playing,
    Paused,
    Ended,
}

/// Hit/correct judgement sound configuration, shared with the JNI layer.
///
/// `hit_gain <= 0` mutes the percussive tap sound (hit_just/great/good by grade);
/// `correct_gain <= 0` mutes the 正解音 accent layered on JUST hits. Keys map to decoded PCM
/// installed through `nativeInstallHitSfx`; a missing or undecodable file simply never sounds.
#[derive(Debug, Clone, Copy)]
pub struct SfxConfig {
    pub hit_gain: f32,
    pub correct_gain: f32,
}

impl Default for SfxConfig {
    fn default() -> Self {
        // Off until Kotlin installs files and the user enables them in settings.
        SfxConfig {
            hit_gain: 0.0,
            correct_gain: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct FinishedResult {
    collection: Option<super::collection::CollectionResult>,
    opponent_rate: rbsim::score::ResultRate,
    rate: rbsim::score::ResultRate,
    normal_clear: bool,
    started_ns: MonotonicNs,
    entrance_skipped: bool,
}

// waits for the 40-step transition, then waits 60 more steps.
pub(crate) const RESULT_ENTRANCE_LEAD: i32 = 40 + 60;
const MAX_TRACE_EVENTS: usize = 100_000;

pub struct Session {
    playback: Playback,
    collection: Option<super::collection::SavedCollection>,
    tracker: PointerTracker,
    input_trace: Vec<TraceEvent>,
    input_trace_complete: bool,
    replay_events: Option<Vec<PointerEvent>>,
    clock: ClockModel,
    lead_s: f64,
    audio: Box<dyn AudioSink>,
    phase: Phase,
    result: Option<FinishedResult>,
    surface: (u32, u32),
    perspective: PlayfieldPerspective,
    /// Chart time from the clock model, including the lead-in that lies before the playable
    /// span (`Playback::advance_to` clamps its own cursor, so it cannot report this).
    chart_t: Option<f64>,
    render_scene: Option<Scene>,
    touch_lag: TouchTelemetry,
    /// Counters this session reports into; the process-wide instance in production, an isolated
    /// one in tests so parallel cases cannot read each other's samples.
    metrics: &'static crate::telemetry::Telemetry,
    touch_samples: TouchSamples,
    sfx_telemetry: SfxTelemetry,
    sfx: SfxConfig,
    rival_sfx_enabled: bool,
    scheduled_sfx: Vec<ScheduledSfx>,
    /// Local chart attacks for the manual-mode rival yield gate; `None` in AutoPlay.
    local_sound_frames: Option<LocalSoundFrames>,
    /// Frame of the newest dynamic rival reflection one-shot (one attack per frame).
    reflection_sfx_frame: std::cell::Cell<i32>,
    /// Number of judgement events already scanned for sound triggers.
    sfx_cursor: usize,
    /// One-shot dedupe for the current local judgement frame. Simultaneous chord objects and
    /// a head with a same-frame switch point sound once per voice, matching the viewer.
    local_sfx_frame: std::cell::Cell<i32>,
    local_sfx_mask: std::cell::Cell<u16>,
    /// 独立于真实判定的预发声去重状态；预测未兑现时不能吞掉真实同帧命中。
    prevoice_sfx_frame: std::cell::Cell<i32>,
    prevoice_sfx_mask: std::cell::Cell<u16>,
    /// 真实 Down 阶段已提前发声的本地命中；真实判定步据此跳过重复发声。
    prevoiced: Vec<PrevoicedSound>,
    /// The next real DAC anchor after a start/resume rebases instead of smoothing away the
    /// difference from the nominal write-head estimate.
    rebase_clock_on_anchor: bool,
    /// Effective judgement area scale of this load, echoed in the HUD snapshot so the result
    /// screen can mark a run played at a non-arcade area.
    judge_area_percent: u16,
    /// Active hold keeps keyed by note index: (frame the keep started, frame the body ends).
    /// Drives keep loop sounds and the persistent switch caption. Ordinary hold captions
    /// follow contact in the simulation, including release grace and late re-grabs.
    active_holds: std::collections::HashMap<usize, (i32, i32)>,
    /// Chart identity kept for the debug dump (the playback owns the chart itself).
    title: String,
    artist: String,
    difficulty: String,
    /// Number of chart objects the local player judges. Fixed for the loaded chart.
    local_objects: usize,
    /// Current user audio offset in milliseconds (clamped to the shared ±300 range).
    user_offset_ms: i32,
    /// Offset baseline of the active run; `None` in Ready (no run started yet).
    run_offset_ms: Option<i32>,
    /// Offset changed (or audio source changed) while the run was live: calibration disabled.
    timing_contaminated: bool,
    /// Whether the sink's stream drove the chart clock for this session.
    audio_driven: bool,
    opponent_level: u8,
}

/// Running statistics of touch-to-step latency, logged periodically.
#[derive(Debug, Default)]
struct TouchTelemetry {
    events: u64,
    lag_sum: u64,
    lag_max: i32,
}

impl TouchTelemetry {
    fn record(&mut self, lag: i32) {
        self.events += 1;
        self.lag_sum += u64::try_from(lag.max(0)).unwrap_or(0);
        self.lag_max = self.lag_max.max(lag);
        let first = self.events == 1;
        if first || self.events.is_multiple_of(64) {
            let window = if first { 1 } else { 64 };
            let avg = self.lag_sum as f64 / f64::from(window);
            log::info!(
                target: "rbtelemetry",
                "touch lag over last {window} events: avg {avg:.1} steps, max {} step(s)",
                self.lag_max
            );
            self.lag_sum = 0;
            self.lag_max = 0;
        }
    }
}

/// Pointer events queued for `touch_to_step` telemetry, keyed by the logic step that owns them.
///
/// Fixed capacity: telemetry must never allocate or grow the input path, so a full queue drops
/// the newest sample instead of the event (the touch itself is already in the tracker).
const TOUCH_SAMPLE_CAPACITY: usize = 8;

#[derive(Debug, Default)]
struct TouchSamples {
    entries: [(i32, u128); TOUCH_SAMPLE_CAPACITY],
    len: usize,
}

impl TouchSamples {
    /// Queue a sample: `due_frame` is the step that owes the event, `event_time_ns` its
    /// hardware timestamp.
    fn push(&mut self, due_frame: i32, event_time_ns: u128) {
        if self.len < TOUCH_SAMPLE_CAPACITY {
            self.entries[self.len] = (due_frame, event_time_ns);
            self.len += 1;
        }
    }

    /// Record the wall-clock latency of the touches consumed by the steps `(from, to]` that
    /// `advance` just entered. `to > from` is required: without a step no event is consumed,
    /// and an event already past its due step (late arrival) is only consumed by the next step
    /// that actually runs.
    fn drain_consumed(&mut self, to: i32, now_ns: u128, metrics: &crate::telemetry::Telemetry) {
        let mut kept = 0;
        for index in 0..self.len {
            let (due_frame, event_time_ns) = self.entries[index];
            if due_frame <= to {
                let elapsed = now_ns.saturating_sub(event_time_ns);
                metrics.record_touch_to_step_ms(elapsed as f64 / 1_000_000.0);
            } else {
                self.entries[kept] = (due_frame, event_time_ns);
                kept += 1;
            }
        }
        self.len = kept;
    }

    fn clear(&mut self) {
        self.len = 0;
    }
}

impl Session {
    pub fn new(
        loaded: LoadedSong,
        player_side: u8,
        hi_speed: f32,
        audio: Box<dyn AudioSink>,
    ) -> Result<Session, String> {
        Self::with_ready(loaded, player_side, hi_speed, audio, BUILTIN_READY_FRAMES)
    }

    pub fn with_ready(
        loaded: LoadedSong,
        player_side: u8,
        hi_speed: f32,
        audio: Box<dyn AudioSink>,
        ready_frames: i32,
    ) -> Result<Session, String> {
        Self::with_audio(loaded, player_side, hi_speed, ready_frames, |_| audio)
    }

    pub fn with_audio(
        loaded: LoadedSong,
        player_side: u8,
        hi_speed: f32,
        ready_frames: i32,
        make_audio: impl FnOnce(f64) -> Box<dyn AudioSink>,
    ) -> Result<Session, String> {
        Self::with_audio_gauge(
            loaded,
            player_side,
            hi_speed,
            rbsim::GaugeMode::Standard,
            OpponentVisibility::Shown,
            AutoPlay::Off,
            rbsim::JUDGE_AREA_DEFAULT_PERCENT,
            ready_frames,
            make_audio,
        )
    }

    /// Same as [`Session::with_audio`] with an explicit gauge rule (`request +0x434`).
    /// The rule is a play option: HARD is selectable on every difficulty.
    /// `show_opponent` is the player's presentation toggle; dual play ignores it and keeps
    /// both halves visible because both are touch-driven. `autoplay` switches the engine to
    /// the all-JUST AutoPlay mode: input is ignored and neither the result nor the Just
    /// Collection record is persisted, since machine play must not write scores.
    #[allow(
        clippy::too_many_arguments,
        reason = "JNI play requests carry independent chart, presentation, gauge, and timing options"
    )]
    pub fn with_audio_gauge(
        loaded: LoadedSong,
        player_side: u8,
        hi_speed: f32,
        gauge_mode: rbsim::GaugeMode,
        opponent: OpponentVisibility,
        autoplay: AutoPlay,
        judge_area_percent: u16,
        ready_frames: i32,
        make_audio: impl FnOnce(f64) -> Box<dyn AudioSink>,
    ) -> Result<Session, String> {
        Self::with_setup(
            loaded,
            SessionSetup {
                player_side,
                hi_speed,
                gauge_mode,
                opponent,
                opponent_opacity_percent: u8::from(opponent.is_shown()) * 100,
                rival_sfx_enabled: true,
                autoplay,
                infinite_just_reflec: false,
                opponent_level: 10,
                opponent_just_reflec: true,
                judge_area_percent,
                audio_offset_ms: 0,
                fall_mode: rbviewer_core::FallMode::Arcade,
                ready_frames,
                mods: rbsim::Mods::default(),
            },
            make_audio,
        )
    }

    /// Build a session from the portable setup struct. The user audio offset is clamped to the
    /// shared ±300 ms range and applied to the clock before the first play, so the initial
    /// lead-in, scheduled effects and touch timestamps all share the same offset.
    pub fn with_setup(
        loaded: LoadedSong,
        setup: SessionSetup,
        make_audio: impl FnOnce(f64) -> Box<dyn AudioSink>,
    ) -> Result<Session, String> {
        Self::with_setup_tempo(loaded, setup, |lead_s, _tempo, _pitch, _muted| {
            make_audio(lead_s)
        })
    }

    /// Same as [`Session::with_setup`], but hands the resolved tempo map, pitch policy and mute
    /// state to the sink factory so device audio follows rate mods and mute from the start.
    pub fn with_setup_tempo(
        loaded: LoadedSong,
        setup: SessionSetup,
        make_audio: impl FnOnce(f64, rbtime::TempoMap, rbaudio::PitchMode, bool) -> Box<dyn AudioSink>,
    ) -> Result<Session, String> {
        let SessionSetup {
            player_side,
            hi_speed,
            gauge_mode,
            opponent,
            opponent_opacity_percent,
            rival_sfx_enabled,
            autoplay,
            infinite_just_reflec,
            opponent_level,
            opponent_just_reflec,
            judge_area_percent,
            audio_offset_ms,
            fall_mode,
            ready_frames,
            mods,
        } = setup;
        let mut mods = mods;
        if fall_mode == rbviewer_core::FallMode::Vertical {
            mods.straight_fall = true;
        }
        if infinite_just_reflec {
            mods.infinite_just_reflec = true;
        }
        if autoplay.is_on() {
            mods.autoplay = true;
        }
        mods.validate()?;
        let mode = if mods.autoplay {
            Mode::Auto
        } else {
            Mode::Game
        };
        let fall_mode = if mods.straight_fall {
            rbviewer_core::FallMode::Vertical
        } else {
            fall_mode
        };
        let infinite_just_reflec = mods.infinite_just_reflec;
        let audio_offset_ms = audio_offset_ms.clamp(AUDIO_OFFSET_MIN_MS, AUDIO_OFFSET_MAX_MS);
        // Normal play keeps the arcade's two-sided presentation. creates both
        // `jr_gauge_tubu` and `jr_gauge_rival`, and creates the YOU/RIVAL score
        // actors before choosing the 1P or 2P variant. Solo play can hide the upper half
        // with the show-opponent setting; dual play drives both halves from touch, so they
        // are always part of the presentation. AutoPlay is presentation-neutral: the machine
        // still judges both halves, but the solo display toggle gates the drawing exactly
        // like normal play.
        // The arcade dual rule locks HI-SPEED at 1x (docs/tech-profile.md).
        let dual = player_side == 2;
        let options = Options {
            seed: DEFAULT_SEED,
            player_side,
            show_opponent: opponent.is_shown() || dual,
            mode,
            fall_mode,
            hi_speed: if dual { 1.0 } else { hi_speed },
            gauge_mode,
            judge_area_percent,
            mods,
        };
        let mut playback = Playback::new(loaded.chart, options)?;
        playback.set_opponent_opacity_percent(if dual { 100 } else { opponent_opacity_percent });
        playback.set_infinite_just_reflec(infinite_just_reflec)?;
        playback.set_opponent_level(opponent_level)?;
        playback.set_opponent_just_reflec(opponent_just_reflec);
        playback.set_ready_frames(ready_frames)?;
        if let Some(difficulty) = crate::song::parse_difficulty(&loaded.summary.difficulty) {
            playback.set_difficulty(difficulty);
        }
        let (tempo, pitch) = tempo_for_mods(mods, playback.chart_duration_s());
        playback.advance_to(playback.first_time())?;
        let lead_s = -playback.first_time();
        let local_sound_frames = if options.mode != Mode::Auto {
            Some(LocalSoundFrames::collect(&playback)?)
        } else {
            None
        };
        let scheduled_sfx = sfx::build_scheduled_sfx(&playback, local_sound_frames.as_ref())?;
        let local_objects = playback
            .runtime()
            .notes()
            .iter()
            .filter(|note| note.is_local())
            .count();
        let audio = make_audio(lead_s, tempo, pitch, mods.muted);
        audio.set_song_muted(mods.muted);
        let audio_driven = audio.drives_clock();
        let mut clock = ClockModel::new(audio.sample_rate(), lead_s).with_tempo(tempo);
        clock.set_user_offset_s(f64::from(audio_offset_ms) / 1000.0);
        Ok(Session {
            playback,
            collection: None,
            tracker: PointerTracker::new(),
            input_trace: Vec::new(),
            input_trace_complete: true,
            replay_events: None,
            clock,
            lead_s,
            audio,
            phase: Phase::Ready,
            result: None,
            surface: (1, 1),
            perspective: PlayfieldPerspective::default(),
            chart_t: None,
            render_scene: None,
            touch_lag: TouchTelemetry::default(),
            metrics: &crate::telemetry::TELEMETRY,
            touch_samples: TouchSamples::default(),
            sfx_telemetry: SfxTelemetry::default(),
            sfx: SfxConfig::default(),
            rival_sfx_enabled,
            scheduled_sfx,
            local_sound_frames,
            reflection_sfx_frame: std::cell::Cell::new(i32::MIN),
            sfx_cursor: 0,
            local_sfx_frame: std::cell::Cell::new(i32::MIN),
            local_sfx_mask: std::cell::Cell::new(0),
            prevoice_sfx_frame: std::cell::Cell::new(i32::MIN),
            prevoice_sfx_mask: std::cell::Cell::new(0),
            prevoiced: Vec::new(),
            rebase_clock_on_anchor: false,
            judge_area_percent,
            active_holds: std::collections::HashMap::new(),
            title: loaded.summary.title,
            artist: loaded.summary.artist,
            difficulty: loaded.summary.difficulty,
            local_objects,
            user_offset_ms: audio_offset_ms,
            run_offset_ms: None,
            timing_contaminated: false,
            audio_driven,
            opponent_level: opponent_level.clamp(1, 10),
        })
    }

    pub fn load_collection(
        &mut self,
        path: std::path::PathBuf,
        other: Option<&std::path::Path>,
        display: CollectionDisplay,
    ) {
        match super::collection::SavedCollection::load(path, other, display, &self.playback) {
            Ok(saved) => {
                self.playback
                    .set_collection_record(&saved.record, saved.display);
                self.collection = Some(saved);
            }
            Err(error) => log::warn!("cannot load Just Collection record: {error}"),
        }
    }

    pub fn set_surface(&mut self, width: u32, height: u32) {
        self.surface = (width.max(1), height.max(1));
    }

    pub fn set_perspective(&mut self, perspective: PlayfieldPerspective) {
        self.perspective = perspective.sanitized();
    }

    /// Logical/surface projection matching `Renderer::playfield_projection` (WidthFirst fit,
    /// dual-play 2D fallback, landscape letterbox rule).
    fn playfield_projection(&self) -> PlayfieldProjection {
        let effective = PlayfieldPerspective {
            enabled: self.perspective.enabled && self.player_side() != 2,
            ..self.perspective
        };
        PlayfieldView {
            width: self.surface.0,
            height: self.surface.1,
            fit: Fit::WidthFirst,
            perspective: effective,
        }
        .projection()
    }

    pub fn set_rival_sfx_enabled(&mut self, enabled: bool) {
        self.rival_sfx_enabled = enabled;
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn player_side(&self) -> u8 {
        self.playback.options().player_side
    }

    pub fn difficulty(&self) -> &str {
        &self.difficulty
    }

    /// Whether the opponent half is part of the presentation (dual play drives both halves).
    pub fn shows_opponent(&self) -> bool {
        self.playback.options().shows_opponent()
    }

    /// Transport time in seconds, including the silent lead-in, imported READY clip and the
    /// user audio offset that the clock subtracts from the audio position.
    pub fn chart_time(&self) -> f64 {
        self.chart_t.unwrap_or_else(|| {
            let tempo = self.clock.tempo();
            if tempo.is_identity() {
                -self.lead_s - self.clock.user_offset_s()
            } else {
                tempo.chart_at_real_from(-self.lead_s, -self.clock.user_offset_s())
            }
        })
    }

    pub fn first_time(&self) -> f64 {
        self.playback.first_time()
    }

    /// Touches queued but not yet applied to a step.
    pub fn pending_touches(&self) -> usize {
        self.tracker.pending_len()
    }

    /// Index of the first object on the local player's side.
    pub fn first_local_note(&self) -> Option<usize> {
        self.playback
            .runtime()
            .notes()
            .iter()
            .position(|note| note.is_local())
    }

    /// Where object `index` reaches its judge line, in logical pixels.
    pub fn target_point(&self, index: usize) -> Result<(i32, i32), String> {
        self.playback.runtime().note(index).target_point()
    }

    /// Chart time at which object `index` arrives.
    pub fn arrival_time_s(&self, index: usize) -> f64 {
        rbviewer_core::time_at_frame(self.playback.runtime().note(index).arrival())
    }

    /// Buffer underrun/overrun callbacks the sink has reported since the stream opened.
    pub fn audio_xruns(&self) -> u64 {
        self.audio.xruns()
    }

    /// Start from the beginning (also from `Ended`), or resume from `Paused`.
    pub fn play(&mut self, now_ns: MonotonicNs) -> Result<(), String> {
        match self.phase {
            Phase::Paused => self.resume(now_ns),
            Phase::Ready => {
                self.reset_replay_tracker();
                self.input_trace.clear();
                self.input_trace_complete = true;
                self.prevoiced.clear();
                self.prevoice_sfx_frame.set(i32::MIN);
                self.prevoice_sfx_mask.set(0);
                self.audio.prepare();
                self.install_nightcore_beats();
                self.schedule_autoplay_sfx();
                let anchor = self.audio.start(now_ns);
                self.clock.anchor(anchor);
                self.rebase_clock_on_anchor = true;
                self.phase = Phase::Playing;
                self.run_offset_ms = Some(self.user_offset_ms);
                self.timing_contaminated = false;
            }
            Phase::Ended => {
                self.result = None;
                self.playback.restart()?;
                self.touch_samples.clear();
                self.reset_replay_tracker();
                self.input_trace.clear();
                self.input_trace_complete = true;
                self.clock.reset();
                self.chart_t = None;
                self.sfx_cursor = 0;
                self.reflection_sfx_frame.set(i32::MIN);
                self.local_sfx_frame.set(i32::MIN);
                self.local_sfx_mask.set(0);
                self.prevoiced.clear();
                self.prevoice_sfx_frame.set(i32::MIN);
                self.prevoice_sfx_mask.set(0);
                self.active_holds.clear();
                self.audio.release_all_sfx_loops();
                self.audio.prepare();
                self.install_nightcore_beats();
                self.schedule_autoplay_sfx();
                let anchor = self.audio.start(now_ns);
                self.clock.anchor(anchor);
                self.rebase_clock_on_anchor = true;
                self.phase = Phase::Playing;
                self.run_offset_ms = Some(self.user_offset_ms);
                self.timing_contaminated = false;
            }
            Phase::Playing => {}
        }
        Ok(())
    }

    fn install_nightcore_beats(&self) {
        let is_nightcore = self
            .playback
            .options()
            .mods
            .rate
            .is_some_and(|rate| rate.kind == rbsim::RateKind::Nightcore);
        if is_nightcore {
            let beats = self
                .playback
                .runtime()
                .nightcore_beats(self.playback.end_frame());
            self.audio
                .set_nightcore_beats(&beats, self.lead_s, self.clock.tempo());
        } else {
            self.audio
                .set_nightcore_beats(&[], self.lead_s, self.clock.tempo());
        }
    }

    pub fn pause(&mut self) {
        if self.phase == Phase::Playing {
            self.audio.pause();
            // The mixer writes silence and freezes its output position while paused, so
            // active and scheduled keyed loops resume on the same frame after resume.
            self.prevoiced.clear();
            self.prevoice_sfx_frame.set(i32::MIN);
            self.prevoice_sfx_mask.set(0);
            self.phase = Phase::Paused;
        }
    }

    pub fn resume(&mut self, now_ns: MonotonicNs) {
        if self.phase != Phase::Paused {
            return;
        }
        let stream_frames = (self.clock.stream_time_for_chart(self.chart_time())
            * f64::from(self.audio.sample_rate()))
        .round()
        .max(0.0) as u64;
        let anchor = self.audio.resume(now_ns, stream_frames);
        // The song resumes at a different position than the monotonic clock predicts, so the
        // model is rebuilt from this anchor instead of smoothing it in.
        self.clock.reset();
        self.clock.anchor(anchor);
        self.rebase_clock_on_anchor = true;
        self.prevoiced.clear();
        self.prevoice_sfx_frame.set(i32::MIN);
        self.prevoice_sfx_mask.set(0);
        self.phase = Phase::Playing;
    }

    /// Back to `Ready` at the first frame; the next `play` starts over.
    pub fn stop(&mut self) -> Result<(), String> {
        self.audio.stop();
        self.audio.release_all_sfx_loops();
        self.playback.restart()?;
        self.tracker.reset();
        self.touch_samples.clear();
        self.input_trace.clear();
        self.input_trace_complete = true;
        self.clock.reset();
        self.rebase_clock_on_anchor = false;
        self.sfx_cursor = 0;
        self.reflection_sfx_frame.set(i32::MIN);
        self.local_sfx_frame.set(i32::MIN);
        self.local_sfx_mask.set(0);
        self.prevoiced.clear();
        self.prevoice_sfx_frame.set(i32::MIN);
        self.prevoice_sfx_mask.set(0);
        self.active_holds.clear();
        self.chart_t = None;
        self.phase = Phase::Ready;
        self.result = None;
        self.run_offset_ms = None;
        self.timing_contaminated = false;
        Ok(())
    }

    /// Load a saved frame-level input trace so the next play reproduces it deterministically.
    /// Replays are read-only and never become new score records.
    pub fn begin_replay(&mut self, trace: &InputTrace) -> Result<(), String> {
        validate_trace_for_chart(self.playback.chart(), &self.difficulty, trace, true)?;
        self.replay_events = Some(
            trace
                .events
                .iter()
                .map(|event| event.to_pointer())
                .collect(),
        );
        self.reset_replay_tracker();
        self.prevoiced.clear();
        self.prevoice_sfx_frame.set(i32::MIN);
        self.prevoice_sfx_mask.set(0);
        Ok(())
    }

    fn reset_replay_tracker(&mut self) {
        if let Some(events) = &self.replay_events {
            self.tracker.reset();
            for event in events {
                self.tracker.push(*event);
            }
        } else {
            self.tracker.reset();
        }
    }

    /// Queue a decoded touch. Presses outside the playfield are ignored; releases are always
    /// forwarded (clamped) so a pointer that leaves the field cannot stay held.
    pub fn push_touch(&mut self, raw: RawTouch) {
        if self.phase != Phase::Playing || self.replay_events.is_some() {
            return;
        }
        let proj = self.playfield_projection();
        let (x, y) = match raw.action {
            TouchAction::Down => match proj.pixel_to_logical(raw.x, raw.y) {
                Some(point) => point,
                None => return,
            },
            TouchAction::Move | TouchAction::Up => proj.pixel_to_logical_clamped(raw.x, raw.y),
        };
        let Some(time_s) = self
            .clock
            .chart_time(raw.event_time_ns.max(0) as MonotonicNs)
        else {
            return;
        };
        if !self.playback.accepts_input_at(time_s) {
            return;
        }
        let action = match raw.action {
            TouchAction::Down => PointerAction::Down,
            TouchAction::Move => PointerAction::Move,
            TouchAction::Up => PointerAction::Up,
        };
        let event = PointerEvent {
            pointer: raw.pointer.max(0) as u32,
            action,
            x,
            y,
            time_s,
        };
        if self.playback.options().mode == Mode::Game
            && !self.playback.options().mods.unranked()
            && self.input_trace_complete
        {
            if self.input_trace.len() >= MAX_TRACE_EVENTS {
                self.input_trace_complete = false;
            } else {
                self.input_trace.push(TraceEvent::from_pointer(event));
            }
        }
        // Timing telemetry: how many logic steps late the render thread saw this event relative
        // to the step it belongs to (0 = in time). Summarised every 64 events for A3 calibration.
        let lag = self
            .playback
            .frame()
            .saturating_sub(event.due_frame())
            .max(0);
        self.touch_lag.record(lag);
        // Phase 0 baseline: the sampling floor this event waits for, the wall-clock latency of
        // draining it out of the input queue (`CLOCK_MONOTONIC`, not the frame's vsync stamp),
        // and the hardware timestamp the consuming step will be measured from.
        let due_frame = event.due_frame();
        let event_time_ns = u128::try_from(raw.event_time_ns.max(0)).unwrap_or(0);
        self.metrics
            .record_touch_due_wait_ms((time_at_frame(due_frame) - event.time_s) * 1000.0);
        self.metrics.record_touch_to_queue_ms(
            SystemMonotonic.now_ns().saturating_sub(event_time_ns) as f64 / 1_000_000.0,
        );
        if self.playback.options().mode == Mode::Game {
            // AutoPlay judges by itself and never consumes the tracker, so only manual play can
            // report a touch-to-step latency.
            self.touch_samples.push(due_frame, event_time_ns);
        }
        // Phase 2C：真实按下在下一步必定命中时立刻预发声（复用模拟判定，不改判定/回放）。
        self.prevoice_down(event);
        self.tracker.push(event);
    }

    /// User calibration offset in milliseconds; applied live, mid-run included. A change while
    /// a run is Playing or Paused marks that run's timing samples as contaminated; Ready and
    /// Ended runs keep their samples clean (the next play captures the new baseline).
    pub fn set_user_offset_ms(&mut self, ms: i32) {
        let offset_ms = ms.clamp(AUDIO_OFFSET_MIN_MS, AUDIO_OFFSET_MAX_MS);
        self.clock.set_user_offset_s(f64::from(offset_ms) / 1000.0);
        self.user_offset_ms = offset_ms;
        if self
            .run_offset_ms
            .is_some_and(|baseline| baseline != offset_ms)
            && matches!(self.phase, Phase::Playing | Phase::Paused)
        {
            self.timing_contaminated = true;
        }
    }

    /// Feed new audio anchors, map `now_ns` (CLOCK_MONOTONIC) to chart time and step the simulation.
    pub fn advance(&mut self, now_ns: MonotonicNs) -> Result<(), String> {
        if self.phase != Phase::Playing {
            return Ok(());
        }
        if let Some(anchor) = self.audio.latest_anchor() {
            if self.rebase_clock_on_anchor {
                self.rebase_clock_on_anchor = false;
                self.clock.reset();
            }
            self.clock.anchor(anchor);
        }
        let Some(t) = self.clock.chart_time(now_ns) else {
            return Ok(());
        };
        // A DAC correction or a live offset change can move chart time backwards across a
        // logic-step boundary. Rewinding the cursor would rebuild the engine and discard the
        // player's input history, and returning early would stall touch consumption, sound
        // processing and the end check for the whole correction. Clamp the presented and
        // simulated time to stay monotonic instead and still run the step pipeline: the
        // simulation advances whenever the clamped time reaches a step boundary, never
        // backwards, and the clock-driven touch timestamps stay untouched.
        let t = self.chart_t.map_or(t, |last| last.max(t));
        self.chart_t = Some(t);
        let before = self.playback.frame();
        self.playback
            .advance_to_with_input(t, Some(&mut self.tracker))?;
        let after = self.playback.frame();
        // Phase 0 baseline: logic steps the cursor caught up over in this one call, and the
        // wall-clock latency of the touches those steps consumed. Reading the wall clock here
        // keeps a stale vsync timestamp from being reported as latency.
        self.metrics
            .record_sim_catchup_steps((after - before - 1).max(0) as u64);
        if after > before {
            self.touch_samples
                .drain_consumed(after, SystemMonotonic.now_ns(), self.metrics);
        }
        self.sound_new_judgements();
        let failed_out = self
            .playback
            .failed_age()
            .is_some_and(|age| age >= FAILED_SHUTTER_FRAMES);
        if t >= self.playback.end_time() || failed_out {
            self.phase = Phase::Ended;
            // No step judges past the end, so a hold still down here never sees the
            // event that ends its loop: drop every keyed loop before the result screen.
            self.active_holds.clear();
            self.audio.release_all_sfx_loops();
            self.result = self.playback.game_state().map(|state| FinishedResult {
                collection: None,
                rate: rbsim::score::ResultRate::from_achievement(state.achievement),
                opponent_rate: rbsim::score::ResultRate::from_achievement(
                    state.opponent_achievement,
                ),
                normal_clear: state.normal_clear,
                started_ns: now_ns,
                entrance_skipped: false,
            });
            // AutoPlay is machine play: every judgement is a perfect hit, so persisting the
            // Just Collection progress or the result would corrupt the player's records.
            if self.replay_events.is_none()
                && self.playback.options().mode != Mode::Auto
                && !self.playback.options().mods.unranked()
            {
                if let Some(saved) = &mut self.collection {
                    match saved.finish(&self.playback) {
                        Ok(collection) => {
                            if let Some(result) = &mut self.result {
                                result.collection = Some(collection);
                            }
                        }
                        Err(error) => log::warn!("cannot save Just Collection record: {error}"),
                    }
                    self.playback
                        .set_collection_record(&saved.record, saved.display);
                }
            }
        }
        Ok(())
    }

    /// 从 `now_ns` 到下一个 60 Hz 逻辑边界的等待时间，按真实音频时钟与当前速率映射估算，
    /// 供独立的模拟线程在精确步边界唤醒后调用 [`Session::advance`]（避免按渲染 VSync 相位
    /// 干等）。非 Playing 或尚无时钟锚点时返回 0，调用方应重新检查状态。
    pub fn next_step_wait(&self, now_ns: MonotonicNs) -> std::time::Duration {
        if self.phase != Phase::Playing {
            return std::time::Duration::ZERO;
        }
        let Some(t) = self.clock.chart_time(now_ns) else {
            return std::time::Duration::ZERO;
        };
        // `frame_at_time` 把时间向下取整到当前步；下一个逻辑边界从下一步开始。
        let next_frame = rbviewer_core::frame_at_time(t).saturating_add(1);
        let boundary_s = rbviewer_core::time_at_frame(next_frame);
        let wait_s = self.clock.wait_seconds_between(t, boundary_s);
        if !wait_s.is_finite() || wait_s <= 0.0 {
            std::time::Duration::ZERO
        } else {
            std::time::Duration::from_secs_f64(wait_s)
        }
    }

    /// 显示采样时刻（`CLOCK_MONOTONIC` 纳秒）落在当前逻辑步里的分数。
    ///
    /// 与 [`Session::advance`] 共用同一条时钟模型、与场景提取共用同一条插值算式：
    /// `sample_ns` 先换算成谱面时间，再取它在 60 Hz 逻辑步内的位置。它只决定「画到哪一刻」，
    /// 不推进游标、不跑判定。
    ///
    /// 采样时刻不在当前逻辑步内时退回 `now_ns`：落在还没推进到的下一步时，当前这步的几何
    /// 还不成立（长押的生长、反射转向前后的顶点都在步边界变），跨步外插会画错；落在过去的
    /// 步时，游标已经不在那儿了。返回 `None` 表示当前没有可用的显示采样（不在 Playing 或
    /// 时钟还没有锚点），调用方按步边界采样即可。
    pub fn display_step_fraction(
        &self,
        sample_ns: MonotonicNs,
        now_ns: MonotonicNs,
    ) -> Option<f32> {
        if self.phase != Phase::Playing {
            return None;
        }
        let now = self.clock.chart_time(now_ns)?;
        let target = self.clock.chart_time(sample_ns)?;
        // 与 `advance` 同一条规则：谱面时间只走不回，时钟修正不能把采样点甩到游标后面。
        let now = self.chart_t.map_or(now, |last| last.max(now));
        let target = self.chart_t.map_or(target, |last| last.max(target));
        let step = self.playback.logic_frame();
        let sampled = if rbviewer_core::frame_at_time(target) == step {
            target
        } else {
            now
        };
        Some(rbviewer_core::step_fraction_at(sampled))
    }

    fn persistent_keeps(&self) -> impl Iterator<Item = &rbsim::RuntimeNote> {
        self.playback.held_longs().chain(
            self.active_holds
                .keys()
                .map(|&i| self.playback.runtime().note(i))
                .filter(|note| note.is_switch_long()),
        )
    }

    fn prepare_scene(&self, scene: &mut Scene) {
        if self.phase == Phase::Ready {
            scene.ready_tick = None;
            scene.background_alpha_percent = 100;
            scene.judge_line_center_percent = 100;
            scene.judge_line_glow_percent = 100;
        }
        // Keep contact text behind scored flashes, using the settled pose rather than
        // restarting the entry animation each tick. A scored KEEP already owns its slot.
        for note in self.persistent_keeps() {
            if scene
                .captions
                .iter()
                .any(|c| c.grade == Grade::Keep && c.note == note.index)
            {
                continue;
            }
            let Ok((x, _)) = note.target_point() else {
                continue;
            };
            scene.captions.insert(
                0,
                rbviewer_core::scene::SceneCaption {
                    grade: Grade::Keep,
                    note: note.index,
                    frame: scene.frame.saturating_sub(4),
                    column: state::judge_column(x),
                    upper: note.route_side == 0,
                    top: note.top,
                },
            );
        }
    }

    pub fn scene(&self) -> Scene {
        let mut scene = self.playback.scene_with_caption_rows(CaptionRows::Merged);
        self.prepare_scene(&mut scene);
        scene
    }

    /// 生成一步场景，并复用渲染端归还的上一份 `Scene` 的 Vec 容量（模拟通道的零分配路径）。
    ///
    /// 内容与 [`Session::scene`] 逐字段相同，只是把 `spare` 里的容器交给播放层复用，
    /// 缩掉的 `SceneNote` 也留在内部备用池里，所以连续每步生产不会反复重新分配。
    pub fn scene_with_spare(&mut self, spare: Option<Scene>) -> Scene {
        let mut scene = self
            .playback
            .scene_with_caption_rows_reusing_spares(CaptionRows::Merged, spare);
        self.prepare_scene(&mut scene);
        scene
    }

    /// 以给定的步内分数提取当前逻辑步的场景（显示采样路径）。
    ///
    /// 与 [`Session::scene_with_spare`] 只差渲染采样点：游标、判定、计分、发声都不动，所以
    /// 高刷显示可以在同一个逻辑步里按自己的刷新节奏取到不同的亚步坐标。
    pub fn scene_at_fraction(&mut self, step_fraction: f32, spare: Option<Scene>) -> Scene {
        let mut scene = self.playback.scene_with_caption_rows_at_fraction(
            CaptionRows::Merged,
            spare,
            step_fraction,
        );
        self.prepare_scene(&mut scene);
        scene
    }

    pub fn render_scene(&mut self) -> &Scene {
        let previous = self.render_scene.take();
        let mut scene = self
            .playback
            .scene_with_caption_rows_reusing_spares(CaptionRows::Merged, previous);
        self.prepare_scene(&mut scene);
        self.render_scene.insert(scene)
    }

    /// The result timeline keeps its own 60 Hz clock after chart playback stops.
    pub fn result_animation(&self, now_ns: MonotonicNs) -> Option<(usize, i32)> {
        let result = self.result?;
        let tick = now_ns.saturating_sub(result.started_ns).saturating_mul(60) / 1_000_000_000;
        Some((result.rate.rank(), tick.min(i32::MAX as u128) as i32))
    }

    pub fn opponent_result_rank(&self) -> usize {
        self.result.map_or(0, |r| r.opponent_rate.rank())
    }

    /// : the ordinary result title uses the difficulty-adjusted clear gauge.
    pub fn result_is_clear(&self) -> bool {
        self.result.is_some_and(|result| result.normal_clear)
    }

    pub fn skip_result_entrance(&mut self, now_ns: MonotonicNs) {
        if let (Some((_, tick)), Some(result)) =
            (self.result_animation(now_ns), self.result.as_mut())
        {
            result.entrance_skipped |= tick >= RESULT_ENTRANCE_LEAD;
        }
    }

    pub fn result_entrance_tick(&self, result_tick: i32, frames: usize) -> i32 {
        let last = frames.saturating_sub(1).min(i32::MAX as usize) as i32;
        if self.result.is_some_and(|r| r.entrance_skipped) {
            last
        } else {
            (result_tick - RESULT_ENTRANCE_LEAD).clamp(0, last)
        }
    }
}
