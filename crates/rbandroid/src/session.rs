//! One play session: a loaded song, the playback cursor driven by the clock model, pointer
//! input and the audio sink. Owned by the render thread; the JNI bridge only sends commands.
//!
//! Chart time runs from `-LEAD_S` (silence) to the chart end. Every touch is converted to chart
//! time through the same clock model the cursor uses, so a touch is judged in the logic step in
//! which it physically happened, not the one in which the render thread happened to read it.

use rbsim::Grade;
use rbtime::{Anchor, ClockModel, MonotonicNs};
use rbviewer_core::layout::{playfield_to_logical_fit, Fit};
use rbviewer_core::{
    Mode, Options, Playback, PointerAction, PointerEvent, PointerTracker, Scene, DEFAULT_SEED,
};

use crate::input::{RawTouch, TouchAction};
use crate::song::LoadedSong;

/// Silence before the song starts; chart time is negative until then.
pub const LEAD_S: f64 = 2.0;
/// Arcade gauge ceiling (`rbsim::score` clamps to this value).
pub const GAUGE_MAX: i32 = 500;

/// What the session needs from an audio output. Implementations: [`SilentSink`] and, once the
/// audio crate is wired in, the real mixer/output pair.
pub trait AudioSink {
    /// Queue a judgement sound effect at the given linear gain. Silent sinks ignore it.
    fn trigger_sfx(&self, key: &str, gain: f32) {
        let _ = (key, gain);
    }
    /// Start a keyed looping effect (long-note keeps); re-keying an active loop is a no-op.
    fn loop_sfx(&self, loop_id: &str, key: &str, gain: f32) {
        let _ = (loop_id, key, gain);
    }
    /// Release one keyed loop (plays out the current iteration); unknown ids are ignored.
    fn release_sfx_loop(&self, loop_id: &str) {
        let _ = loop_id;
    }
    /// Drop every keyed loop at once (session end/restart).
    fn release_all_sfx_loops(&self) {}
    fn sample_rate(&self) -> u32;
    /// Start (or restart) playback from the beginning; returns the first clock anchor.
    fn begin(&mut self, now_ns: MonotonicNs) -> Anchor;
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

impl SilentSink {
    pub fn new(rate: u32) -> SilentSink {
        SilentSink { rate }
    }
}

impl AudioSink for SilentSink {
    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn begin(&mut self, now_ns: MonotonicNs) -> Anchor {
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

pub struct Session {
    playback: Playback,
    tracker: PointerTracker,
    clock: ClockModel,
    audio: Box<dyn AudioSink>,
    phase: Phase,
    surface: (u32, u32),
    /// Chart time from the clock model, including the lead-in that lies before the playable
    /// span (`Playback::advance_to` clamps its own cursor, so it cannot report this).
    chart_t: Option<f64>,
    telemetry: TouchTelemetry,
    sfx: SfxConfig,
    /// Number of judgement events already scanned for sound triggers.
    sfx_cursor: usize,
    /// Active hold keeps keyed by note index: (frame the keep started, frame the body ends).
    /// Drives both the keep loop sfx and the persistent KEEP caption. Approximation: the
    /// original's exact keep-caption window is not established; this uses the successful-hold
    /// interval from the head hit to the body end plus a small slack.
    active_holds: std::collections::HashMap<usize, (i32, i32)>,
    /// Chart identity kept for the debug dump (the playback owns the chart itself).
    title: String,
    artist: String,
    difficulty: String,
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

/// Nearest judgement-ring x of the arcade layout. The rings sit at x = 128/384/640 on both
/// halves (mirrored), so the candidates are the same set on either side of the centre line.
fn snap_to_judge_ring(x: i32) -> i32 {
    [128i32, 384, 640]
        .iter()
        .min_by_key(|ring| (**ring - x).abs())
        .copied()
        .unwrap_or(x)
}

impl Session {
    pub fn new(
        loaded: LoadedSong,
        player_side: u8,
        hi_speed: f32,
        audio: Box<dyn AudioSink>,
    ) -> Result<Session, String> {
        // Dual play (player_side 2) shows both halves — they are both touch-driven — and the
        // arcade dual rule locks HI-SPEED at 1x (docs/tech-profile.md).
        let dual = player_side == 2;
        let options = Options {
            seed: DEFAULT_SEED,
            player_side,
            show_opponent: dual,
            mode: Mode::Game,
            hi_speed: if dual { 1.0 } else { hi_speed },
        };
        let mut playback = Playback::new(loaded.chart, options)?;
        playback.advance_to(playback.first_time());
        let clock = ClockModel::new(audio.sample_rate(), LEAD_S);
        Ok(Session {
            playback,
            tracker: PointerTracker::new(),
            clock,
            audio,
            phase: Phase::Ready,
            surface: (1, 1),
            chart_t: None,
            telemetry: TouchTelemetry::default(),
            sfx: SfxConfig::default(),
            sfx_cursor: 0,
            active_holds: std::collections::HashMap::new(),
            title: loaded.summary.title,
            artist: loaded.summary.artist,
            difficulty: loaded.summary.difficulty,
        })
    }

    pub fn set_surface(&mut self, width: u32, height: u32) {
        self.surface = (width.max(1), height.max(1));
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Whether the opponent half is part of the presentation (dual play drives both halves).
    pub fn shows_opponent(&self) -> bool {
        self.playback.options().shows_opponent()
    }

    /// Current chart time (seconds; negative during the lead-in). `-LEAD_S` before play.
    pub fn chart_time(&self) -> f64 {
        self.chart_t.unwrap_or(-LEAD_S)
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
    pub fn target_point(&self, index: usize) -> (i32, i32) {
        self.playback.runtime().note(index).target_point()
    }

    /// Chart time at which object `index` arrives.
    pub fn arrival_time_s(&self, index: usize) -> f64 {
        rbviewer_core::time_at_frame(self.playback.runtime().note(index).arrival())
    }

    /// Start from the beginning (also from `Ended`), or resume from `Paused`.
    pub fn play(&mut self, now_ns: MonotonicNs) {
        match self.phase {
            Phase::Paused => self.resume(now_ns),
            Phase::Ready => {
                let anchor = self.audio.begin(now_ns);
                self.clock.anchor(anchor);
                self.phase = Phase::Playing;
            }
            Phase::Ended => {
                self.playback.restart();
                self.tracker.reset();
                self.clock.reset();
                self.sfx_cursor = 0;
                self.active_holds.clear();
                self.audio.release_all_sfx_loops();
                let anchor = self.audio.begin(now_ns);
                self.clock.anchor(anchor);
                self.phase = Phase::Playing;
            }
            Phase::Playing => {}
        }
    }

    pub fn pause(&mut self) {
        if self.phase == Phase::Playing {
            self.audio.pause();
            self.audio.release_all_sfx_loops();
            self.phase = Phase::Paused;
        }
    }

    pub fn resume(&mut self, now_ns: MonotonicNs) {
        if self.phase != Phase::Paused {
            return;
        }
        let chart_frames = ((self.chart_time() + LEAD_S) * f64::from(self.audio.sample_rate()))
            .round()
            .max(0.0) as u64;
        let anchor = self.audio.resume(now_ns, chart_frames);
        // The song resumes at a different position than the monotonic clock predicts, so the
        // model is rebuilt from this anchor instead of smoothing it in.
        self.clock.reset();
        self.clock.anchor(anchor);
        self.phase = Phase::Playing;
    }

    /// Back to `Ready` at the first frame; the next `play` starts over.
    pub fn stop(&mut self) {
        self.audio.stop();
        self.audio.release_all_sfx_loops();
        self.playback.restart();
        self.tracker.reset();
        self.clock.reset();
        self.sfx_cursor = 0;
        self.active_holds.clear();
        self.chart_t = None;
        self.phase = Phase::Ready;
    }

    /// Queue a decoded touch. Presses outside the playfield are ignored; releases are always
    /// forwarded (clamped) so a pointer that leaves the field cannot stay held.
    pub fn push_touch(&mut self, raw: RawTouch) {
        if self.phase != Phase::Playing {
            return;
        }
        let (width, height) = self.surface;
        // Must match the renderer's fit — the shell sets WidthFirst on phones.
        let logical = playfield_to_logical_fit(raw.x, raw.y, width, height, Fit::WidthFirst);
        let (x, y) = match logical {
            Some(point) => point,
            None if raw.action == TouchAction::Up => (
                raw.x.clamp(0.0, 767.0) as i32,
                raw.y.clamp(0.0, 1359.0) as i32,
            ),
            None => return,
        };
        let Some(time_s) = self
            .clock
            .chart_time(raw.event_time_ns.max(0) as MonotonicNs)
        else {
            return;
        };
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
        // Timing telemetry: how many logic steps late the render thread saw this event relative
        // to the step it belongs to (0 = in time). Summarised every 64 events for A3 calibration.
        let lag = self
            .playback
            .frame()
            .saturating_sub(event.due_frame())
            .max(0);
        self.telemetry.record(lag);
        self.tracker.push(event);
    }

    /// User calibration offset in milliseconds; applied live, mid-run included.
    pub fn set_user_offset_ms(&mut self, ms: i32) {
        self.clock.set_user_offset_s(f64::from(ms) / 1000.0);
    }

    /// Live-update the judgement sound configuration (volumes double as on/off switches).
    pub fn set_sfx_config(&mut self, sfx: SfxConfig) {
        self.sfx = sfx;
    }

    /// Scan new judgement events: trigger sounds for the local player and maintain the
    /// active-hold table that drives keep loops and the KEEP caption.
    ///
    /// Sound policy (approximations marked, since the original's exact mixing is unknown):
    /// - tap/slide/head hits: graded one-shot hit_just/great/good, plus hit_correct on JUST;
    /// - long-note heads additionally open the `long_on` accent and the keyed `long_loop`
    ///   voice when the family ships them (exported arcade families do);
    /// - switch-point keeps replay the graded one-shot (the families ship no point sound);
    /// - a TickMiss/PointMiss or the tail ends the keep and releases the loop.
    ///
    /// Misses themselves stay silent — the absence is the feedback.
    fn sound_new_judgements(&mut self) {
        use rbsim::{EventKind, Grade};
        let frame_now = self.playback.frame();
        let note_meta = |index: usize| {
            self.playback.runtime().notes().get(index).map(|note| {
                (
                    note.kind.is_long(),
                    // body_frames covers both shapes: lol_frames for plain longs, the last
                    // switch point for switch longs (their lol_frames can be empty).
                    note.arrival() + note.body_frames() + 4,
                    note.body_frames(),
                )
            })
        };
        let events = self.playback.judgement_events().to_vec();
        for event in events.iter().skip(self.sfx_cursor) {
            if event.player != 0 {
                continue;
            }
            let hit_key = match event.grade {
                Grade::Just => Some("hit_just"),
                Grade::Great => Some("hit_great"),
                Grade::Good => Some("hit_good"),
                _ => None,
            };
            match event.kind {
                EventKind::Hit => {
                    if let Some(key) = hit_key {
                        if self.sfx.hit_gain > 0.0 {
                            self.audio.trigger_sfx(key, self.sfx.hit_gain);
                        }
                        if event.grade == Grade::Just && self.sfx.correct_gain > 0.0 {
                            self.audio.trigger_sfx("hit_correct", self.sfx.correct_gain);
                        }
                    }
                    if let Some((is_long, end_frame, _)) = note_meta(event.note_index) {
                        if is_long && hit_key.is_some() {
                            let loop_id = format!("keep{}", event.note_index);
                            if self.sfx.hit_gain > 0.0 {
                                self.audio.trigger_sfx("long_on", self.sfx.hit_gain);
                                self.audio
                                    .loop_sfx(&loop_id, "long_loop", self.sfx.hit_gain * 0.8);
                            }
                            self.active_holds
                                .insert(event.note_index, (event.frame, end_frame));
                        }
                    }
                }
                EventKind::PointKeep => {
                    // Switch points grade with the ordinary hit windows (B table): replay the
                    // graded one-shot (the families ship no dedicated point sound). The keep
                    // loop and caption continue; a point never ends them.
                    if let Some(key) = hit_key {
                        if self.sfx.hit_gain > 0.0 {
                            self.audio.trigger_sfx(key, self.sfx.hit_gain);
                        }
                        if event.grade == Grade::Just && self.sfx.correct_gain > 0.0 {
                            self.audio.trigger_sfx("hit_correct", self.sfx.correct_gain);
                        }
                    }
                }
                EventKind::TickKeep => {
                    // Extend nothing; the end frame already covers the body. The loop and the
                    // caption live as long as the entry stays in the table.
                    let _ = frame_now;
                }
                EventKind::TickMiss | EventKind::PointMiss => {
                    // Neither ends the body: tick misses only occur for a missed head (which
                    // has no loop), and a missed switch point lets the body continue into its
                    // next segment (K51). The final point's time-based expiry ends the loop.
                    let _ = frame_now;
                }
                EventKind::TailKeep | EventKind::TailMiss => {
                    if self.active_holds.remove(&event.note_index).is_some() {
                        self.audio
                            .release_sfx_loop(&format!("keep{}", event.note_index));
                        if event.kind == EventKind::TailKeep && self.sfx.hit_gain > 0.0 {
                            self.audio.trigger_sfx("long_end", self.sfx.hit_gain);
                        }
                    }
                }
                EventKind::HeadMiss | EventKind::AutoMiss => {
                    self.active_holds.remove(&event.note_index);
                }
            }
        }
        self.sfx_cursor = events.len();
        // Time-based expiry: the tail event can be absent when the keep broke silently, so
        // entries also die at their body end frame.
        let expired: Vec<usize> = self
            .active_holds
            .iter()
            .filter(|(_, (_, end))| frame_now > *end)
            .map(|(index, _)| *index)
            .collect();
        for index in expired {
            self.active_holds.remove(&index);
            self.audio.release_sfx_loop(&format!("keep{index}"));
        }
    }

    /// Feed new audio anchors, map `now_ns` (CLOCK_MONOTONIC) to chart time and step the simulation.
    pub fn advance(&mut self, now_ns: MonotonicNs) {
        if self.phase != Phase::Playing {
            return;
        }
        if let Some(anchor) = self.audio.latest_anchor() {
            self.clock.anchor(anchor);
        }
        let Some(t) = self.clock.chart_time(now_ns) else {
            return;
        };
        self.chart_t = Some(t);
        self.playback
            .advance_to_with_input(t, Some(&mut self.tracker));
        self.sound_new_judgements();
        if t >= self.playback.end_time() {
            self.phase = Phase::Ended;
        }
    }

    pub fn scene(&self) -> Scene {
        self.playback.scene()
    }

    /// Full-fidelity snapshot for visual debugging: the playback inputs (they fully determine
    /// the deterministic scene), the chart time, and every visible object with its runtime
    /// entry/target points. A host-side replay with the same inputs must reproduce the same
    /// positions bit for bit; any mismatch means the device is not running the inputs it
    /// reports, and any match means remaining visual differences are in the renderer alone.
    pub fn debug_json(&self) -> String {
        let options = self.playback.options();
        let scene = self.playback.scene();
        let notes: Vec<serde_json::Value> = scene
            .notes
            .iter()
            .map(|n| {
                let runtime = self.playback.runtime().notes().get(n.index as usize);
                serde_json::json!({
                    "index": n.index,
                    "x": n.x,
                    "y": n.y,
                    "c0": n.c0,
                    "top": n.top,
                    "local": n.local,
                    "kind": n.kind,
                    "head_done": n.head_done,
                    "waiting": n.waiting,
                    "entry": runtime.map(|note| note.entry),
                    "target": runtime.map(|note| note.target_point()),
                    "final_slot": runtime.map(|note| note.final_slot),
                    "route_side": runtime.map(|note| note.route_side),
                })
            })
            .collect();
        serde_json::json!({
            "title": self.title,
            "artist": self.artist,
            "difficulty": self.difficulty,
            "player_side": options.player_side,
            "seed": options.seed,
            "hi_speed": options.hi_speed,
            "mode": options.mode.as_str(),
            "show_opponent": options.show_opponent,
            "chart_time": (self.chart_time() * 1_000_000.0).round() / 1_000_000.0,
            "playback_frame": self.playback.frame(),
            "surface": [self.surface.0, self.surface.1],
            "notes": notes,
        })
        .to_string()
    }

    /// Snapshot for the HUD, in the JSON shape the Kotlin side parses.
    pub fn state_json(&self) -> String {
        let state = self.playback.game_state();
        let counters = state.as_ref().map(|s| s.counters[0]).unwrap_or([0; 5]);
        // One head judgement per object; KEEP counts long-note ticks, not objects.
        let judged = counters[Grade::Just.index()]
            + counters[Grade::Great.index()]
            + counters[Grade::Good.index()]
            + counters[Grade::Miss.index()];
        // Every object the local player judges, reflected and generated ones included.
        let local_objects = self
            .playback
            .runtime()
            .notes()
            .iter()
            .filter(|note| note.is_local())
            .count();
        // Recent local head judgements for the judgement-text overlay. The Kotlin side anchors
        // the text at the three judgement-line slots, so each entry carries the object's target
        // slot x, not the hit position. The window covers one HUD poll (30 frames at 20 Hz);
        // consumers deduplicate by (frame, note_index).
        //
        // Display mapping is an approximation: hits flash their grade, head/auto/tail misses
        // flash MISS, and tick/point misses never flash — the original's exact text policy per
        // event kind is not established (docs/tech-profile.md lists judgement windows only).
        let frame_now = self.playback.frame();
        let mut judgements: Vec<serde_json::Value> = self
            .playback
            .judgement_events()
            .iter()
            .filter(|event| event.player == 0)
            .filter(|event| frame_now - event.frame < 30)
            .filter_map(|event| {
                use rbsim::EventKind;
                let grade = match event.kind {
                    EventKind::Hit => event.grade.as_str(),
                    EventKind::HeadMiss | EventKind::AutoMiss | EventKind::TailMiss => "MISS",
                    _ => return None,
                };
                let target = self
                    .playback
                    .runtime()
                    .notes()
                    .get(event.note_index)
                    .map(|note| (note.target_point(), note.route_side));
                let ((target_x, target_y), route_side) = target.unwrap_or(((-1, -1), 1));
                if target_x < 0 {
                    return None;
                }
                // The flash anchors at the judgement-line points, not at the object: outer-lane
                // objects report at the nearest ring (the arcade's three circles sit at x =
                // 128/384/640 mirrored per half). Lane-guide beams keep the object's true target.
                let target_x = snap_to_judge_ring(target_x);
                // The caption zone sits between the judgement line and the judgement-point
                // rings. The client anchors inside it given both edges: the line and the aux
                // (ring) line of the note's half — the target y alone is ambiguous because it
                // equals the ring for top objects but the line itself for bottom ones.
                let (line_y, aux_y) = self
                    .playback
                    .runtime()
                    .notes()
                    .get(event.note_index)
                    .map(|note| {
                        (
                            note.geo.judge_line(route_side),
                            note.geo.aux_line(route_side),
                        )
                    })
                    .unwrap_or((target_y, target_y));
                Some(serde_json::json!({
                    "frame": event.frame,
                    "note": event.note_index,
                    "grade": grade,
                    "x": target_x,
                    "y": target_y,
                    "line_y": line_y,
                    "aux_y": aux_y,
                }))
            })
            .collect();
        // The arcade flashes one text per judgement point even when several objects are judged
        // there on the same frame: later duplicates of the same (x, y, frame) drop. A repeat on
        // a *later* frame is a separate flash and stays.
        let mut seen_points = std::collections::HashSet::new();
        judgements.retain(|entry| {
            let key = (
                entry["x"].as_i64(),
                entry["y"].as_i64(),
                entry["frame"].as_i64(),
            );
            seen_points.insert(key)
        });
        // Persistent KEEP captions for active holds (longs and switch longs): one per object,
        // anchored at its judgement-ring slot like the grade flashes.
        let keeps: Vec<serde_json::Value> = self
            .active_holds
            .keys()
            .filter_map(|index| {
                let note = self.playback.runtime().notes().get(*index)?;
                let (target_x, target_y) = note.target_point();
                Some(serde_json::json!({
                    "note": index,
                    "x": snap_to_judge_ring(target_x),
                    "y": target_y,
                    "line_y": note.geo.judge_line(note.route_side),
                    "aux_y": note.geo.aux_line(note.route_side),
                }))
            })
            .collect();
        serde_json::json!({
            "phase": self.phase,
            "playing": self.phase == Phase::Playing,
            "ended": self.phase == Phase::Ended,
            "t": (self.chart_time() * 1000.0).round() / 1000.0,
            "frame": self.playback.frame(),
            "score": state.as_ref().map(|s| s.score[0]).unwrap_or(0),
            "combo": state.as_ref().map(|s| s.combo[0]).unwrap_or(0),
            "max_combo": state.as_ref().map(|s| s.max_combo[0]).unwrap_or(0),
            "gauge": state.as_ref().map(|s| s.gauge[0]).unwrap_or(0),
            "gauge_max": GAUGE_MAX,
            "just": counters[Grade::Just.index()],
            "great": counters[Grade::Great.index()],
            "good": counters[Grade::Good.index()],
            "keep": counters[Grade::Keep.index()],
            "miss": counters[Grade::Miss.index()],
            // Judged heads so far; reflections the opponent sends back can push this past
            // `total`, which counts the chart's own local objects.
            "objects": judged,
            "total": local_objects,
            "judgements": judgements,
            "keeps": keeps,
        })
        .to_string()
    }
}
