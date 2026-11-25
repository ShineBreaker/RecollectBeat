//! Playback cursor: external time in, the game's 60 Hz steps out.
//!
//! The caller owns the clock. `advance_to(time)` converts the time to a logic step, rebuilds the
//! engine when seeking backwards, and steps forward until the requested step is reached. Because
//! the step depends only on the supplied time and the engine is deterministic, sampling the same
//! play at 60, 120 or 165 Hz produces exactly the same state and judgement hash.

use std::collections::{BTreeMap, HashMap};

use rbchart::{Chart, Kind};
use rbsim::{Actor, OnTimeOpponent, Runtime, Sim};
use serde::Serialize;

use crate::info::ChartInfo;
use crate::scene::{Scene, SceneNote};
use crate::{frame_at_time, time_at_frame, LOGIC_HZ};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub seed: u32,
    /// Chart half played by the local player (`request.player_side`): 0 or 1.
    pub player_side: u8,
    /// Draw the opponent's half too (viewer-only; the game product hides it).
    pub show_opponent: bool,
    pub mode: Mode,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            seed: DEFAULT_SEED,
            player_side: 0,
            show_opponent: false,
            mode: Mode::Game,
        }
    }
}

/// One object position read from the original arcade game's capture (one sampler frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaptureObs {
    pub frame: i32,
    /// Index into the chart note array (the capture uses the same file order).
    pub note: u32,
    pub x: i32,
    pub y: i32,
    /// The game's float position (`+0xA8/+0xAC`) at this sample, when the capture exported it.
    /// `compare_route_float` uses this with the reference comparison's 0.5 px tolerance.
    pub ax: f32,
    pub ay: f32,
    /// Route target time stored in the game's object at this sample (the capture's `c0m`).
    pub c0m: f64,
    /// Route counter stored in the game's object at this sample.
    pub counter: i32,
    /// The game's `judged19c` state is non-zero: this row belongs to the original run's touch
    /// history (or an object kept after judgement), not to an unjudged playback object.
    pub judged: bool,
}

/// Result of comparing a captured arcade run with the current playback.
///
/// Every observation is classified exactly once:
///
/// * `exact` — the renderer position at the same step equals the arcade position;
/// * `late_one` / `early_one` — equals the step before / after (the known sampler race: the
///   game's object step and the pixel write happen on either side of the read);
/// * `subpixel` — within one pixel at the same step (float-to-int rounding);
/// * `missing` — the note was not visible in any of the three steps;
/// * `unexplained` — visible but not explained by the above.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CaptureReport {
    pub offset: i32,
    pub rows: usize,
    /// Rows whose capture state is already judged; they are excluded from the frame-level check
    /// (the original run's touches are not replayed) but included in the route-level check.
    pub judged_rows: usize,
    pub frames: usize,
    pub exact: usize,
    pub late_one: usize,
    pub early_one: usize,
    pub subpixel: usize,
    pub missing: usize,
    pub unexplained: usize,
    pub examples: Vec<String>,

    /// Route-model check using the capture's own `c0m`/`counter` (the same method as the native
    /// `motion_real` test). These fields are independent of the frame alignment above.
    pub route_exact: usize,
    pub route_late_one: usize,
    pub route_early_one: usize,
    pub route_subpixel: usize,
    /// Lag histogram from the float comparison (0..=8 route steps).
    pub route_lag: [usize; 9],
    /// The game's float position is resting at the target point.
    pub route_resting: usize,
    /// Rows that need one of the two documented route rewrites (see `route_check_float`). The
    /// arcade rebuilds an object's template in two rare cases that this model does not implement:
    /// the head moves to the object's current pixel, and the mid slots are recomputed (zero or two
    /// of them) instead of the normal single sway slot.
    pub route_rewrite_rows: usize,
    /// Chart notes that needed a route-rewrite explanation. The run1a capture has exactly two
    /// (notes 200 and 883); a growing set means the route model has a broader problem.
    pub route_rewrite_notes: Vec<u32>,
    pub route_waiting_ok: usize,
    pub route_waiting_bad: usize,
    pub route_unexplained: usize,
    pub route_examples: Vec<String>,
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

/// Per-note values the renderer needs but the runtime record does not carry directly.
#[derive(Debug, Clone)]
struct NoteVisual {
    kind: u8,
    top: bool,
    local: bool,
    body_steps: i32,
    body_px: f32,
    body_window_steps: f32,
    body_angle: f32,
    route_speed: f32,
}

impl NoteVisual {
    fn new(note: &rbsim::RuntimeNote, bpm: f64) -> NoteVisual {
        let body_steps = match note.kind {
            Kind::Long => note.lol_frames,
            Kind::SwitchLong => note.switch_points.last().copied().unwrap_or(0).max(0),
            _ => 0,
        };
        let body_angle = route_body_angle(note);
        let speed = route_target_speed(note);
        let beat_steps = if bpm.is_finite() && bpm > 0.0 {
            3600.0 / bpm
        } else {
            0.0
        };
        let body_window_steps = f64::from(body_steps).min(beat_steps.max(0.0));
        NoteVisual {
            kind: note.kind.code(),
            top: note.top,
            local: note.is_local(),
            body_steps,
            body_px: (body_window_steps * speed).clamp(0.0, 312.0) as f32,
            body_window_steps: body_window_steps as f32,
            body_angle,
            route_speed: speed as f32,
        }
    }
}

/// Return the orientation of the final route segment before the target. Long-note sprites have
/// their long axis on local +Y, therefore `atan2(dx, dy)` rotates that axis onto the route's
/// direction. The body is placed behind the head by the renderer using the opposite direction.
fn route_body_angle(note: &rbsim::RuntimeNote) -> f32 {
    let (points, cmds) = rbsim::actor::note_route_points(note);
    let mut previous = note.entry;
    for &command in &cmds {
        if command == 4 {
            let target = points[4].unwrap_or(previous);
            let dx = (target.0 - previous.0) as f32;
            let dy = (target.1 - previous.1) as f32;
            if dx != 0.0 || dy != 0.0 {
                return dx.atan2(dy);
            }
            break;
        }
        if command != 0 {
            if let Some(point) = points[command as usize] {
                previous = point;
            }
        }
    }
    0.0
}

/// Return the route's average speed up to point 4, the target point. The arcade builds the
/// velocity table from the complete polyline, including sway points, before it draws a long-note
/// body. Using the straight-line entry-to-target distance underestimates bodies on those routes.
fn route_target_speed(note: &rbsim::RuntimeNote) -> f64 {
    if note.fly_frames <= 0 {
        return 0.0;
    }
    let (points, cmds) = rbsim::actor::note_route_points(note);
    let segments = rbsim::route::segments(&points, &cmds, note.fly_frames);
    let target_time = f64::from(rbsim::route::target_time(&segments, &cmds));
    if target_time <= 0.0 {
        return 0.0;
    }
    let path_length = segments.iter().fold(0.0, |length, segment| {
        let duration = (f64::from(segment.t1).min(target_time) - f64::from(segment.t0)).max(0.0);
        let speed = f64::from(segment.vx).hypot(f64::from(segment.vy));
        length + speed * duration
    });
    path_length / f64::from(note.fly_frames)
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

/// Position history of the visible objects, one rounded pixel entry per logic step.
///
/// The long-note tail lags the head by a fixed number of steps along the head's *own* path
/// (the reference implementation holds the body back in time the same way), so the renderer
/// needs the exact positions the head already visited — including the ones before a route
/// rebuild, which cannot be recomputed from the current segment table.
#[derive(Default)]
struct TrailStore {
    /// note index -> per-step entries, ordered by frame.
    trails: HashMap<usize, Vec<(i32, i32, i32)>>,
}

impl TrailStore {
    /// Capacity reserved per note: the longest possible lag plus a small margin.
    const MAX_ENTRIES: usize = 720;

    fn record(&mut self, frame: i32, actors: &[Actor]) {
        for actor in actors {
            if !actor.alive {
                // Drop the dead object's trail: it is never rendered again.
                self.trails.remove(&actor.note_index);
                continue;
            }
            let entries = self.trails.entry(actor.note_index).or_default();
            entries.push((frame, actor.x, actor.y));
            if entries.len() > Self::MAX_ENTRIES {
                let overflow = entries.len() - Self::MAX_ENTRIES;
                entries.drain(..overflow);
            }
        }
    }

    fn clear(&mut self) {
        self.trails.clear();
    }

    /// The recorded position at the latest entry on or before `frame`. Before the first entry
    /// the head had not spawned, so the tail waits at the head's first recorded position —
    /// which is how the body grows out of the entry point.
    fn at(&self, note_index: usize, frame: i32) -> Option<(i32, i32)> {
        let entries = self.trails.get(&note_index)?;
        if entries.is_empty() {
            return None;
        }
        match entries.binary_search_by_key(&frame, |e| e.0) {
            Ok(i) => Some((entries[i].1, entries[i].2)),
            Err(0) => Some((entries[0].1, entries[0].2)),
            Err(i) => Some((entries[i - 1].1, entries[i - 1].2)),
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
}

impl Playback {
    /// Load a chart and build the runtime table. The chart is validated here even though
    /// `Chart::from_json` already validated it, so a caller that constructed a `Chart` directly
    /// cannot skip the checks.
    pub fn new(chart: Chart, options: Options) -> Result<Playback, String> {
        if options.player_side > 1 {
            return Err(format!("player_side {} is not 0 or 1", options.player_side));
        }
        let problems = chart.validate();
        if !problems.is_empty() {
            return Err(format!("chart validation failed:\n{problems}"));
        }

        let runtime = Runtime::build(&chart, options.seed, options.player_side);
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
        }
        self.engine.step_to(target, &self.runtime, &mut self.trails);
        self.time_s = time_s;
    }

    /// Go back to the first playable frame.
    pub fn restart(&mut self) {
        self.engine = Engine::build(&self.runtime, self.first_frame, self.options.mode);
        self.trails.clear();
        self.time_s = self.first_time();
        self.engine
            .step_to(self.first_frame, &self.runtime, &mut self.trails);
    }

    /// Set the viewer transport multiplier used by the scene and opponent guide line.
    /// Simulation remains on the authoritative 60 Hz chart clock.
    pub fn set_speed(&mut self, speed: f32) {
        if speed.is_finite() && speed > 0.0 {
            self.visual_speed = speed.clamp(0.05, 8.0);
        }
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
                    ));
                }
            }
        }
        Scene {
            frame: self.engine.frame(),
            time_s: self.time_s,
            bpm: self.runtime.bpm_at(self.engine.frame()),
            speed: self.visual_speed,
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

    /// Compare this playback with an arcade capture.
    ///
    /// `frame_offset` shifts every captured frame before sampling the simulation. The method
    /// restarts the playback, walks the capture's frames in order and classifies each observation
    /// as exact, one step late/early, subpixel or unexplained. `show_opponent` must be enabled by
    /// the caller when the capture contains both chart halves.
    pub fn compare_capture(&mut self, obs: &[CaptureObs], frame_offset: i32) -> CaptureReport {
        let mut report = CaptureReport {
            offset: frame_offset,
            rows: obs.len(),
            judged_rows: obs.iter().filter(|observation| observation.judged).count(),
            ..CaptureReport::default()
        };
        if obs.is_empty() {
            return report;
        }

        let mut groups: BTreeMap<i32, Vec<CaptureObs>> = BTreeMap::new();
        for observation in obs {
            groups
                .entry(observation.frame)
                .or_default()
                .push(*observation);
        }
        report.frames = groups.len();
        let Some((&first_frame, _)) = groups.first_key_value() else {
            return report;
        };

        self.restart();
        let first_target = first_frame + frame_offset;
        self.advance_to(time_at_frame(first_target - 1));
        let mut prev = self.scene_positions();
        self.advance_to(time_at_frame(first_target));
        let mut current = self.scene_positions();
        let mut at = first_target;

        for (&group_frame, rows) in &groups {
            let target = group_frame + frame_offset;
            // Move the one-step window to `target - 1 / target`. Groups are sparse; advancing one
            // step at a time keeps `prev` exactly one logic step before `current`.
            while at < target {
                self.advance_to(time_at_frame(at + 1));
                prev = std::mem::take(&mut current);
                current = self.scene_positions();
                at += 1;
            }
            debug_assert_eq!(at, target);

            let mut pending: Vec<(CaptureObs, bool)> = Vec::new();
            for observation in rows {
                if observation.judged {
                    continue;
                }
                let note = observation.note;
                if let Some(&(x, y)) = current.get(&note) {
                    if (x, y) == (observation.x, observation.y) {
                        report.exact += 1;
                        continue;
                    }
                    if let Some(&(px, py)) = prev.get(&note) {
                        if (px, py) == (observation.x, observation.y) {
                            report.late_one += 1;
                            continue;
                        }
                    }
                    if (x - observation.x).abs() <= 1 && (y - observation.y).abs() <= 1 {
                        report.subpixel += 1;
                        continue;
                    }
                    pending.push((*observation, true));
                } else if let Some(&(px, py)) = prev.get(&note) {
                    if (px, py) == (observation.x, observation.y) {
                        report.late_one += 1;
                    } else if (px - observation.x).abs() <= 1 && (py - observation.y).abs() <= 1 {
                        report.subpixel += 1;
                    } else {
                        pending.push((*observation, false));
                    }
                } else {
                    pending.push((*observation, false));
                }
            }

            // Look one step ahead to classify the sampler's other race direction. The extra step
            // also becomes the `current` state for the next group, so no work is wasted.
            self.advance_to(time_at_frame(target + 1));
            let next = self.scene_positions();
            for (observation, present_now) in pending {
                let note = observation.note;
                if let Some(&(x, y)) = next.get(&note) {
                    if (x, y) == (observation.x, observation.y) {
                        report.early_one += 1;
                        continue;
                    }
                    if (x - observation.x).abs() <= 1 && (y - observation.y).abs() <= 1 {
                        report.subpixel += 1;
                        continue;
                    }
                }
                if !present_now && !next.contains_key(&note) {
                    report.missing += 1;
                } else {
                    report.unexplained += 1;
                    if report.examples.len() < 12 {
                        let show = |map: &HashMap<u32, (i32, i32)>| {
                            map.get(&note)
                                .map(|&(x, y)| format!("({x}, {y})"))
                                .unwrap_or_else(|| "absent".to_string())
                        };
                        report.examples.push(format!(
                            "frame {group_frame} note {note}: arcade ({}, {}), sim prev {}, at {}, next {}",
                            observation.x,
                            observation.y,
                            show(&prev),
                            show(&current),
                            show(&next)
                        ));
                    }
                }
            }

            prev = std::mem::take(&mut current);
            current = next;
            at = target + 1;
        }

        self.route_check(obs, &mut report);
        report
    }

    /// Route-only comparison. Use this for captures whose render loop was not locked to the
    /// logic rate (run1a ran uncapped, so frame numbers are not comparable); the route model is
    /// checked against the game's own `c0m`/`counter` instead.
    pub fn compare_route(&self, obs: &[CaptureObs]) -> CaptureReport {
        let mut report = CaptureReport {
            rows: obs.len(),
            judged_rows: obs.iter().filter(|observation| observation.judged).count(),
            ..CaptureReport::default()
        };
        self.route_check(obs, &mut report);
        report
    }

    /// Route-only comparison using the game's float position and the reference tool's lag window
    /// (0..=8 steps) and 0.5 px tolerance. This is the right check for the uncapped run1a capture,
    /// where the render loop ran ahead of the counter and positions can lag by more than one step.
    pub fn compare_route_float(&self, obs: &[CaptureObs]) -> CaptureReport {
        let mut report = CaptureReport {
            rows: obs.len(),
            judged_rows: obs.iter().filter(|observation| observation.judged).count(),
            ..CaptureReport::default()
        };
        self.route_check_float(obs, &mut report);
        report
    }

    fn route_check_float(&self, obs: &[CaptureObs], report: &mut CaptureReport) {
        const TOL: f64 = 0.5;
        for observation in obs {
            // Post-hit bounce routes are not implemented (the simulation removes judged objects);
            // the capture's judged rows can describe such a rewritten route. They are counted in
            // `judged_rows` and excluded here so this check measures the playback of unjudged
            // objects.
            if observation.judged {
                continue;
            }
            let Some(note) = self.runtime.notes().get(observation.note as usize) else {
                continue;
            };
            let waiting =
                note.is_source && (observation.c0m - f64::from(note.fly_frames)).abs() < 0.01;
            if waiting {
                if (observation.ax - note.entry.0 as f32).abs() < TOL as f32
                    && (observation.ay - note.entry.1 as f32).abs() < TOL as f32
                {
                    report.route_waiting_ok += 1;
                } else {
                    report.route_waiting_bad += 1;
                }
                continue;
            }
            let c0m = observation.c0m.round() as i32;
            if c0m <= 1 {
                continue;
            }
            let mut matched = false;
            for lag in 0..=8 {
                let steps = observation.counter - lag;
                if steps < 0 {
                    break;
                }
                let Some((x, y)) = route_position_float(note, c0m, steps) else {
                    continue;
                };
                if (x - f64::from(observation.ax)).abs() < TOL
                    && (y - f64::from(observation.ay)).abs() < TOL
                {
                    report.route_lag[lag as usize] += 1;
                    matched = true;
                    break;
                }
            }
            if matched {
                continue;
            }
            let (tx, ty) = note.target_point();
            if (f64::from(observation.ax) - f64::from(tx)).abs() < TOL
                && (f64::from(observation.ay) - f64::from(ty)).abs() < TOL
            {
                report.route_resting += 1;
                continue;
            }
            // The arcade route tables show the normal reflection template head is the source
            // object's *target point* (467 of 468 reflection tables in run1a; K81). The two
            // remaining notes are in-place route rebuilds that this model does not implement:
            //
            // * note 883: the template head is its first observed pixel (666,209) instead of the
            //   source target (672,204), with two mid slots 17 and 6 from the hit-rewrite formula
            //   in FUN_100a3070 (final slot 15, rnd16c 1);
            // * note 200: spawned early by an early source hit, then rebuilt with the head at the
            //   pixel it had reached (178,1074) and no mid slot (command table [0,4,6]).
            //
            // Classify those rows separately and expose the affected note set; the popcount is
            // pinned in the tests so a broader regression cannot hide here.
            if note.source != -1 {
                report.route_rewrite_rows += 1;
                if !report.route_rewrite_notes.contains(&observation.note) {
                    report.route_rewrite_notes.push(observation.note);
                    report.route_rewrite_notes.sort_unstable();
                }
                continue;
            }
            report.route_unexplained += 1;
            if report.route_examples.len() < 12 {
                let model = route_position_float(note, c0m, observation.counter)
                    .map(|(x, y)| format!("({x:.2}, {y:.2})"))
                    .unwrap_or_else(|| "n/a".to_string());
                report.route_examples.push(format!(
                    "frame {} note {} counter {} c0m {}: game float ({:.2}, {:.2}) model {}",
                    observation.frame,
                    observation.note,
                    observation.counter,
                    observation.c0m,
                    observation.ax,
                    observation.ay,
                    model
                ));
            }
        }
    }

    /// Compare every observation against the route rebuilt from the game's own `c0m`/`counter`.
    /// This is the model-level check: it does not depend on how many render-loop iterations the
    /// original happened to run between two counter frames.
    fn route_check(&self, obs: &[CaptureObs], report: &mut CaptureReport) {
        for observation in obs {
            let Some(note) = self.runtime.notes().get(observation.note as usize) else {
                continue;
            };
            let waiting =
                note.is_source && (observation.c0m - f64::from(note.fly_frames)).abs() < 0.01;
            if waiting {
                if (observation.x, observation.y) == note.entry {
                    report.route_waiting_ok += 1;
                } else {
                    report.route_waiting_bad += 1;
                    if report.route_examples.len() < 12 {
                        report.route_examples.push(format!(
                            "frame {} note {}: waiting at ({}, {}), entry {:?}",
                            observation.frame,
                            observation.note,
                            observation.x,
                            observation.y,
                            note.entry
                        ));
                    }
                }
                continue;
            }
            let c0m = observation.c0m.round() as i32;
            if c0m <= 1 {
                continue;
            }
            let Some((px, py)) = route_position(note, c0m, observation.counter) else {
                continue;
            };
            if (px, py) == (observation.x, observation.y) {
                report.route_exact += 1;
                continue;
            }
            if let Some((qx, qy)) = route_position(note, c0m, observation.counter - 1) {
                if (qx, qy) == (observation.x, observation.y) {
                    report.route_late_one += 1;
                    continue;
                }
            }
            if let Some((qx, qy)) = route_position(note, c0m, observation.counter + 1) {
                if (qx, qy) == (observation.x, observation.y) {
                    report.route_early_one += 1;
                    continue;
                }
            }
            if (px - observation.x).abs() <= 1 && (py - observation.y).abs() <= 1 {
                report.route_subpixel += 1;
                continue;
            }
            report.route_unexplained += 1;
            if report.route_examples.len() < 12 {
                report.route_examples.push(format!(
                    "frame {} note {} counter {} c0m {}: route ({}, {}) game ({}, {})",
                    observation.frame,
                    observation.note,
                    observation.counter,
                    observation.c0m,
                    px,
                    py,
                    observation.x,
                    observation.y
                ));
            }
        }
    }

    fn scene_positions(&self) -> HashMap<u32, (i32, i32)> {
        self.scene()
            .notes
            .iter()
            .map(|note| (note.index, (note.x as i32, note.y as i32)))
            .collect()
    }
}

fn round_px(value: f64) -> i32 {
    if value >= 0.0 {
        (value + 0.5).floor() as i32
    } else {
        -((-value + 0.5).floor() as i32)
    }
}

/// Position of a note's route after `steps` route steps, rebuilt with `c0m` remaining steps at
/// the target. Mirrors the native `motion_real` verification.
fn route_position(note: &rbsim::RuntimeNote, c0m: i32, steps: i32) -> Option<(i32, i32)> {
    if steps < 0 {
        return None;
    }
    let (points, cmds) = rbsim::actor::note_route_points(note);
    let segments = rbsim::route::segments(&points, &cmds, c0m);
    let trajectory = rbsim::route::trajectory(note.entry, &segments, steps);
    trajectory
        .get(steps as usize)
        .map(|&(x, y)| (round_px(x), round_px(y)))
}

fn route_position_float(note: &rbsim::RuntimeNote, c0m: i32, steps: i32) -> Option<(f64, f64)> {
    if steps < 0 {
        return None;
    }
    let (points, cmds) = rbsim::actor::note_route_points(note);
    let segments = rbsim::route::segments(&points, &cmds, c0m);
    let trajectory = rbsim::route::trajectory(note.entry, &segments, steps);
    trajectory.get(steps as usize).copied()
}

fn scene_note(
    actor: &Actor,
    visual: &NoteVisual,
    note: &rbsim::RuntimeNote,
    gold: bool,
    trails: &TrailStore,
    frame: i32,
) -> SceneNote {
    // The tail lags the head by `body_window_steps` logic steps along the head's own pixel
    // trail: the body grows while the head flies, keeps its width while the flight continues,
    // and retracts once the head pins at the judgement line for the hold (the tail chases the
    // head). Before the head's trail starts the tail waits at its first recorded position,
    // so a reflected body grows out of the entry point exactly like the reference rendering.
    let mut tail_pos = None;
    let mut body_visible_px = 0.0;
    if visual.body_px > 0.0 {
        let lag = visual.body_window_steps.max(1.0) as i32;
        if let Some(tail) = trails.at(actor.note_index, frame - lag) {
            let dx = actor.x - tail.0;
            let dy = actor.y - tail.1;
            let width = ((dx * dx + dy * dy) as f32).sqrt().min(visual.body_px);
            if width > 0.5 {
                tail_pos = Some((tail.0 as f32, tail.1 as f32));
                body_visible_px = width;
            }
        }
    }
    SceneNote {
        index: actor.note_index as u32,
        kind: visual.kind,
        isset: note.isset,
        top: visual.top,
        local: visual.local,
        x: actor.x as f32,
        y: actor.y as f32,
        c0: actor.c0,
        counter: actor.route_counter(),
        waiting: actor.waiting,
        head_done: actor.head_done,
        source: note.source,
        chain_next: note.chain_next,
        gold,
        accelerated: gold && !actor.waiting,
        route_speed: visual.route_speed,
        switch_on: switch_body_on(actor, note),
        body_steps: visual.body_steps,
        body_px: visual.body_px,
        body_visible_px,
        tail_pos,
        body_window_steps: visual.body_window_steps,
        switch_points: note.switch_points.clone(),
        body_failed: actor.long.head_missed || actor.long.body_missed,
        body_angle: visual.body_angle,
    }
}

fn switch_body_on(actor: &Actor, note: &rbsim::RuntimeNote) -> bool {
    if actor.long.head_missed {
        return false;
    }
    let elapsed = (-actor.c0).max(0);
    let switches = note
        .switch_points
        .iter()
        .filter(|point| **point <= elapsed)
        .count();
    switches % 2 == 0
}

fn preview_visible(actor: &Actor, note: &rbsim::RuntimeNote) -> bool {
    let linger = match note.kind {
        Kind::Long => note.lol_frames,
        Kind::SwitchLong => note.switch_points.last().copied().unwrap_or(0).max(0),
        _ => 0,
    };
    if linger > 0 {
        return actor.c0 >= -(linger + 6);
    }
    if actor.x < -300 || actor.x > 1068 || actor.y < -300 || actor.y > 1660 {
        return false;
    }
    let total = actor
        .segments()
        .last()
        .map(|segment| segment.t1)
        .unwrap_or(0.0);
    actor.route_counter() as f32 <= total + 2.0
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
    fn long_body_speed_uses_the_route_polyline() {
        let chart =
            Chart::from_json(include_str!("../../../tests/fixtures/synthetic.json")).unwrap();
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
        let chart =
            Chart::from_json(include_str!("../../../tests/fixtures/synthetic.json")).unwrap();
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
        let chart =
            Chart::from_json(include_str!("../../../tests/fixtures/synthetic.json")).unwrap();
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
        let chart =
            Chart::from_json(include_str!("../../../tests/fixtures/synthetic.json")).unwrap();
        let runtime = Runtime::build(&chart, DEFAULT_SEED, 0);
        let long = &NoteVisual::new(runtime.note(2), runtime.bpm_at(runtime.note(2).arrival()));
        assert!(long.body_px <= 312.0);
        assert!(long.body_window_steps <= 30.0);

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
