//! Playback cursor: external time in, the game's 60 Hz steps out.
//!
//! The caller owns the clock. `advance_to(time)` converts the time to a logic step, rebuilds the
//! engine when seeking backwards, and steps forward until the requested step is reached. Because
//! the step depends only on the supplied time and the engine is deterministic, sampling the same
//! play at 60, 120 or 165 Hz produces exactly the same state and judgement hash.

use std::collections::HashMap;

use rbchart::Chart;
#[cfg(test)]
use rbsim::Actor;
use rbsim::Runtime;

use crate::info::ChartInfo;
use crate::{frame_at_time, time_at_frame, LOGIC_HZ};

mod capture;
mod capture_route;
pub use capture::{CaptureObs, CaptureReport};
mod collection;
pub use collection::CollectionRecord;
mod contract;
pub use contract::{GameState, Mode, Options, OptionsSnapshot, DEFAULT_SEED};
mod engine;
mod input;
mod reflec;
pub use input::{PointerAction, PointerEvent, PointerTracker};
mod scene;
mod scene_render;
use engine::Engine;
use scene_render::{MotionHistory, NoteVisual};

/// Ordinary single-player stage timings (K109/K120/K166).
pub const BUILTIN_READY_FRAMES: i32 = 131;
pub const STAGE_ENTRY_FRAMES: i32 = 74;
pub const CHART_PREROLL_FRAMES: i32 = 150;

/// A chart plus its runtime table, an engine and a time cursor.
pub struct Playback {
    chart: Chart,
    info: ChartInfo,
    options: Options,
    runtime: Runtime,
    visuals: Vec<NoteVisual>,
    engine: Engine,
    motion: MotionHistory,
    first_frame: i32,
    ready_frames: Option<i32>,
    end_frame: i32,
    time_s: f64,
    visual_speed: f32,
    point_events: HashMap<usize, Vec<(bool, i32)>>,
    point_event_cursor: usize,
    impact_pool: scene::ImpactPool,
    difficulty: rbchart::Difficulty,
    finish_beams: [[(i32, i32); 5]; 2],
}

impl Playback {
    /// Load a chart and build the runtime table. The chart is validated here even though
    /// `Chart::from_json` already validated it, so a caller that constructed a `Chart` directly
    /// cannot skip the checks.
    pub fn new(chart: Chart, options: Options) -> Result<Playback, String> {
        options.validate()?;
        let problems = chart.validate();
        if !problems.is_empty() {
            return Err(format!("chart validation failed:\n{problems}"));
        }

        let runtime =
            Runtime::build_with_speed(&chart, options.seed, options.player_side, options.hi_speed);
        let first_frame = runtime
            .notes()
            .iter()
            .map(|n| n.start_frames)
            .min()
            .unwrap_or(0)
            .min(0);
        let end_frame = compute_end_frame(&chart, &runtime, first_frame);
        let info = ChartInfo::from_chart(&chart);
        let visuals = runtime
            .notes()
            .iter()
            .map(|note| NoteVisual::new(note, runtime.bpm_at(note.arrival())))
            .collect();
        let engine = Engine::build(
            &runtime,
            first_frame,
            options.mode,
            options.gauge_mode,
            options.judge_area(),
        );
        let finish_beams = scene::finish_beam_positions(&runtime);

        let mut playback = Playback {
            chart,
            info,
            options,
            runtime,
            visuals,
            engine,
            motion: MotionHistory::default(),
            first_frame,
            ready_frames: None,
            end_frame,
            time_s: time_at_frame(first_frame),
            visual_speed: 1.0,
            point_events: HashMap::new(),
            point_event_cursor: 0,
            impact_pool: Default::default(),
            difficulty: rbchart::Difficulty::Basic,
            finish_beams,
        };
        playback.advance_to(playback.first_time());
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
        if let Some(frames) = self.ready_frames {
            next.set_ready_frames(frames);
        }
        next.advance_to(time);
        *self = next;
        Ok(())
    }

    pub fn set_difficulty(&mut self, difficulty: rbchart::Difficulty) {
        self.difficulty = difficulty;
        if let Engine::Game(sim) = &mut self.engine {
            sim.set_difficulty(difficulty);
        }
    }

    /// The READY component finishes before the chart clock leaves -150 (K109).
    /// The transport can seek through this interval without stepping the simulation.
    pub fn set_ready_frames(&mut self, frames: i32) {
        let frames = frames.max(0);
        if self.ready_frames == Some(frames) {
            return;
        }
        let at_start = self.time_s == self.first_time();
        self.ready_frames = Some(frames);
        if at_start {
            self.restart();
        } else {
            self.advance_to(self.time_s);
        }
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

    /// K120/K127: the stage display clock advances while the chart is parked for READY.
    fn stage_tick(&self) -> i32 {
        frame_at_time(self.time_s)
            .saturating_sub(self.first_frame())
            .max(0)
    }

    /// K120: the first visible line update is 2%, and the 50th reaches 100%.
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
    pub fn advance_to(&mut self, time_s: f64) {
        self.advance_to_with_input(time_s, None);
    }

    /// Advance the cursor to `time_s` seconds, feeding pointer events to the simulation.
    ///
    /// Every event whose due step lies in `(current, target]` is applied in its step; events
    /// due later stay queued in `input`. Seeking backwards rebuilds the engine and resets the
    /// tracker, since contact state from before the seek is meaningless. Input only reaches
    /// [`Mode::Game`]; AutoPlay and Preview ignore it.
    pub fn advance_to_with_input(&mut self, time_s: f64, mut input: Option<&mut PointerTracker>) {
        if !time_s.is_finite() {
            return;
        }
        let time_s = time_s.clamp(self.first_time(), self.end_time());
        let target = frame_at_time(time_s).clamp(self.first_frame - 1, self.end_frame);
        if target < self.engine.frame() {
            self.reset_engine();
            if let Some(tracker) = input.as_deref_mut() {
                tracker.reset();
            }
        }
        self.engine
            .step_to(target, &self.runtime, &mut self.motion, input);
        self.time_s = time_s;
        self.refresh_visual_events();
    }

    /// Go back to the first playable frame.
    pub fn restart(&mut self) {
        self.reset_engine();
        self.advance_to(self.first_time());
    }

    fn reset_engine(&mut self) {
        self.engine = Engine::build(
            &self.runtime,
            self.first_frame,
            self.options.mode,
            self.options.gauge_mode,
            self.options.judge_area(),
        );
        self.set_difficulty(self.difficulty);
        self.motion.clear();
        self.point_events.clear();
        self.point_event_cursor = 0;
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
        let events = self.engine.judgement_events();
        for (offset, event) in events[self.point_event_cursor..].iter().enumerate() {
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
            self.point_events
                .entry(event.note_index)
                .or_default()
                .push((kept, event.frame));
        }
        self.point_event_cursor = events.len();
    }

    /// Run from the first frame to the end without sampling the clock. Used by the determinism
    /// check and the native `rbviewer-hash` helper.
    pub fn run_to_end(&mut self) -> Option<u64> {
        self.advance_to(self.end_time());
        self.hash()
    }

    /// Judgement hash of the current game-mode state. `None` in preview mode.
    pub fn hash(&self) -> Option<u64> {
        self.engine.judgement_hash()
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
            achievement: players[0].achievement(),
            opponent_achievement: players[1].achievement(),
            // Non-zero gauge rules clear while the HARD life is still positive (both
            // players in dual play); the CLEAR gauge uses the difficulty-adjusted 7000
            // threshold (K204/K211).
            normal_clear: if self.options.gauge_mode.is_hard() {
                if self.options.player_side == 2 {
                    players.iter().all(|side| side.life.current > 0)
                } else {
                    players[0].life.current > 0
                }
            } else {
                players[0].clear_basis_points(self.difficulty) >= 7000
            },
            counters: [players[0].counters, players[1].counters],
            events: self.engine.judgement_events().len(),
            hash: self.engine.judgement_hash().unwrap_or_default(),
        })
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
    /// verification captures keep their bit-exact integer coordinates (K106).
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
            // Normal stage without a modal (K120). The imported READY timeline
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
mod tests {
    use super::*;

    #[test]
    fn mode_parse_round_trip() {
        assert_eq!(Mode::parse("game"), Some(Mode::Game));
        assert_eq!(Mode::parse("auto"), Some(Mode::Auto));
        assert_eq!(Mode::parse("preview"), Some(Mode::Preview));
        assert_eq!(Mode::parse("replay"), None);
        assert_eq!(Mode::Game.as_str(), "game");
        assert_eq!(Mode::Auto.as_str(), "auto");
    }

    #[test]
    fn options_validation_has_one_authoritative_rule() {
        assert!(Options::default().validate().is_ok());
        assert!(
            Options {
                player_side: 2,
                ..Options::default()
            }
            .validate()
            .is_ok(),
            "dual-play sentinel validates"
        );
        assert_eq!(
            Options {
                player_side: 3,
                ..Options::default()
            }
            .validate(),
            Err("player_side must be 0, 1 or 2 (dual)".to_owned())
        );
        assert_eq!(
            Options {
                hi_speed: 0.5,
                ..Options::default()
            }
            .validate(),
            Err("hi_speed must be in 1.0..=3.0".to_owned())
        );
    }

    #[test]
    fn top_and_ordinary_heads_face_their_arcade_directions() {
        let chart = Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        for side in [0, 1] {
            let runtime = Runtime::build(&chart, DEFAULT_SEED, side);
            for &index in &[0, 1, 5, 16] {
                let note = runtime.note(index);
                let bpm = runtime.bpm_at(note.arrival());
                let visual = NoteVisual::new(note, bpm);
                let mut actor = Actor::spawn(note, note.start_frames);
                for frame in note.start_frames + 1..note.arrival() {
                    actor.advance(frame, bpm, false);
                    let head = scene_render::scene_note(
                        &actor,
                        &visual,
                        note,
                        &MotionHistory::default(),
                        frame,
                        Some(&[]),
                        0.0,
                        None,
                    );
                    let (vx, vy) = actor.velocity();
                    let expected = if note.top {
                        vx.atan2(vy)
                    } else if note.is_local() {
                        0.0
                    } else {
                        std::f32::consts::PI
                    };
                    assert!(
                        (head.body_angle - expected).abs() < 1e-6,
                        "note {index}, side {side}, frame {frame}"
                    );
                }
            }
        }
    }

    #[test]
    fn preview_switch_head_alternates_at_scheduled_points() {
        let chart = Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        let mut playback = Playback::new(
            chart,
            Options {
                mode: Mode::Preview,
                ..Options::default()
            },
        )
        .unwrap();
        let note = playback.runtime().note(4);
        let arrival = note.arrival();
        let steps = [
            (arrival - 1, true, None),
            (arrival, true, Some(0)),
            (arrival + note.switch_points[0], false, Some(0)),
            (arrival + note.switch_points[0] + 1, false, Some(1)),
            (arrival + note.switch_points[1], true, Some(0)),
        ];
        for (frame, on, age) in steps {
            playback.advance_to(time_at_frame(frame));
            let scene = playback.scene();
            let note = scene.notes.iter().find(|n| n.index == 4).unwrap();
            assert_eq!(
                (note.switch_on, note.light_age, note.switch_on_age),
                (on, age, age)
            );
        }
    }

    #[test]
    fn reflected_top_hold_grows_after_its_first_step_and_locks_its_tail() {
        let Some(dir) = std::env::var_os("RB_FIXTURE_DIR") else {
            return;
        };
        let path = std::path::Path::new(&dir).join("5z01_chirno_h.json");
        let chart = Chart::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        let runtime = Runtime::build(&chart, 0x6b04_61d1, 1);
        let note = runtime.note(509);
        let visual = NoteVisual::new(note, runtime.bpm_at(note.arrival()));
        let mut actor = Actor::spawn(note, 3344);
        let mut motion = MotionHistory::default();
        // K106, run1a is uncapped. Match by remaining steps, including the
        // transition that saves the full integer head-to-tail displacement.
        let mut samples = [
            (151, (668.0, 208.0), None),
            (150, (665.0, 213.0), Some((668.0, 208.0))),
            (149, (661.0, 217.0), Some((668.0, 209.0))),
            (131, (597.0, 296.0), Some((668.0, 209.0))),
            (130, (593.0, 301.0), Some((664.0, 214.0))),
        ]
        .into_iter()
        .peekable();
        for frame in 3345..=3366 {
            actor.advance(frame, runtime.bpm_at(note.arrival()), false);
            motion.record(frame, std::slice::from_ref(&actor), &runtime);
            if let Some((c0, head, tail)) = samples.next_if(|row| row.0 == actor.c0) {
                let actual = scene_render::scene_note(
                    &actor,
                    &visual,
                    note,
                    &motion,
                    frame,
                    Some(&[]),
                    0.0,
                    None,
                );
                assert_eq!(
                    ((actual.x, actual.y), actual.tail_pos),
                    (head, tail),
                    "c0={c0}"
                );
            }
        }
        assert!(samples.next().is_none());
    }

    #[test]
    fn source_hold_flight_matches_the_run4_head_and_tail() {
        let Some(dir) = std::env::var_os("RB_FIXTURE_DIR") else {
            return;
        };
        let path = std::path::Path::new(&dir).join("2l01_zankokunatenshi_b.json");
        let chart = Chart::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        let runtime = Runtime::build(&chart, 0x6b04_d9dc, 0);
        let note = runtime.note(110);
        let visual = NoteVisual::new(note, runtime.bpm_at(note.arrival()));
        let mut actor = Actor::spawn(note, note.start_frames);
        let mut motion = MotionHistory::default();
        // K106, 0x1015a5e0. The stable 60 Hz run captures the growing tail,
        // the first frame at full length and the last moving step before the pin.
        let mut samples = [
            (3049, 283, 276),
            (3050, 291, 276),
            (3070, 436, 277),
            (3100, 654, 277),
            (3101, 662, 285),
            (3123, 822, 445),
            (3160, 1091, 714),
            (3161, 1098, 721),
            (3162, 1098, 735),
            (3178, 1098, 843),
            (3215, 1098, 1092),
        ]
        .into_iter()
        .peekable();
        for frame in note.start_frames..=note.arrival() + note.body_frames() {
            if frame > note.start_frames {
                actor.advance(frame, runtime.bpm_at(note.arrival()), true);
            }
            motion.record(frame, std::slice::from_ref(&actor), &runtime);
            if let Some((_, y, tail_y)) = samples.next_if(|row| row.0 == frame) {
                let head = scene_render::scene_note(
                    &actor,
                    &visual,
                    note,
                    &motion,
                    frame,
                    Some(&[]),
                    0.0,
                    None,
                );
                assert_eq!(
                    (head.y, head.tail_pos),
                    (y as f32, Some((192.0, tail_y as f32))),
                    "frame {frame}"
                );
            }
        }
        assert!(samples.next().is_none());
    }

    #[test]
    fn pinned_reflected_hold_matches_the_arcade_actor_snapshot() {
        let Some(dir) = std::env::var_os("RB_CHART_DIR") else {
            return;
        };
        let file = std::path::Path::new(&dir).join("2l01_zankokunatenshi_h.json");
        let chart = Chart::from_json(&std::fs::read_to_string(file).unwrap()).unwrap();
        let runtime = Runtime::build(&chart, 0x6b04_3ba5, 1);
        // K105. Replay this actor's measured spawn frame. The opponent policy in a
        // fresh game can judge its parent on a different step, changing its route.
        let note = runtime.note(33);
        let mut actor = Actor::spawn(note, 682);
        let visual = NoteVisual::new(note, runtime.bpm_at(note.arrival()));
        let mut motion = MotionHistory::default();
        motion.record(682, std::slice::from_ref(&actor), &runtime);
        for frame in 683..=920 {
            actor.advance(frame, runtime.bpm_at(note.arrival()), false);
            motion.record(frame, std::slice::from_ref(&actor), &runtime);
            if actor.c0 == 0 {
                let head = scene_render::scene_note(
                    &actor,
                    &visual,
                    note,
                    &motion,
                    frame,
                    Some(&[]),
                    0.0,
                    None,
                );
                assert_eq!(head.tail_pos, Some((87.0, 735.0)));
            }
        }
        // The non-atomic snap has c0=-56 but shrinking-state age 55 and
        // remaining=45. Compare the pose at that state age (K106).
        let head =
            scene_render::scene_note(&actor, &visual, note, &motion, 920, Some(&[]), 0.0, None);
        assert_eq!((head.c0, head.x, head.y), (-55, 192.0, 1098.0));
        assert_eq!(head.body_window_steps, 73.0);
        assert_eq!(head.tail_pos, Some((146.0, 937.0)));
        // actor+0x110 is -0.283220887 radians. The integer chord is only 0.27830.
        assert!((head.body_angle - 0.283_220_9).abs() < 1e-6);
        assert!((head.tail_angle - 46.0_f32.atan2(161.0)).abs() < 1e-6);
    }

    #[test]
    fn hold_growth_uses_the_rebuilt_route_speed_and_reflections_start_empty() {
        let chart = Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        let mut playback = Playback::new(
            chart,
            Options {
                mode: Mode::Auto,
                show_opponent: true,
                ..Options::default()
            },
        )
        .unwrap();
        playback.advance_to(time_at_frame(38));
        let reflected = playback
            .scene()
            .notes
            .into_iter()
            .find(|note| note.index == 1)
            .expect("source note should have spawned its reflection");
        assert_eq!(reflected.source, 0);
        assert!(reflected.body_visible_px <= f32::EPSILON);
        playback.advance_to(time_at_frame(65));
        let scene = playback.scene();
        let hold = scene.notes.iter().find(|note| note.index == 2).unwrap();
        assert_eq!(hold.body_steps, 36);
        assert!(hold.body_window_steps > 0.0 && hold.body_window_steps < 4.0);
        assert!(hold.body_visible_px > 0.0 && hold.body_visible_px <= 381.0);
    }

    #[test]
    fn gauge_mode_is_a_play_option_and_misses_drive_the_hard_life() {
        let chart = Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        let mut standard = Playback::new(chart.clone(), Options::default()).unwrap();
        let mut hard = Playback::new(
            chart.clone(),
            Options {
                gauge_mode: rbsim::GaugeMode::Hard,
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(standard.scene().gauge_mode, rbsim::GaugeMode::Standard);
        assert_eq!(hard.scene().gauge_mode, rbsim::GaugeMode::Hard);
        standard.advance_to(time_at_frame(400));
        hard.advance_to(time_at_frame(400));
        let standard_scene = standard.scene();
        let hard_scene = hard.scene();
        assert!(
            hard_scene.life[0].current < hard_scene.life[0].max,
            "unplayed local notes cost HP"
        );
        assert_eq!(
            standard_scene.life, hard_scene.life,
            "HP is tracked for every gauge rule like the arcade"
        );
        let mut auto = Playback::new(
            chart,
            Options {
                mode: Mode::Auto,
                gauge_mode: rbsim::GaugeMode::Hard,
                ..Options::default()
            },
        )
        .unwrap();
        auto.advance_to(time_at_frame(400));
        assert_eq!(auto.scene().life[0], rbsim::Life::default());
    }
}
