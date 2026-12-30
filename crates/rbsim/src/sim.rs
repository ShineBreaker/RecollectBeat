//! The simulation: one song, stepped by its caller at the game's 60 Hz logic rate.
//!
//! The core never reads the wall clock, a display refresh rate or a device. Every call to
//! [`Sim::step`] advances exactly one logic step; the caller decides when that happens (contract
//! F17). The step order mirrors the game's loop:
//!
//! 1. judge the objects (local input touches, then the opponent's scheduled judgements, then the
//!    long-note bodies);
//! 2. advance every object: `c0 -= 1`, then the waiting-phase check or one route step;
//! 3. spawn the objects whose chart start is this frame (they are not advanced on their spawn
//!    step, which is what the captured game does).
//!
//!   Chart milliseconds were converted to steps at load. A press placed on step `F` is judged with
//!   `c0 = arrival - F + 1` for an on-time object: the object is not advanced on its spawn step, so
//!   its first judgeable state is the one shown at the spawn step. (The captured logs label that
//!   same state one frame earlier; the real-data test therefore feeds the game's observed judgement
//!   frames directly.)
//!
//!   Scaling: a press can be placed deterministically because the conversion is integer arithmetic;
//!   the caller decides how many steps pass between two `step` calls, and the judgement log depends
//!   only on the sequence of (step, touches) pairs — never on the wall clock or the render rate.

use crate::actor::Actor;
use crate::judge::{Grade, JudgeArea};

use crate::runtime::Runtime;
use crate::score::{end_bonus, gauge_tier, PlayerState};

mod contract;
mod judgement;
mod schedule;
pub use contract::{
    CpuOpponent, EventKind, JudgementEvent, JudgementLog, LocalPressProbe, OnTimeOpponent,
    OpponentOutcome, OpponentPolicy, StepReport, Touch,
};
use schedule::JudgementSchedule;

/// Number of periodic hold ticks for a long body, retained as the simulation API compatibility
/// entry point while the formula is owned by the runtime timing contract.
pub fn hold_tick_count(body_frames: i32) -> i32 {
    crate::runtime::hold_tick_count(body_frames)
}

/// A song being played.
pub struct Sim {
    runtime: Runtime,
    actors: Vec<Actor>,
    /// Note index -> whether the note's actor already exists.
    spawned: Vec<bool>,
    players: [PlayerState; 2],
    log: JudgementLog,
    opponent: Box<dyn OpponentPolicy>,
    /// Scheduled automatic judgements. In normal play only the opponent's objects are scheduled;
    /// in AutoPlay every object of both halves is.
    schedule: JudgementSchedule,
    used_touches: Vec<bool>,
    /// AutoPlay: judge every object of both halves at its arrival with JUST and keep every long /
    /// switch-long body, without touch input.
    autoplay: bool,
    infinite_just_reflec: bool,
    opponent_just_reflec: bool,
    /// Note indices ordered by chart start step (then file order), and the cursor.
    spawn_order: Vec<usize>,
    spawn_cursor: usize,
    frame: i32,
    units: [u32; 2],
    difficulty: rbchart::Difficulty,
    tiers: [usize; 2],
    /// Gauge rule carried by the play request (`+0x434`). It never follows the difficulty;
    /// the HUD and the HARD/HP life readouts select on it.
    gauge_mode: crate::GaugeMode,
    /// Scale of every touch judgement rectangle (`judge::JudgeArea`), a load-time play option.
    judge_area: JudgeArea,
    mods: crate::Mods,
    /// Chart length in seconds used by WindUp/WindDown per-note scoring.
    chart_duration_s: f64,
    windows_a: crate::judge::Windows,
    windows_b: crate::judge::Windows,
    mod_failure: Option<crate::ModFailure>,
    mod_failure_frame: Option<i32>,
    finalized: bool,
    /// Pre-19-mod compatibility: score with multiplier 1.0 and the old 9999 cap.
    legacy_scoring: bool,
}

impl Sim {
    /// Create a simulation whose first step processes `first_frame`.
    ///
    /// Chart start times can lie in the pre-roll (the loader clamps them to -150), so a caller
    /// that wants to see everything starts at or before the earliest start.
    pub fn new(runtime: Runtime, first_frame: i32, opponent: Box<dyn OpponentPolicy>) -> Sim {
        Sim::build(
            runtime,
            first_frame,
            opponent,
            crate::SimulationMode::Standard,
        )
    }

    /// Create an AutoPlay simulation: every object of both halves is judged at its arrival with
    /// JUST, and every long-note tick / switch-long point / tail is kept. Touch input is ignored.
    ///
    /// The scheduling is the same one the on-time opponent uses (the object is judged on the step
    /// whose `c0 == 1`, which is the game's arrival step), so an AutoPlay log is directly
    /// comparable with a perfect on-time play. This is the mode the web viewer uses for chart
    /// inspection and for arcade comparisons that must not depend on local input.
    pub fn new_autoplay(runtime: Runtime, first_frame: i32) -> Sim {
        Sim::build(
            runtime,
            first_frame,
            Box::new(OnTimeOpponent),
            crate::SimulationMode::AutoPlay,
        )
    }

    fn build(
        runtime: Runtime,
        first_frame: i32,
        opponent: Box<dyn OpponentPolicy>,
        mode: crate::SimulationMode,
    ) -> Sim {
        let n = runtime.len();
        let mut units = [0u32; 2];
        let mut players = [PlayerState::default(), PlayerState::default()];
        for note in runtime.notes() {
            let count = note.judgement_units() as u32;
            units[note.chart_side_index()] += count;
            // counts each head and SO point at weight six. A hold
            // tail and all periodic ticks count at weight one.
            let full_weight = 1 + note.switch_points.len() as u32 + note.slider_points.len() as u32;
            players[note.player_index()].max_weight += count + 5 * full_weight;
        }
        let tiers = [
            gauge_tier(runtime.base_object_count(0)),
            gauge_tier(runtime.base_object_count(1)),
        ];
        let side = usize::from(runtime.player_side());
        if side == 2 {
            players[0].reflec_limit = runtime.reflec_limits.iter().sum();
        } else {
            players[0].reflec_limit = runtime.reflec_limits[side];
            players[1].reflec_limit = runtime.reflec_limits[side ^ 1];
        }
        let spawn_order = runtime.spawn_order();
        let mut mods = crate::Mods::default();
        let autoplay = mode == crate::SimulationMode::AutoPlay;
        if autoplay {
            mods.autoplay = true;
        }
        let windows_a = crate::mods::windows_a(mods);
        let windows_b = crate::mods::windows_b(mods);
        let chart_duration_s = if runtime.chart_length_ms() > 0 {
            f64::from(runtime.chart_length_ms()) / 1000.0
        } else {
            // Match rbviewer-core's `compute_end_frame` fallback for zero-length charts.
            let mut last = 0;
            for note in runtime.notes() {
                last = last.max(note.arrival() + note.body_frames() + 120);
            }
            let end_frame = (last + 60).max(first_frame + 60);
            (f64::from(end_frame) / 60.0).max(1.0)
        };
        Sim {
            runtime,
            actors: Vec::new(),
            spawned: vec![false; n],
            players,
            log: JudgementLog::default(),
            opponent,
            schedule: JudgementSchedule::default(),
            used_touches: Vec::new(),
            autoplay,
            infinite_just_reflec: false,
            opponent_just_reflec: true,
            spawn_order,
            spawn_cursor: 0,
            frame: first_frame - 1,
            units,
            difficulty: rbchart::Difficulty::Basic,
            tiers,
            gauge_mode: crate::GaugeMode::default(),
            judge_area: JudgeArea::default(),
            mods,
            chart_duration_s,
            windows_a,
            windows_b,
            mod_failure: None,
            mod_failure_frame: None,
            finalized: false,
            legacy_scoring: false,
        }
    }

    /// Whether this simulation runs the all-perfect AutoPlay mode.
    pub fn autoplay(&self) -> bool {
        self.autoplay
    }

    pub fn set_mods(&mut self, mods: crate::Mods) {
        self.infinite_just_reflec = mods.infinite_just_reflec;
        self.mods = mods;
        self.windows_a = crate::mods::windows_a(mods);
        self.windows_b = crate::mods::windows_b(mods);
        self.autoplay = self.autoplay || mods.autoplay;
    }

    /// Chart duration used by ramp rate mods to compute each note's instant rate.
    pub fn set_chart_duration_s(&mut self, duration_s: f64) {
        if duration_s.is_finite() && duration_s > 0.0 {
            self.chart_duration_s = duration_s;
        }
    }

    /// Pre-19-mod replay compatibility: ignore mod score multipliers and restore the 9999 cap.
    pub fn set_legacy_scoring(&mut self, legacy: bool) {
        self.legacy_scoring = legacy;
        let cap = legacy.then_some(9999);
        for player in &mut self.players {
            player.score_cap = cap;
            player.refresh_score();
        }
    }

    pub fn mods(&self) -> crate::Mods {
        self.mods
    }

    /// Per-note score multiplier for the local player. Ramp rate mods use the note's
    /// arrival fraction of the chart duration; the opponent stays at 1.0.
    fn score_multiplier_at(&self, arrival_frame: i32) -> f64 {
        if self.legacy_scoring {
            return 1.0;
        }
        if let Some(rate) = self.mods.rate {
            if matches!(
                rate.kind,
                crate::RateKind::WindUp | crate::RateKind::WindDown
            ) {
                let arrival_s = f64::from(arrival_frame) / 60.0;
                let frac = if self.chart_duration_s > 0.0 {
                    (arrival_s / self.chart_duration_s).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let instant = f64::from(rate.initial)
                    + (f64::from(rate.final_rate) - f64::from(rate.initial)) * frac;
                return self.mods.score_multiplier_at_rate(instant);
            }
        }
        self.mods.score_multiplier()
    }

    pub fn mod_failure(&self) -> Option<crate::ModFailure> {
        self.mod_failure
    }

    pub fn mod_failure_frame(&self) -> Option<i32> {
        self.mod_failure_frame
    }

    pub fn set_opponent_level(&mut self, level: u8) {
        self.opponent = Box::new(CpuOpponent::new(level));
    }

    pub fn set_infinite_just_reflec(&mut self, enabled: bool) {
        self.infinite_just_reflec = enabled;
        self.mods.infinite_just_reflec = enabled;
    }

    pub fn infinite_just_reflec(&self) -> bool {
        self.infinite_just_reflec
    }

    pub fn set_opponent_just_reflec(&mut self, enabled: bool) {
        self.opponent_just_reflec = enabled;
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    pub fn frame(&self) -> i32 {
        self.frame
    }

    pub fn players(&self) -> &[PlayerState; 2] {
        &self.players
    }

    pub fn set_difficulty(&mut self, difficulty: rbchart::Difficulty) {
        self.difficulty = difficulty;
    }

    /// Select the gauge rule carried by the play request. It is a play option, never a
    /// function of the difficulty.
    pub fn set_gauge_mode(&mut self, gauge_mode: crate::GaugeMode) {
        self.gauge_mode = gauge_mode;
    }

    pub fn gauge_mode(&self) -> crate::GaugeMode {
        self.gauge_mode
    }

    /// Set the scale of every touch judgement rectangle. It is a load-time play option (contract
    /// F17: the same touches must produce the same log, so the area never changes mid-play).
    ///
    /// The rectangle is a product extension; [`judge_rect`](crate::judge::judge_rect) documents
    /// how the scale applies.
    pub fn set_judge_area(&mut self, judge_area: JudgeArea) {
        self.judge_area = judge_area;
    }

    pub fn log(&self) -> &JudgementLog {
        &self.log
    }

    pub fn actors(&self) -> &[Actor] {
        &self.actors
    }

    /// Remove actors that finished before the next simulation step.
    ///
    /// The playback layer calls this only after recording the dead actor's final trail entry;
    /// direct simulation callers keep the full actor history for inspection.
    pub fn compact_dead_actors(&mut self) {
        self.actors.retain(|actor| actor.alive);
    }

    /// The judgement units of one chart side (used by the end bonus).
    pub fn units(&self, chart_side: usize) -> u32 {
        self.units[chart_side]
    }

    pub fn player_units(&self, player: usize) -> u32 {
        let side = usize::from(self.runtime.player_side());
        if side == 2 {
            // Both halves feed player 0's counters in dual play.
            if player == 0 {
                self.units.iter().sum()
            } else {
                0
            }
        } else {
            self.units[side ^ player]
        }
    }

    /// One logic step. `touches` is the complete set of contacts during this step.
    pub fn step(&mut self, touches: &[Touch]) -> Result<StepReport, String> {
        self.frame += 1;
        let frame = self.frame;
        let mut report = StepReport::default();

        // --- 1. judge ------------------------------------------------------------------------
        // Local side: every live object of the local chart half reacts to the touches. A press
        // claims at most one object; the object order is the spawn order. AutoPlay ignores the
        // touches: its hits are scheduled when the objects spawn and applied below.
        let count = self.actors.len();
        if !self.autoplay {
            let mut used = std::mem::take(&mut self.used_touches);
            used.clear();
            used.resize(touches.len(), false);
            for i in 0..count {
                if self.actors[i].alive {
                    report.events += self.judge_actor(i, frame, touches, &mut used)?;
                }
            }
            self.used_touches = used;
        }

        // Apply the scheduled judgements of this frame (the opponent in normal play, both halves
        // in AutoPlay).
        let scheduled = self.schedule.take_for_frame(frame);
        if !scheduled.is_empty() {
            let carried = self.schedule.pending_len();
            // `scheduled_judge` can spawn reflection targets, and `spawn_note` appends their own
            // scheduled hit to the queue. The schedule keeps those new entries ahead of the
            // carried-over future entries when this frame finishes.
            for entry in &scheduled {
                report.events += self.scheduled_judge(entry.note_index, entry.grade)?;
            }
            self.schedule.finish_frame(scheduled, carried);
        }

        // Long-note bodies. In AutoPlay every body of both halves is kept; in normal play only
        // the opponent's bodies are driven here (the local body needs touch contact).
        report.events += self.judge_automatic_bodies()?;

        // --- 2. advance -----------------------------------------------------------------
        for i in 0..count {
            let actor = &mut self.actors[i];
            if !actor.alive || actor.spawn_frame == frame {
                continue;
            }
            let note = &self.runtime.notes()[actor.note_index];
            if self.infinite_just_reflec || self.players[0].gauge >= 100 {
                if let Some((route, right)) = actor.reflec_swipe(frame, touches) {
                    actor.start_reflec(note, frame, route, right)?;
                    if !self.infinite_just_reflec {
                        self.players[0].gauge -= 100;
                    }
                    self.players[0].reflec_launches += 1;
                    self.players[0].bonus_score += 10;
                    self.players[0].refresh_score();
                    continue;
                }
            }
            let wait_bpm = if actor.waiting {
                self.runtime.bpm_at(note.arrival())
            } else {
                0.0
            };
            actor.advance(frame, wait_bpm)?;
            actor.sync_slider_head(note)?;
        }

        // --- 3. spawn -------------------------------------------------------------------
        // The chart file order is not guaranteed to be time-sorted, so the spawn schedule is
        // sorted by start step (stable by file index) at construction.
        while self.spawn_cursor < self.spawn_order.len() {
            let index = self.spawn_order[self.spawn_cursor];
            if self.runtime.note(index).start_frames > frame {
                break;
            }
            if !self.spawned[index] && self.runtime.note(index).source_index().is_none() {
                self.spawn_note(index, frame)?;
                report.spawned += 1;
            }
            self.spawn_cursor += 1;
        }

        //, : both display counters follow the charge after gameplay.
        for player in &mut self.players {
            // copies the target, or moves one point while rolling.
            let target = player.score_target();
            if player.score_rolling {
                player.display_score += (target - player.display_score).signum();
                player.score_rolling = player.display_score != target;
            } else {
                player.display_score = target;
            }
            player.display_gauge += (player.gauge - player.display_gauge).clamp(-10, 2);
            let clear = player.clear_basis_points(self.difficulty) / 10;
            player.clear_display += (clear - player.clear_display).clamp(-100, 100);
        }
        for player in &mut self.players {
            if player.life.current == 0 && player.failed_frame.is_none() {
                player.failed_frame = Some(frame);
            }
        }
        Ok(report)
    }

    /// Spawn the actor of `note_index` now, and schedule the automatic judgement if this is an
    /// AutoPlay run (both halves) or an opponent object in normal play.
    fn spawn_note(&mut self, note_index: usize, frame: i32) -> Result<(), String> {
        let note = self.runtime.note(note_index);
        let actor = Actor::spawn(note, frame)?;
        let arrival = frame + actor.c0;
        self.spawned[note_index] = true;
        self.actors.push(actor);
        let outcome = if self.autoplay {
            OpponentOutcome::Hit {
                grade: Grade::Just,
                offset: 0,
            }
        } else if !note.is_local() {
            // The toggle controls CPU action on reflected targets, never whether the target
            // exists in the scene. A disabled CPU lets the object time out normally.
            if !self.opponent_just_reflec && note.source_index().is_some() {
                OpponentOutcome::Skip
            } else {
                self.opponent.decide(note)
            }
        } else {
            return Ok(());
        };
        if let OpponentOutcome::Hit { grade, offset } = outcome {
            self.schedule
                .push((arrival + offset).max(frame), note_index, grade);
        }
        Ok(())
    }

    /// Spawn the reflection targets of a judged object.
    fn spawn_reflections(
        &mut self,
        note_index: usize,
        frame: i32,
        contact: Option<u64>,
    ) -> Result<(), String> {
        let target_count = self.runtime.note(note_index).reflect_notes.len();
        for target_index in 0..target_count {
            let t = self.runtime.note(note_index).reflect_notes[target_index] as usize;
            if t < self.spawned.len() && !self.spawned[t] {
                self.spawn_note(t, frame)?;
                let note = self.runtime.note(t);
                if let Some(id) = contact.filter(|_| {
                    !note.is_local() && note.also_reflected == 0 && !note.is_chain_member()
                }) {
                    self.actors
                        .last_mut()
                        .ok_or_else(|| format!("reflection note {t} was not spawned"))?
                        .track_reflec_press(id);
                }
                // Reflections are not spawned by the spawn loop, so the hint may have passed
                // their chart start already; that is fine, `spawn_note` uses `frame`.
            }
        }
        Ok(())
    }

    /// Apply the end-of-song combo bonus once.
    pub fn finalize(&mut self) -> [i32; 2] {
        if self.finalized {
            return [0, 0];
        }
        self.finalized = true;
        let mut bonus = [0, 0];
        for (side, slot) in bonus.iter_mut().enumerate() {
            let b = end_bonus(&self.players[side], self.player_units(side));
            *slot = b;
            self.players[side].bonus_score += b;
            self.players[side].refresh_score();
            self.players[side].display_bonus = 0;
        }
        bonus
    }
}
