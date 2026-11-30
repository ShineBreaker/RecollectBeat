//! Playback cursor: external time in, the game's 60 Hz steps out.
//!
//! The caller owns the clock. `advance_to(time)` converts the time to a logic step, rebuilds the
//! engine when seeking backwards, and steps forward until the requested step is reached. Because
//! the step depends only on the supplied time and the engine is deterministic, sampling the same
//! play at 60, 120 or 165 Hz produces exactly the same state and judgement hash.

use std::collections::HashMap;

use rbchart::{Chart, Kind};
use rbsim::{Actor, OnTimeOpponent, Runtime, Sim};
use serde::Serialize;

use crate::info::ChartInfo;
use crate::scene::Scene;
use crate::{frame_at_time, time_at_frame, LOGIC_HZ};

mod capture;
pub use capture::{CaptureObs, CaptureReport};
mod scene_render;
use scene_render::{preview_visible, scene_note, NoteVisual, TrailStore};
#[cfg(test)]
use scene_render::{route_body_angle, route_target_speed, switch_body_on};

/// Seed used by the RecollectBeat verification runs. Random-lane assignment is a load-time
/// function of the seed; the same seed reproduces the same lanes.
pub const DEFAULT_SEED: u32 = 0x6b04_d9dc;

/// Playback mode. See the crate docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Real `rbsim::Sim` with no local input: the local objects miss, the opponent hits on time.
    Game,
    /// All-perfect AutoPlay: both halves are judged at arrival, every long/switch body is kept.
    Auto,
    /// Chart reader: every object is generated, nothing is judged or removed.
    Preview,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Game => "game",
            Mode::Auto => "auto",
            Mode::Preview => "preview",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "game" => Some(Mode::Game),
            "auto" => Some(Mode::Auto),
            "preview" => Some(Mode::Preview),
            _ => None,
        }
    }
}

/// Playback options. Changing any of these rebuilds the runtime table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    pub seed: u32,
    /// Chart half played by the local player (`request.player_side`): 0 or 1.
    pub player_side: u8,
    /// Draw the opponent's half too (viewer-only; the game product hides it).
    pub show_opponent: bool,
    pub mode: Mode,
    /// HI-SPEED factor in `1.0..=4.0`: recedes the opponent half rigidly so the entry runway
    /// (and therefore the visual object speed) scales by the factor while the local half's
    /// lines and the flight time in steps are unchanged. This is a viewer extension — the
    /// arcade has no such feature, so 1.0 is the only factor the capture comparisons cover.
    pub hi_speed: f32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            seed: DEFAULT_SEED,
            player_side: 0,
            show_opponent: false,
            mode: Mode::Game,
            hi_speed: 1.0,
        }
    }
}

impl Options {
    /// Validate values that are shared by every playback entry point.
    pub fn validate(self) -> Result<(), String> {
        if self.player_side > 1 {
            return Err("player_side must be 0 or 1".to_owned());
        }
        if !self.hi_speed.is_finite() || !(1.0..=4.0).contains(&self.hi_speed) {
            return Err("hi_speed must be in 1.0..=4.0".to_owned());
        }
        Ok(())
    }
}

/// A short snapshot of the judgement state, available in game mode only.
#[derive(Debug, Clone, Serialize)]
pub struct GameState {
    pub frame: i32,
    pub score: [i32; 2],
    pub combo: [u32; 2],
    pub max_combo: [u32; 2],
    pub gauge: [i32; 2],
    pub counters: [[u32; 5]; 2],
    pub events: usize,
    pub hash: u64,
}

enum Engine {
    Game(Box<Sim>),
    Preview(PreviewEngine),
}

impl Engine {
    fn build(runtime: &Runtime, first_frame: i32, mode: Mode) -> Engine {
        match mode {
            Mode::Game => Engine::Game(Box::new(Sim::new(
                runtime.clone(),
                first_frame,
                Box::new(OnTimeOpponent),
            ))),
            Mode::Auto => Engine::Game(Box::new(Sim::new_autoplay(runtime.clone(), first_frame))),
            Mode::Preview => Engine::Preview(PreviewEngine::new(runtime, first_frame)),
        }
    }

    fn frame(&self) -> i32 {
        match self {
            Engine::Game(sim) => sim.frame(),
            Engine::Preview(preview) => preview.frame,
        }
    }

    fn step_to(&mut self, target: i32, runtime: &Runtime, trails: &mut TrailStore) {
        match self {
            Engine::Game(sim) => {
                while sim.frame() < target {
                    sim.step(&[]);
                    trails.record(sim.frame(), sim.actors());
                    sim.compact_dead_actors();
                }
            }
            Engine::Preview(preview) => {
                while preview.frame < target {
                    preview.step(runtime);
                    trails.record(preview.frame, &preview.actors);
                }
            }
        }
    }
}

/// Preview driver: every note is spawned at its chart start, nothing is judged, and an object is
/// culled once its route has been traversed. This is a chart-reading view, not the game.
struct PreviewEngine {
    actors: Vec<Actor>,
    spawn_order: Vec<usize>,
    cursor: usize,
    frame: i32,
}

impl PreviewEngine {
    fn new(runtime: &Runtime, first_frame: i32) -> PreviewEngine {
        let mut spawn_order: Vec<usize> = (0..runtime.len()).collect();
        spawn_order.sort_by_key(|&i| (runtime.note(i).start_frames, i));
        PreviewEngine {
            actors: Vec::with_capacity(runtime.len()),
            spawn_order,
            cursor: 0,
            frame: first_frame - 1,
        }
    }

    fn step(&mut self, runtime: &Runtime) {
        self.frame += 1;
        let frame = self.frame;
        for actor in &mut self.actors {
            let note = runtime.note(actor.note_index);
            actor.advance(frame, runtime.bpm_at(note.arrival()), note.is_source);
        }
        while self.cursor < self.spawn_order.len() {
            let index = self.spawn_order[self.cursor];
            let note = runtime.note(index);
            if note.start_frames > frame {
                break;
            }
            self.actors.push(Actor::spawn(note, frame));
            self.cursor += 1;
        }
    }
}

/// A chart plus its runtime table, an engine and a time cursor.
pub struct Playback {
    chart: Chart,
    info: ChartInfo,
    options: Options,
    runtime: Runtime,
    visuals: Vec<NoteVisual>,
    engine: Engine,
    trails: TrailStore,
    first_frame: i32,
    end_frame: i32,
    time_s: f64,
    visual_speed: f32,
    point_events: HashMap<usize, Vec<bool>>,
    point_event_cursor: usize,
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
        let engine = Engine::build(&runtime, first_frame, options.mode);

        let mut playback = Playback {
            chart,
            info,
            options,
            runtime,
            visuals,
            engine,
            trails: TrailStore::default(),
            first_frame,
            end_frame,
            time_s: time_at_frame(first_frame),
            visual_speed: 1.0,
            point_events: HashMap::new(),
            point_event_cursor: 0,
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
        next.advance_to(time);
        *self = next;
        Ok(())
    }

    /// Advance the cursor to `time_s` seconds. Values outside the playable span are clamped.
    pub fn advance_to(&mut self, time_s: f64) {
        if !time_s.is_finite() {
            return;
        }
        let time_s = time_s.clamp(self.first_time(), self.end_time());
        let target = frame_at_time(time_s).clamp(self.first_frame, self.end_frame);
        if target < self.engine.frame() {
            self.engine = Engine::build(&self.runtime, self.first_frame, self.options.mode);
            self.trails.clear();
            self.point_events.clear();
            self.point_event_cursor = 0;
        }
        self.engine.step_to(target, &self.runtime, &mut self.trails);
        self.time_s = time_s;
        self.refresh_point_events();
    }

    /// Go back to the first playable frame.
    pub fn restart(&mut self) {
        self.engine = Engine::build(&self.runtime, self.first_frame, self.options.mode);
        self.trails.clear();
        self.point_events.clear();
        self.point_event_cursor = 0;
        self.time_s = self.first_time();
        self.engine
            .step_to(self.first_frame, &self.runtime, &mut self.trails);
        self.refresh_point_events();
    }

    /// Set the viewer transport multiplier used by the scene and opponent guide line.
    /// Simulation remains on the authoritative 60 Hz chart clock.
    pub fn set_speed(&mut self, speed: f32) {
        if speed.is_finite() && speed > 0.0 {
            self.visual_speed = speed.clamp(0.05, 8.0);
        }
    }

    fn refresh_point_events(&mut self) {
        let events = match &self.engine {
            Engine::Game(sim) => sim.log().events(),
            Engine::Preview(_) => return,
        };
        for event in &events[self.point_event_cursor..] {
            let kept = match event.kind {
                rbsim::EventKind::PointKeep => true,
                rbsim::EventKind::PointMiss => false,
                _ => continue,
            };
            self.point_events
                .entry(event.note_index)
                .or_default()
                .push(kept);
        }
        self.point_event_cursor = events.len();
    }

    /// Run from the first frame to the end without sampling the clock. Used by the determinism
    /// check and the native `rbviewer-hash` helper.
    pub fn run_to_end(&mut self) -> Option<u64> {
        self.advance_to(self.end_time());
        self.hash()
    }

    /// Current visible scene. In game mode this is the real object list; in preview mode it is the
    /// chart-reader list.
    pub fn scene(&self) -> Scene {
        let mut notes = Vec::new();
        let (opponent_gauge, opponent_reflect_active) = match &self.engine {
            Engine::Game(sim) if sim.players()[1].gauge >= 500 => (sim.players()[1].gauge, true),
            Engine::Game(sim) => (sim.players()[1].gauge, false),
            Engine::Preview(_) => (0, false),
        };
        match &self.engine {
            Engine::Game(sim) => {
                let gold_index = if opponent_reflect_active {
                    sim.actors()
                        .iter()
                        .filter(|actor| {
                            actor.alive && !actor.head_done && !self.visuals[actor.note_index].local
                        })
                        .min_by_key(|actor| actor.c0)
                        .map(|actor| actor.note_index)
                } else {
                    None
                };
                let frame = sim.frame();
                for actor in sim.actors() {
                    if !actor.alive {
                        continue;
                    }
                    let visual = &self.visuals[actor.note_index];
                    if !visual.local && !self.options.show_opponent {
                        continue;
                    }
                    notes.push(scene_note(
                        actor,
                        visual,
                        self.runtime.note(actor.note_index),
                        gold_index == Some(actor.note_index),
                        &self.trails,
                        frame,
                        self.point_events.get(&actor.note_index).map(Vec::as_slice),
                    ));
                }
            }
            Engine::Preview(preview) => {
                let frame = preview.frame;
                for actor in &preview.actors {
                    if !preview_visible(actor, self.runtime.note(actor.note_index)) {
                        continue;
                    }
                    notes.push(scene_note(
                        actor,
                        &self.visuals[actor.note_index],
                        self.runtime.note(actor.note_index),
                        false,
                        &self.trails,
                        frame,
                        None,
                    ));
                }
            }
        }
        Scene {
            frame: self.engine.frame(),
            time_s: self.time_s,
            bpm: self.runtime.bpm_at(self.engine.frame()),
            speed: self.visual_speed,
            geo: self.runtime.geo().into(),
            opponent_gauge,
            opponent_reflect_active,
            notes,
        }
    }

    /// Judgement hash of the current game-mode state. `None` in preview mode.
    pub fn hash(&self) -> Option<u64> {
        match &self.engine {
            Engine::Game(sim) => Some(sim.log().hash()),
            Engine::Preview(_) => None,
        }
    }

    pub fn game_state(&self) -> Option<GameState> {
        match &self.engine {
            Engine::Game(sim) => {
                let players = sim.players();
                Some(GameState {
                    frame: sim.frame(),
                    score: [players[0].score, players[1].score],
                    combo: [players[0].combo, players[1].combo],
                    max_combo: [players[0].max_combo, players[1].max_combo],
                    gauge: [players[0].gauge, players[1].gauge],
                    counters: [players[0].counters, players[1].counters],
                    events: sim.log().events().len(),
                    hash: sim.log().hash(),
                })
            }
            Engine::Preview(_) => None,
        }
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
        self.engine.frame()
    }

    pub fn time_s(&self) -> f64 {
        self.time_s
    }

    pub fn first_frame(&self) -> i32 {
        self.first_frame
    }

    pub fn end_frame(&self) -> i32 {
        self.end_frame
    }

    pub fn first_time(&self) -> f64 {
        time_at_frame(self.first_frame)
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
        match &self.engine {
            Engine::Game(sim) => sim.log().events(),
            Engine::Preview(_) => &[],
        }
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
    let length_frames = (f64::from(chart.length) * LOGIC_HZ / 1000.0) as i32;
    let mut last = length_frames;
    for note in runtime.notes() {
        let tail = match note.kind {
            Kind::Long => note.lol_frames,
            Kind::SwitchLong => note.switch_points.last().copied().unwrap_or(0).max(0),
            _ => 0,
        };
        last = last.max(note.arrival() + tail + 120);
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
        assert_eq!(
            Options {
                player_side: 2,
                ..Options::default()
            }
            .validate(),
            Err("player_side must be 0 or 1".to_owned())
        );
        assert_eq!(
            Options {
                hi_speed: 0.5,
                ..Options::default()
            }
            .validate(),
            Err("hi_speed must be in 1.0..=4.0".to_owned())
        );
    }

    #[test]
    fn trail_window_preserves_latest_position_lookup() {
        let chart = Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        let runtime = Runtime::build(&chart, DEFAULT_SEED, 0);
        let mut store = TrailStore::default();
        let first = Actor::spawn(runtime.note(0), 0);
        let expected = (first.x, first.y);
        for frame in 0..(TrailStore::MAX_ENTRIES as i32 + 10) {
            let actor = Actor::spawn(runtime.note(0), frame);
            store.record(frame, std::slice::from_ref(&actor));
        }
        assert_eq!(store.at(0, 9), Some(expected));
        assert_eq!(store.at(0, 729), Some(expected));
        assert!(store.trails[&0].entries.len() <= TrailStore::MAX_ENTRIES * 2);
    }

    #[test]
    fn long_body_speed_uses_the_route_polyline() {
        let chart = Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        let runtime = Runtime::build(&chart, DEFAULT_SEED, 0);
        let note = runtime.note(2);
        let (points, cmds) = rbsim::actor::note_route_points(note);
        let segments = rbsim::route::segments(&points, &cmds, note.fly_frames);
        let target_time = f64::from(rbsim::route::target_time(&segments, &cmds));
        let route_length: f64 = segments
            .iter()
            .map(|segment| {
                let duration =
                    (f64::from(segment.t1).min(target_time) - f64::from(segment.t0)).max(0.0);
                f64::from(segment.vx).hypot(f64::from(segment.vy)) * duration
            })
            .sum();
        let straight_length = {
            let (tx, ty) = note.target_point();
            let (ex, ey) = note.entry;
            f64::from(tx - ex).hypot(f64::from(ty - ey))
        };
        assert!(route_length > straight_length);
        assert_eq!(
            route_target_speed(note),
            route_length / f64::from(note.fly_frames)
        );
    }

    #[test]
    fn long_body_angle_follows_the_final_route_segment() {
        let chart = Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        let runtime = Runtime::build(&chart, DEFAULT_SEED, 0);
        let note = runtime.note(2);
        let (points, cmds) = rbsim::actor::note_route_points(note);
        let mut previous = note.entry;
        let mut expected = 0.0;
        for &command in &cmds {
            if command == 4 {
                let target = points[4].unwrap();
                expected = ((target.0 - previous.0) as f32).atan2((target.1 - previous.1) as f32);
                break;
            }
            if command != 0 {
                previous = points[command as usize].unwrap();
            }
        }
        assert!((route_body_angle(note) - expected).abs() < f32::EPSILON);
    }

    #[test]
    fn switch_body_state_alternates_at_scheduled_points() {
        let chart = Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        let runtime = Runtime::build(&chart, DEFAULT_SEED, 0);
        let note = runtime.note(4);
        let mut actor = Actor::spawn(note, note.start_frames);
        assert!(switch_body_on(&actor, note));
        actor.head_done = true;
        actor.long.head = Some(0);
        assert!(switch_body_on(&actor, note));
        actor.c0 = -note.switch_points[0];
        assert!(!switch_body_on(&actor, note));
        actor.c0 = -note.switch_points[1];
        assert!(switch_body_on(&actor, note));
        actor.long.head_missed = true;
        assert!(!switch_body_on(&actor, note));
    }

    #[test]
    fn long_visual_window_is_one_beat_and_reflections_start_empty() {
        let chart = Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        let runtime = Runtime::build(&chart, DEFAULT_SEED, 0);
        let long = &NoteVisual::new(runtime.note(2), runtime.bpm_at(runtime.note(2).arrival()));
        // 120 BPM: one beat is 30 steps; the type 1 body window caps there while the full
        // length (600 ms = 36 steps) only slows the tail down.
        assert_eq!(long.body_window_steps, 30.0);
        assert_eq!(long.body_steps, 36);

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
    }
}
