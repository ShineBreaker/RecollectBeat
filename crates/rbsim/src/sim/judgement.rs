//! Judgement and long-note body processing for the simulation state machine.

use rbchart::Kind;

use super::{EventKind, JudgementEvent, Sim, Touch};
use crate::actor::Actor;
use crate::judge::{
    bucket_for, grade_for_hit, point_in_rect_with_width, Grade, LONG_HEAD_MISS_C0,
    SWITCH_POINT_WINDOW, WINDOWS_A, WINDOWS_B,
};
use crate::runtime::{hold_tick_c0, hold_tick_count, tail_keep_c0, tail_miss_c0, RuntimeNote};

#[derive(Clone, Copy)]
enum BodyPolicy<'a> {
    Local { touches: &'a [Touch], line_y: i32 },
    Auto,
    Opponent { holds: bool },
}

impl Sim {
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
        let tier = self.tiers[note.chart_side_index()];
        self.players[player].apply(grade, bucket, is_type1, kind.judge_kind(), tier);
        1
    }

    /// Judge one actor on the local side. Returns the number of events produced.
    pub(super) fn judge_actor(
        &mut self,
        actor_index: usize,
        frame: i32,
        touches: &[Touch],
        used: &mut [bool],
    ) -> usize {
        let note_index = self.actors[actor_index].note_index;
        let note = self.runtime.note(note_index).clone();
        let is_local = note.is_local();
        let is_long = note.is_long();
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
                    self.schedule.cancel_note(note_index);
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
                self.schedule.cancel_note(note_index);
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

        // Long notes and switch long notes: judge the head first, then share the body state
        // machine with AutoPlay and the opponent policy.
        if !self.actors[actor_index].head_done {
            let c0 = self.actors[actor_index].c0;
            if c0 <= LONG_HEAD_MISS_C0 {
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

        events + self.judge_long_body(actor_index, &note, 0, BodyPolicy::Local { touches, line_y })
    }

    fn judge_long_body(
        &mut self,
        actor_index: usize,
        note: &RuntimeNote,
        player: usize,
        policy: BodyPolicy<'_>,
    ) -> usize {
        let (held, new_press, is_local) = match policy {
            BodyPolicy::Local { touches, line_y } => {
                let actor = &self.actors[actor_index];
                let contact = touches.iter().any(|t| {
                    point_in_rect_with_width(
                        note.kind, note.top, note.t190, note.isset, actor.x, actor.y, t.x, t.y,
                        line_y,
                    )
                });
                let new_press = touches.iter().any(|t| {
                    t.is_new
                        && point_in_rect_with_width(
                            note.kind, note.top, note.t190, note.isset, actor.x, actor.y, t.x, t.y,
                            line_y,
                        )
                });
                (contact, new_press, true)
            }
            BodyPolicy::Auto => (true, true, false),
            BodyPolicy::Opponent { holds } => (holds, holds, false),
        };
        let mut events = 0;
        let c0 = self.actors[actor_index].c0;

        let frame = self.frame;

        if !note.is_switch_long() {
            // Ordinary long note (K49/K60, two-source verified): ticks fire KEEP while the
            // body is held; a head hit without the hold discards its tick events silently;
            // a missed head turns every tick into a MISS. The tail is KEEP when held at the
            // body end, otherwise MISS five frames later.
            let body_frames = note.body_frames();
            let ticks = hold_tick_count(body_frames);
            while self.actors[actor_index].long.ticks_done < ticks {
                let next = hold_tick_c0(self.actors[actor_index].long.ticks_done);
                if c0 > next {
                    break;
                }
                if is_local && !held && !self.actors[actor_index].long.head_missed {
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
                events += self.record(player, note.index, event_kind, grade, c0, x, y);
                if grade == Grade::Miss {
                    self.actors[actor_index].long.body_missed = true;
                }
                self.actors[actor_index].long.ticks_done += 1;
            }
            let tail_keep = tail_keep_c0(body_frames);
            let tail_miss = tail_miss_c0(body_frames);
            if !self.actors[actor_index].long.ended && held && c0 <= tail_keep {
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                events += self.record(
                    player,
                    note.index,
                    EventKind::TailKeep,
                    Grade::Keep,
                    c0,
                    x,
                    y,
                );
                self.actors[actor_index].long.ended = true;
                self.actors[actor_index].alive = false;
            } else if !self.actors[actor_index].long.ended && !held && c0 <= tail_miss {
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                events += self.record(
                    player,
                    note.index,
                    EventKind::TailMiss,
                    Grade::Miss,
                    c0,
                    x,
                    y,
                );
                self.actors[actor_index].long.body_missed = true;
                self.actors[actor_index].long.ended = true;
                self.actors[actor_index].alive = false;
            }
            return events;
        }

        // Switch long note (research/switchlong-judgement-model.md, FUN_10159610/FUN_1016af00
        // disassembly plus ledger K51). All 13,642 shipped type-4 objects have lolength == 0:
        // the body ends exactly at the final switch point — there is no independent tail
        // event. The head press seeds the phase chain, so chart point i (0-based) is a
        // release for even i and a new press for odd i. The state change must be observed
        // inside +-9 frames of the point and is graded JUST/GREAT/GOOD with the B window at
        // the frame it registers; a release observed before the window opens saturates at the
        // window edge (approximation: the arcade's exact early-edge bookkeeping is unknown).
        // An unperformed point records one MISS at due + 12 (measured on the arcade,
        // K87) and the body continues into the
        // next segment (K51); the final point — kept or missed — completes the object.
        let points = note.switch_points.clone();
        let n_points = points.len() as i32;

        // Initialize the segment clock at the head frame once the body becomes judgable.
        if self.actors[actor_index].long.seg_start_frame == 0 {
            self.actors[actor_index].long.seg_start_frame = note.arrival();
        }

        if is_local {
            let index = self.actors[actor_index].long.body_ticks_done;
            if index < n_points {
                let due_frame = note.arrival() + points[index as usize];
                let offset = frame - due_frame;
                let press_point = index % 2 == 1;
                let performed = if press_point { new_press } else { !held };
                if performed && offset >= SWITCH_POINT_WINDOW.min {
                    let saturated = offset.clamp(SWITCH_POINT_WINDOW.min, SWITCH_POINT_WINDOW.max);
                    let grade = grade_for_hit(WINDOWS_B, saturated);
                    let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                    events += self.record(
                        player,
                        note.index,
                        EventKind::PointKeep,
                        grade,
                        saturated,
                        x,
                        y,
                    );
                    let actor = &mut self.actors[actor_index];
                    actor.long.body_ticks_done += 1;
                    actor.long.seg_start_frame = due_frame;
                    actor.long.ticks_done = 0;
                    if actor.long.body_ticks_done >= n_points {
                        actor.long.ended = true;
                        actor.alive = false;
                        return events;
                    }
                } else if offset > SWITCH_POINT_WINDOW.max + 2 {
                    // Timeout bookkeeping fires at due + 12, not at the +9 window edge:
                    // measured directly on the arcade (ledger K87): the phase-chain flip and
                    // the MISS counter increment both land on the due+12 frame for every
                    // unperformed point across five independent notes.
                    let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                    events += self.record(
                        player,
                        note.index,
                        EventKind::PointMiss,
                        Grade::Miss,
                        SWITCH_POINT_WINDOW.max,
                        x,
                        y,
                    );
                    let actor = &mut self.actors[actor_index];
                    actor.long.body_missed = true;
                    actor.long.body_ticks_done += 1;
                    actor.long.seg_start_frame = due_frame;
                    actor.long.ticks_done = 0;
                    if actor.long.body_ticks_done >= n_points {
                        actor.long.ended = true;
                        actor.alive = false;
                        return events;
                    }
                }
            }
        } else {
            // AutoPlay / opponent: every point is performed exactly on time. AutoPlay grades it
            // JUST (the arcade auto path emits grade 0); the opponent reports KEEP-style body
            // units.
            while self.actors[actor_index].long.body_ticks_done < n_points {
                let index = self.actors[actor_index].long.body_ticks_done;
                let due_frame = note.arrival() + points[index as usize];
                if frame < due_frame {
                    break;
                }
                let grade = if matches!(policy, BodyPolicy::Auto) {
                    Grade::Just
                } else {
                    Grade::Keep
                };
                let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                events += self.record(player, note.index, EventKind::PointKeep, grade, 0, x, y);
                let actor = &mut self.actors[actor_index];
                actor.long.body_ticks_done += 1;
                actor.long.seg_start_frame = due_frame;
                actor.long.ticks_done = 0;
                if actor.long.body_ticks_done >= n_points {
                    actor.long.ended = true;
                    actor.alive = false;
                    return events;
                }
            }
        }

        // Segment-relative KEEP ticks at segment frame 15, 25, 35, ... (the arcade type-4
        // branch of FUN_10158640: `(elapsed - 15) % 10 == 0` once the segment passed 14
        // frames). Ticks never fire past the current segment's scheduled end. The per-tick
        // verdict follows the ordinary-long pattern generalized to the segment state
        // (approximation): correct input state keeps the tick, a wrong one discards it
        // silently, and after a missed head every tick is a MISS.
        if !self.actors[actor_index].long.ended {
            let seg_start = self.actors[actor_index].long.seg_start_frame;
            let seg_elapsed = frame - seg_start;
            let index = self.actors[actor_index].long.body_ticks_done;
            let seg_end = if index < n_points {
                note.arrival() + points[index as usize]
            } else {
                i32::MAX
            };
            let tick_due = 15 + 10 * self.actors[actor_index].long.ticks_done;
            if seg_elapsed == tick_due && frame < seg_end {
                let correct = if is_local {
                    let required_on = index % 2 == 0;
                    held == required_on
                } else {
                    true
                };
                let head_missed = self.actors[actor_index].long.head_missed;
                if correct || head_missed {
                    let (x, y) = (self.actors[actor_index].x, self.actors[actor_index].y);
                    let (event_kind, grade) = if head_missed {
                        (EventKind::TickMiss, Grade::Miss)
                    } else {
                        (EventKind::TickKeep, Grade::Keep)
                    };
                    events += self.record(player, note.index, event_kind, grade, c0, x, y);
                    if grade == Grade::Miss {
                        self.actors[actor_index].long.body_missed = true;
                    }
                }
                self.actors[actor_index].long.ticks_done += 1;
            }
        }

        // A body whose head was missed still produces its tick misses; the actor is reaped
        // once every point is spent (handled above) or, for a note without resolvable input,
        // just past the body end.
        if self.actors[actor_index].long.head_missed
            && !self.actors[actor_index].long.ended
            && c0 <= -note.body_frames() - 11
        {
            let actor = &mut self.actors[actor_index];
            actor.long.ended = true;
            actor.alive = false;
        }
        events
    }

    /// Apply one scheduled judgement (an opponent hit in normal play, any hit in AutoPlay).
    ///
    /// The player is derived from the note's loaded screen side. This keeps AutoPlay's local
    /// events in the same log slot as touch-driven hits.
    pub(super) fn scheduled_judge(&mut self, note_index: usize, grade: Grade) -> usize {
        let note = self.runtime.note(note_index).clone();
        let player = note.player_index();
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
            if note.is_long() {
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
    pub(super) fn autoplay_bodies(&mut self) -> usize {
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
            if note.is_long() {
                events += self.judge_long_body(i, &note, note.player_index(), BodyPolicy::Auto);
            }
        }
        events
    }

    /// Body events of the opponent's long notes. The CPU holds after a successful head.
    pub(super) fn judge_opponent_bodies(&mut self) -> usize {
        let policy = BodyPolicy::Opponent {
            holds: self.opponent.holds_long(),
        };
        let indices: Vec<usize> = self
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                a.alive
                    && a.head_done
                    && a.long.head.is_some()
                    && !self.runtime.note(a.note_index).is_local()
            })
            .map(|(i, _)| i)
            .collect();
        let mut events = 0;
        for i in indices {
            let note_index = self.actors[i].note_index;
            let note = self.runtime.note(note_index).clone();
            if note.is_long() {
                events += self.judge_long_body(i, &note, 1, policy);
            }
        }
        events
    }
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
