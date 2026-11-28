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
//! Chart milliseconds were converted to steps at load. A press placed on step `F` is judged with
//! `c0 = arrival - F + 1` for an on-time object: the object is not advanced on its spawn step, so
//! its first judgeable state is the one shown at the spawn step. (The captured logs label that
//! same state one frame earlier; the real-data test therefore feeds the game's observed judgement
//! frames directly.)
//!
//! Scaling: a press can be placed deterministically because the conversion is integer arithmetic;
//! the caller decides how many steps pass between two `step` calls, and the judgement log depends
//! only on the sequence of (step, touches) pairs — never on the wall clock or the render rate.

use rbchart::Kind;

use crate::actor::Actor;
use crate::judge::{bucket_for, grade_for_hit, point_in_rect_with_width, Grade, WINDOWS_A};

use crate::runtime::{Runtime, RuntimeNote};
use crate::score::{end_bonus, gauge_tier, PlayerState};

/// A touch state for one logic step.
///
/// `is_new` is the engine's "new press" phase: only a new press can claim a tap or slide
/// object. A touch present with `is_new == false` is a continuous contact (it only matters for
/// long notes). Removing a touch from the list is a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Touch {
    pub x: i32,
    pub y: i32,
    pub is_new: bool,
}

impl Touch {
    pub fn new_press(x: i32, y: i32) -> Touch {
        Touch { x, y, is_new: true }
    }

    pub fn hold(x: i32, y: i32) -> Touch {
        Touch {
            x,
            y,
            is_new: false,
        }
    }
}

/// What the opponent does with one object of its half.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpponentOutcome {
    /// Judge the object at `arrival + offset` steps with `grade`.
    Hit { grade: Grade, offset: i32 },
    /// Never hit it; it will MISS when it passes the line.
    Skip,
}

/// Per-note opponent decisions.
///
/// The arcade single-player opponent is a local CPU that pre-rolls a target grade for every
/// object (ledger K38). Its distribution is not decoded, so the simulation defaults to "hit
/// everything exactly on time", which is also the product decision. Tests can supply explicit
/// per-note outcomes.
pub trait OpponentPolicy {
    /// Decided once, when the object spawns.
    fn decide(&mut self, note: &RuntimeNote) -> OpponentOutcome;
    /// Does the opponent keep a long note held after its head? The arcade CPU does.
    fn holds_long(&self) -> bool {
        true
    }
}

/// The default opponent: every object is hit at its arrival with JUST.
#[derive(Debug, Default, Clone, Copy)]
pub struct OnTimeOpponent;

impl OpponentPolicy for OnTimeOpponent {
    fn decide(&mut self, _note: &RuntimeNote) -> OpponentOutcome {
        OpponentOutcome::Hit {
            grade: Grade::Just,
            offset: 0,
        }
    }
}

/// Event families recorded in the judgement log (the game's judge "kind" values are in the
/// comments where they are established).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventKind {
    /// A tap/slide hit, or a long/switch head hit (kind 0/1).
    Hit,
    /// The head of a long note was missed at `c0 <= -10` (kind 2).
    HeadMiss,
    /// A hold tick was kept (kind 4).
    TickKeep,
    /// A hold tick was missed (kind 4).
    TickMiss,
    /// The tail was kept (kind 6).
    TailKeep,
    /// The tail was missed (kind 6).
    TailMiss,
    /// A switch-long point action was performed (single source; unverified).
    PointKeep,
    /// A switch-long point was missed (single source; unverified).
    PointMiss,
    /// An unhit object passed the line (kind 2 for normal objects).
    AutoMiss,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::Hit => "hit",
            EventKind::HeadMiss => "head-miss",
            EventKind::TickKeep => "tick-keep",
            EventKind::TickMiss => "tick-miss",
            EventKind::TailKeep => "tail-keep",
            EventKind::TailMiss => "tail-miss",
            EventKind::PointKeep => "point-keep",
            EventKind::PointMiss => "point-miss",
            EventKind::AutoMiss => "auto-miss",
        }
    }

    /// The game's judge kind used by the gauge exception (a tick MISS is kind 4).
    fn judge_kind(self) -> u32 {
        match self {
            EventKind::Hit => 0,
            EventKind::HeadMiss => 2,
            EventKind::TickKeep | EventKind::TickMiss => 4,
            EventKind::TailKeep | EventKind::TailMiss => 6,
            EventKind::PointKeep => 1,
            EventKind::PointMiss => 5,
            EventKind::AutoMiss => 2,
        }
    }
}

/// One judgement event. Together the events are the complete, deterministic output of a play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgementEvent {
    pub frame: i32,
    /// 0 = local player, 1 = opponent.
    pub player: u8,
    pub note_index: usize,
    pub note_id: u16,
    pub kind: EventKind,
    pub grade: Grade,
    pub c0: i32,
    pub x: i32,
    pub y: i32,
}

/// Append-only judgement log with a deterministic text form and a stable hash.
#[derive(Debug, Clone, Default)]
pub struct JudgementLog {
    events: Vec<JudgementEvent>,
}

impl JudgementLog {
    pub fn events(&self) -> &[JudgementEvent] {
        &self.events
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }

    fn push(&mut self, event: JudgementEvent) {
        self.events.push(event);
    }

    /// One line per event, tab separated. The format is part of the test contract: the same
    /// inputs must produce byte-identical text on every platform.
    pub fn to_text(&self) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(self.events.len() * 40);
        for e in &self.events {
            let _ = writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{},{}",
                e.frame,
                e.player,
                e.note_index,
                e.note_id,
                e.kind.as_str(),
                e.grade.as_str(),
                e.c0,
                e.x,
                e.y
            );
        }
        out
    }

    /// FNV-1a 64 of the text form.
    pub fn hash(&self) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for byte in self.to_text().bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
}

/// What one step did.
#[derive(Debug, Clone, Copy, Default)]
pub struct StepReport {
    pub events: usize,
    pub spawned: usize,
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
    /// Scheduled automatic judgements: (frame, note index, grade). In normal play only the
    /// opponent's objects are scheduled; in AutoPlay every object of both halves is.
    pending: Vec<(i32, usize, Grade)>,
    /// AutoPlay: judge every object of both halves at its arrival with JUST and keep every long /
    /// switch-long body, without touch input.
    autoplay: bool,
    /// Note indices ordered by chart start step (then file order), and the cursor.
    spawn_order: Vec<usize>,
    spawn_cursor: usize,
    frame: i32,
    units: [u32; 2],
    tiers: [usize; 2],
    finalized: bool,
}

impl Sim {
    /// Create a simulation whose first step processes `first_frame`.
    ///
    /// Chart start times can lie in the pre-roll (the loader clamps them to -150), so a caller
    /// that wants to see everything starts at or before the earliest start.
    pub fn new(runtime: Runtime, first_frame: i32, opponent: Box<dyn OpponentPolicy>) -> Sim {
        Sim::build(runtime, first_frame, opponent, false)
    }

    /// Create an AutoPlay simulation: every object of both halves is judged at its arrival with
    /// JUST, and every long-note tick / switch-long point / tail is kept. Touch input is ignored.
    ///
    /// The scheduling is the same one the on-time opponent uses (the object is judged on the step
    /// whose `c0 == 1`, which is the game's arrival step), so an AutoPlay log is directly
    /// comparable with a perfect on-time play. This is the mode the web viewer uses for chart
    /// inspection and for arcade comparisons that must not depend on local input.
    pub fn new_autoplay(runtime: Runtime, first_frame: i32) -> Sim {
        Sim::build(runtime, first_frame, Box::new(OnTimeOpponent), true)
    }

    fn build(
        runtime: Runtime,
        first_frame: i32,
        opponent: Box<dyn OpponentPolicy>,
        autoplay: bool,
    ) -> Sim {
        let n = runtime.len();
        let mut units = [0u32; 2];
        for note in runtime.notes() {
            units[note.side as usize] += note.judgement_units() as u32;
        }
        let tiers = [
            gauge_tier(runtime.base_object_count(0)),
            gauge_tier(runtime.base_object_count(1)),
        ];
        let mut spawn_order: Vec<usize> = (0..n).collect();
        spawn_order.sort_by_key(|&i| (runtime.note(i).start_frames, i));
        Sim {
            runtime,
            actors: Vec::new(),
            spawned: vec![false; n],
            players: [PlayerState::default(), PlayerState::default()],
            log: JudgementLog::default(),
            opponent,
            pending: Vec::new(),
            autoplay,
            spawn_order,
            spawn_cursor: 0,
            frame: first_frame - 1,
            units,
            tiers,
            finalized: false,
        }
    }

    /// Whether this simulation runs the all-perfect AutoPlay mode.
    pub fn autoplay(&self) -> bool {
        self.autoplay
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

    /// One logic step. `touches` is the complete set of contacts during this step.
    pub fn step(&mut self, touches: &[Touch]) -> StepReport {
        self.frame += 1;
        let frame = self.frame;
        let mut report = StepReport::default();

        // --- 1. judge ------------------------------------------------------------------------
        // Local side: every live object of the local chart half reacts to the touches. A press
        // claims at most one object; the object order is the spawn order. AutoPlay ignores the
        // touches: its hits are scheduled when the objects spawn and applied below.
        let mut used = vec![false; touches.len()];
        let count = self.actors.len();
        if !self.autoplay {
            for i in 0..count {
                if self.actors[i].alive {
                    report.events += self.judge_actor(i, frame, touches, &mut used);
                }
            }
        }

        // Apply the scheduled judgements of this frame (the opponent in normal play, both halves
        // in AutoPlay).
        let pending = std::mem::take(&mut self.pending);
        let mut remaining = Vec::with_capacity(pending.len());
        for (when, note_index, grade) in pending {
            if when == frame {
                // `scheduled_judge` can spawn reflection targets, and `spawn_note` appends their
                // own scheduled hit to `self.pending`; keep those new entries instead of
                // overwriting them with the carry-over list.
                report.events += self.scheduled_judge(note_index, grade);
            } else if when > frame {
                remaining.push((when, note_index, grade));
            }
        }
        self.pending.extend(remaining);

        // Long-note bodies. In AutoPlay every body of both halves is kept; in normal play only
        // the opponent's bodies are driven here (the local body needs touch contact).
        if self.autoplay {
            report.events += self.autoplay_bodies();
        } else {
            report.events += self.judge_opponent_bodies();
        }

        // --- 2. advance -----------------------------------------------------------------
        for i in 0..count {
            let actor = &mut self.actors[i];
            if !actor.alive || actor.spawn_frame == frame {
                continue;
            }
            let note = &self.runtime.notes()[actor.note_index];
            let wait_bpm = self.runtime.bpm_at(note.arrival());
            actor.advance(frame, wait_bpm, note.is_source);
        }

        // --- 3. spawn -------------------------------------------------------------------
        // The chart file order is not guaranteed to be time-sorted, so the spawn schedule is
        // sorted by start step (stable by file index) at construction.
        while self.spawn_cursor < self.spawn_order.len() {
            let index = self.spawn_order[self.spawn_cursor];
            if self.runtime.note(index).start_frames > frame {
                break;
            }
            if !self.spawned[index] && self.runtime.note(index).source == -1 {
                self.spawn_note(index, frame);
                report.spawned += 1;
            }
            self.spawn_cursor += 1;
        }

        report
    }

    /// Spawn the actor of `note_index` now, and schedule the automatic judgement if this is an
    /// AutoPlay run (both halves) or an opponent object in normal play.
    fn spawn_note(&mut self, note_index: usize, frame: i32) {
        let note = self.runtime.note(note_index).clone();
        let actor = Actor::spawn(&note, frame);
        self.spawned[note_index] = true;
        self.actors.push(actor);
        if self.autoplay {
            // The effective arrival of a late-spawned reflection is the spawn frame plus its
            // remaining steps, not the chart arrival.
            let remaining = self.actors.last().map(|a| a.c0).unwrap_or(note.fly_frames);
            self.pending
                .push(((frame + remaining).max(frame), note_index, Grade::Just));
        } else if note.f148 == 1 {
            let outcome = self.opponent.decide(&note);
            if let OpponentOutcome::Hit { grade, offset } = outcome {
                // The effective arrival of a late-spawned reflection is the spawn frame plus its
                // remaining steps, not the chart arrival.
                let remaining = self.actors.last().map(|a| a.c0).unwrap_or(note.fly_frames);
                self.pending
                    .push(((frame + remaining + offset).max(frame), note_index, grade));
            }
        }
    }

    /// Spawn the reflection targets of a judged object.
    fn spawn_reflections(&mut self, note_index: usize, frame: i32) {
        let targets = self.runtime.note(note_index).reflect_notes.clone();
        for target in targets {
            let t = target as usize;
            if t < self.spawned.len() && !self.spawned[t] {
                self.spawn_note(t, frame);
                // Reflections are not spawned by the spawn loop, so the hint may have passed
                // their chart start already; that is fine, `spawn_note` uses `frame`.
            }
        }
    }

    /// Record one event for `player` and update the score/gauge. The argument list mirrors the
    /// event fields; splitting it into a struct would only move the same data around.
    #[allow(clippy::too_many_arguments)]
    fn record(
        &mut self,
        player: usize,
        note_index: usize,
        kind: EventKind,
        grade: Grade,
        c0: i32,
        x: i32,
        y: i32,
    ) -> usize {
        let note = self.runtime.note(note_index);
        let event = JudgementEvent {
            frame: self.frame,
            player: player as u8,
            note_index,
            note_id: note.id,
            kind,
            grade,
            c0,
            x,
            y,
        };
        self.log.push(event);
        let bucket = bucket_for(grade, c0);
        let is_type1 = note.kind == Kind::Long;
        let tier = self.tiers[note.side as usize];
        self.players[player].apply(grade, c0, bucket, is_type1, kind.judge_kind(), tier);
        1
    }

    /// Judge one actor on the local side. Returns the number of events produced.
    fn judge_actor(
        &mut self,
        actor_index: usize,
        frame: i32,
        touches: &[Touch],
        used: &mut [bool],
    ) -> usize {
        let note_index = self.actors[actor_index].note_index;
        let note = self.runtime.note(note_index).clone();
        let is_local = note.f148 == 0;
        let kind = note.kind;
        let is_long = matches!(kind, Kind::Long | Kind::SwitchLong);
        let line_y = note.geo.judge_line(note.route_side);
        let mut events = 0;

        if !is_local {
            // The opponent's objects are not touch-driven; only their time-out is checked here.
            if !is_long && !self.actors[actor_index].head_done && !self.actors[actor_index].waiting
            {
                let actor = &self.actors[actor_index];
                let passed = note.geo.passed(note.route_side, actor.y);
                if passed {
                    let (c0, x, y) = (actor.c0, actor.x, actor.y);
                    events +=
                        self.record(1, note_index, EventKind::AutoMiss, Grade::Miss, c0, x, y);
                    self.actors[actor_index].alive = false;
                    // A timed-out object is gone: its scheduled hit (the opponent policy or
                    // AutoPlay) must not fire later, or the object would be judged twice. This
                    // triggers when the opponent policy schedules a hit so late that the object
                    // passes the line first, or when the policy never decides at all.
                    self.pending.retain(|(_, idx, _)| *idx != note_index);
                }
            }
            return events;
        }

        if !is_long {
            if self.actors[actor_index].head_done {
                return 0;
            }
            // Out of time? The captured game records the MISS on the step where the object's y
            // is already past the line by 106 px (y > 1204 at speed 1), before any input could
            // claim it. The pass margin scales with the speed factor, so the timing is the same
            // at every HI-SPEED.
            let passed = note.geo.passed(note.route_side, self.actors[actor_index].y);
            if passed {
                let (c0, x, y) = (
                    self.actors[actor_index].c0,
                    self.actors[actor_index].x,
                    self.actors[actor_index].y,
                );
                events += self.record(0, note_index, EventKind::AutoMiss, Grade::Miss, c0, x, y);
                self.actors[actor_index].alive = false;
                self.pending.retain(|(_, idx, _)| *idx != note_index);
                self.spawn_reflections(note_index, frame);
                return events;
            }
            if let Some(touch_index) =
                first_press(&self.actors[actor_index], &note, touches, used, line_y)
            {
                used[touch_index] = true;
                let actor = &self.actors[actor_index];
                let grade = grade_for_hit(WINDOWS_A, actor.c0);
                let (c0, x, y) = (actor.c0, actor.x, actor.y);
                events += self.record(0, note_index, EventKind::Hit, grade, c0, x, y);
                let actor = &mut self.actors[actor_index];
                actor.head_done = true;
                actor.alive = false;
                self.spawn_reflections(note_index, frame);
            }
            return events;
        }

        // Long notes and switch long notes: head, then body.
        if !self.actors[actor_index].head_done {
            let c0 = self.actors[actor_index].c0;
            if c0 <= -10 {
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                events += self.record(0, note_index, EventKind::HeadMiss, Grade::Miss, c0, x, y);
                let actor = &mut self.actors[actor_index];
                actor.head_done = true;
                actor.long.head_missed = true;
            } else if let Some(touch_index) =
                first_press(&self.actors[actor_index], &note, touches, used, line_y)
            {
                used[touch_index] = true;
                let actor = &self.actors[actor_index];
                let grade = grade_for_hit(WINDOWS_A, actor.c0);
                let (c0, x, y) = (actor.c0, actor.x, actor.y);
                events += self.record(0, note_index, EventKind::Hit, grade, c0, x, y);
                let actor = &mut self.actors[actor_index];
                actor.head_done = true;
                actor.long.head = Some(grade.index() as u8);
                self.spawn_reflections(note_index, frame);
            }
        }
        if !self.actors[actor_index].head_done {
            return events;
        }

        // Hold state: a contact inside the object's rectangle right now. A missed head can never
        // be held (nothing was pressed on it).
        let held = !self.actors[actor_index].long.head_missed
            && touches.iter().any(|t| {
                point_in_rect_with_width(
                    kind,
                    note.top,
                    note.t190,
                    note.isset,
                    self.actors[actor_index].x,
                    self.actors[actor_index].y,
                    t.x,
                    t.y,
                    line_y,
                )
            });

        if kind == Kind::Long {
            let lol = note.lol_frames;
            let ticks = hold_tick_count(lol);
            let c0 = self.actors[actor_index].c0;
            while self.actors[actor_index].long.ticks_done < ticks {
                let next = -15 - 10 * self.actors[actor_index].long.ticks_done;
                if c0 > next {
                    break;
                }
                if !held && !self.actors[actor_index].long.head_missed {
                    // Head hit but the note is not held: the tick event is discarded (no MISS,
                    // no score). Ledger K49 and the special-objects report.
                    self.actors[actor_index].long.ticks_done += 1;
                    continue;
                }
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                let (event_kind, grade) = if held {
                    (EventKind::TickKeep, Grade::Keep)
                } else {
                    (EventKind::TickMiss, Grade::Miss)
                };
                events += self.record(0, note_index, event_kind, grade, c0, x, y);
                if grade == Grade::Miss {
                    self.actors[actor_index].long.body_missed = true;
                }
                self.actors[actor_index].long.ticks_done += 1;
            }
            let tail_keep = -(lol + 1);
            let tail_miss = -(lol + 6);
            if !self.actors[actor_index].long.ended && held && c0 <= tail_keep {
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                events += self.record(0, note_index, EventKind::TailKeep, Grade::Keep, c0, x, y);
                self.actors[actor_index].long.ended = true;
                self.actors[actor_index].alive = false;
            } else if !self.actors[actor_index].long.ended && !held && c0 <= tail_miss {
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                events += self.record(0, note_index, EventKind::TailMiss, Grade::Miss, c0, x, y);
                self.actors[actor_index].long.body_missed = true;
                self.actors[actor_index].long.ended = true;
                self.actors[actor_index].alive = false;
            }
        } else {
            // Switch long note: on segments require contact, off segments require release. The
            // boundaries use the B window, and periodic body ticks use their segment state.
            let points = note.switch_points.clone();
            let c0 = self.actors[actor_index].c0;
            let body_ticks = hold_tick_count(points.last().copied().unwrap_or(0));
            while self.actors[actor_index].long.body_ticks_done < body_ticks {
                let tick = self.actors[actor_index].long.body_ticks_done;
                let due = -15 - 10 * tick;
                if c0 > due {
                    break;
                }
                let required_on = switch_segment_on(&points, (-c0).max(0));
                let contact = touches.iter().any(|t| {
                    point_in_rect_with_width(
                        kind,
                        note.top,
                        note.t190,
                        note.isset,
                        self.actors[actor_index].x,
                        self.actors[actor_index].y,
                        t.x,
                        t.y,
                        line_y,
                    )
                });
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                let (event_kind, grade) = if contact == required_on {
                    (EventKind::TickKeep, Grade::Keep)
                } else {
                    (EventKind::TickMiss, Grade::Miss)
                };
                events += self.record(0, note_index, event_kind, grade, c0, x, y);
                if grade == Grade::Miss {
                    self.actors[actor_index].long.body_missed = true;
                }
                self.actors[actor_index].long.body_ticks_done += 1;
            }
            while self.actors[actor_index].long.ticks_done < points.len() as i32 {
                let idx = self.actors[actor_index].long.ticks_done as usize;
                let due = -points[idx];
                // Every switch-long point uses the B window (ledger K51).
                let point_c0 = c0 - due;
                if point_c0 > 5 {
                    break;
                }
                let required_on = switch_segment_on(&points, points[idx]);
                let contact = touches.iter().any(|t| {
                    point_in_rect_with_width(
                        kind,
                        note.top,
                        note.t190,
                        note.isset,
                        self.actors[actor_index].x,
                        self.actors[actor_index].y,
                        t.x,
                        t.y,
                        line_y,
                    )
                });
                let new_press = touches.iter().any(|t| {
                    t.is_new
                        && point_in_rect_with_width(
                            kind,
                            note.top,
                            note.t190,
                            note.isset,
                            self.actors[actor_index].x,
                            self.actors[actor_index].y,
                            t.x,
                            t.y,
                            line_y,
                        )
                });
                let within = (-9..=9).contains(&point_c0);
                let ok = if required_on { new_press } else { !contact };
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                if within && ok {
                    events += self.record(
                        0,
                        note_index,
                        EventKind::PointKeep,
                        Grade::Keep,
                        point_c0,
                        x,
                        y,
                    );
                    self.actors[actor_index].long.ticks_done += 1;
                } else if point_c0 < -9 {
                    events += self.record(
                        0,
                        note_index,
                        EventKind::PointMiss,
                        Grade::Miss,
                        point_c0,
                        x,
                        y,
                    );
                    self.actors[actor_index].long.body_missed = true;
                    self.actors[actor_index].long.ticks_done += 1;
                } else {
                    break;
                }
            }
            let last = points.last().copied().unwrap_or(0);
            if !self.actors[actor_index].long.ended && c0 <= -(last + 6) {
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                let required_on = switch_segment_on(&points, last);
                let kept = held == required_on;
                let grade = if kept { Grade::Keep } else { Grade::Miss };
                let event_kind = if kept {
                    EventKind::TailKeep
                } else {
                    EventKind::TailMiss
                };
                events += self.record(0, note_index, event_kind, grade, c0, x, y);
                if grade == Grade::Miss {
                    self.actors[actor_index].long.body_missed = true;
                }
                self.actors[actor_index].long.ended = true;
                self.actors[actor_index].alive = false;
            }
        }
        events
    }

    /// Apply one scheduled judgement (an opponent hit in normal play, any hit in AutoPlay).
    ///
    /// The player is derived from the note's side: `f148 == 0` is the local player (0), `1` the
    /// opponent (1). This keeps AutoPlay's local events in the same log slot as touch-driven hits.
    fn scheduled_judge(&mut self, note_index: usize, grade: Grade) -> usize {
        let note = self.runtime.note(note_index).clone();
        let player = usize::from(note.f148 == 1);
        let pos = self
            .actors
            .iter()
            .find(|a| a.note_index == note_index && a.alive)
            .map(|a| (a.c0, a.x, a.y));
        let (c0, x, y) = pos.unwrap_or((note.arrival() - self.frame, 0, 0));
        if let Some(actor) = self
            .actors
            .iter_mut()
            .find(|a| a.note_index == note_index && a.alive)
        {
            actor.head_done = true;
            if matches!(note.kind, Kind::Long | Kind::SwitchLong) {
                actor.long.head = Some(grade.index() as u8);
            } else {
                actor.alive = false;
            }
        }
        let events = self.record(player, note_index, EventKind::Hit, grade, c0, x, y);
        self.spawn_reflections(note_index, self.frame);
        events
    }

    /// Body events of every long / switch-long note in AutoPlay: the body is always held, so every
    /// tick and the tail are kept, and every switch point is performed.
    fn autoplay_bodies(&mut self) -> usize {
        let indices: Vec<usize> = self
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| a.alive && a.head_done && a.long.head.is_some())
            .map(|(i, _)| i)
            .collect();
        let mut events = 0;
        for i in indices {
            let note_index = self.actors[i].note_index;
            let note = self.runtime.note(note_index).clone();
            let player = usize::from(note.f148 == 1);
            let c0 = self.actors[i].c0;
            if note.kind == Kind::Long {
                let lol = note.lol_frames;
                let ticks = hold_tick_count(lol);
                while self.actors[i].long.ticks_done < ticks {
                    let next = -15 - 10 * self.actors[i].long.ticks_done;
                    if c0 > next {
                        break;
                    }
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    events += self.record(
                        player,
                        note_index,
                        EventKind::TickKeep,
                        Grade::Keep,
                        c0,
                        x,
                        y,
                    );
                    self.actors[i].long.ticks_done += 1;
                }
                let tail = -(lol + 1);
                if !self.actors[i].long.ended && c0 <= tail {
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    events += self.record(
                        player,
                        note_index,
                        EventKind::TailKeep,
                        Grade::Keep,
                        c0,
                        x,
                        y,
                    );
                    self.actors[i].long.ended = true;
                    self.actors[i].alive = false;
                }
            } else if note.kind == Kind::SwitchLong {
                let points = note.switch_points.clone();
                let body_ticks = hold_tick_count(points.last().copied().unwrap_or(0));
                while self.actors[i].long.body_ticks_done < body_ticks {
                    let tick = self.actors[i].long.body_ticks_done;
                    let due = -15 - 10 * tick;
                    if c0 > due {
                        break;
                    }
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    events += self.record(
                        player,
                        note_index,
                        EventKind::TickKeep,
                        Grade::Keep,
                        c0,
                        x,
                        y,
                    );
                    self.actors[i].long.body_ticks_done += 1;
                }
                while self.actors[i].long.ticks_done < points.len() as i32 {
                    let due = -points[self.actors[i].long.ticks_done as usize];
                    if c0 > due {
                        break;
                    }
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    events += self.record(
                        player,
                        note_index,
                        EventKind::PointKeep,
                        Grade::Keep,
                        c0,
                        x,
                        y,
                    );
                    self.actors[i].long.ticks_done += 1;
                }
                let last = points.last().copied().unwrap_or(0);
                if !self.actors[i].long.ended && c0 <= -(last + 6) {
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    events += self.record(
                        player,
                        note_index,
                        EventKind::TailKeep,
                        Grade::Keep,
                        c0,
                        x,
                        y,
                    );
                    self.actors[i].long.ended = true;
                    self.actors[i].alive = false;
                }
            }
        }
        events
    }

    /// Body events of the opponent's long notes. The CPU holds after a successful head.
    fn judge_opponent_bodies(&mut self) -> usize {
        let hold = self.opponent.holds_long();
        let indices: Vec<usize> = self
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                a.alive
                    && a.head_done
                    && a.long.head.is_some()
                    && self.runtime.note(a.note_index).f148 == 1
            })
            .map(|(i, _)| i)
            .collect();
        let mut events = 0;
        for i in indices {
            let note_index = self.actors[i].note_index;
            let note = self.runtime.note(note_index).clone();
            let c0 = self.actors[i].c0;
            if note.kind == Kind::Long {
                let lol = note.lol_frames;
                let ticks = hold_tick_count(lol);
                while self.actors[i].long.ticks_done < ticks {
                    let next = -15 - 10 * self.actors[i].long.ticks_done;
                    if c0 > next {
                        break;
                    }
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    let (event_kind, grade) = if hold {
                        (EventKind::TickKeep, Grade::Keep)
                    } else {
                        (EventKind::TickMiss, Grade::Miss)
                    };
                    events += self.record(1, note_index, event_kind, grade, c0, x, y);
                    if grade == Grade::Miss {
                        self.actors[i].long.body_missed = true;
                    }
                    self.actors[i].long.ticks_done += 1;
                }
                let tail_keep = -(lol + 1);
                let tail_miss = -(lol + 6);
                if !self.actors[i].long.ended
                    && ((hold && c0 <= tail_keep) || (!hold && c0 <= tail_miss))
                {
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    if hold {
                        events +=
                            self.record(1, note_index, EventKind::TailKeep, Grade::Keep, c0, x, y);
                    } else {
                        events +=
                            self.record(1, note_index, EventKind::TailMiss, Grade::Miss, c0, x, y);
                        self.actors[i].long.body_missed = true;
                    }
                    self.actors[i].long.ended = true;
                    self.actors[i].alive = false;
                }
            } else if note.kind == Kind::SwitchLong {
                let points = note.switch_points.clone();
                let body_ticks = hold_tick_count(points.last().copied().unwrap_or(0));
                while self.actors[i].long.body_ticks_done < body_ticks {
                    let tick = self.actors[i].long.body_ticks_done;
                    let due = -15 - 10 * tick;
                    if c0 > due {
                        break;
                    }
                    let required_on = switch_segment_on(&points, (-due).max(0));
                    let kept = if required_on { hold } else { true };
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    let (event_kind, grade) = if kept {
                        (EventKind::TickKeep, Grade::Keep)
                    } else {
                        (EventKind::TickMiss, Grade::Miss)
                    };
                    events += self.record(1, note_index, event_kind, grade, c0, x, y);
                    if grade == Grade::Miss {
                        self.actors[i].long.body_missed = true;
                    }
                    self.actors[i].long.body_ticks_done += 1;
                }
                while self.actors[i].long.ticks_done < points.len() as i32 {
                    let index = self.actors[i].long.ticks_done as usize;
                    let due = -points[index];
                    let point_c0 = c0 - due;
                    if point_c0 > 5 {
                        break;
                    }
                    let required_on = switch_segment_on(&points, points[index]);
                    let kept = if required_on { hold } else { true };
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    if (-9..=9).contains(&point_c0) && kept {
                        events += self.record(
                            1,
                            note_index,
                            EventKind::PointKeep,
                            Grade::Keep,
                            point_c0,
                            x,
                            y,
                        );
                        self.actors[i].long.ticks_done += 1;
                    } else if point_c0 < -9 {
                        events += self.record(
                            1,
                            note_index,
                            EventKind::PointMiss,
                            Grade::Miss,
                            point_c0,
                            x,
                            y,
                        );
                        self.actors[i].long.body_missed = true;
                        self.actors[i].long.ticks_done += 1;
                    } else {
                        break;
                    }
                }
                let last = points.last().copied().unwrap_or(0);
                if !self.actors[i].long.ended && c0 <= -(last + 6) {
                    let required_on = switch_segment_on(&points, last);
                    let kept = if required_on { hold } else { true };
                    let (x, y) = (self.actors[i].x, self.actors[i].y);
                    let (event_kind, grade) = if kept {
                        (EventKind::TailKeep, Grade::Keep)
                    } else {
                        (EventKind::TailMiss, Grade::Miss)
                    };
                    events += self.record(1, note_index, event_kind, grade, c0, x, y);
                    if grade == Grade::Miss {
                        self.actors[i].long.body_missed = true;
                    }
                    self.actors[i].long.ended = true;
                    self.actors[i].alive = false;
                }
            }
        }
        events
    }

    /// Apply the end-of-song combo bonus once.
    pub fn finalize(&mut self) -> [i32; 2] {
        if self.finalized {
            return [0, 0];
        }
        self.finalized = true;
        let mut bonus = [0, 0];
        for (side, slot) in bonus.iter_mut().enumerate() {
            let b = end_bonus(&self.players[side], self.units[side]);
            *slot = b;
            self.players[side].score = (self.players[side].score + b).min(9999);
        }
        bonus
    }
}

fn switch_segment_on(points: &[i32], elapsed: i32) -> bool {
    points.iter().filter(|point| **point <= elapsed).count() % 2 == 0
}

/// Number of hold ticks of a long note: from head arrival + 15, every 10 steps, while the tail is
/// more than 14 steps away.
pub fn hold_tick_count(lol_frames: i32) -> i32 {
    let mut n = 0;
    let mut t = 15;
    while lol_frames - t > 14 {
        n += 1;
        t += 10;
    }
    n
}

/// First unused new press inside the actor's rectangle; returns its index in `touches`.
fn first_press(
    actor: &Actor,
    note: &RuntimeNote,
    touches: &[Touch],
    used: &[bool],
    line_y: i32,
) -> Option<usize> {
    touches.iter().enumerate().find_map(|(i, t)| {
        if used.get(i).copied().unwrap_or(false) || !t.is_new {
            return None;
        }
        if point_in_rect_with_width(
            note.kind, note.top, note.t190, note.isset, actor.x, actor.y, t.x, t.y, line_y,
        ) {
            Some(i)
        } else {
            None
        }
    })
}
