//! Judgement and long-note body processing for the simulation state machine.

use rbchart::Kind;

use super::{EventKind, JudgementEvent, Sim, Touch};
use crate::actor::Actor;
use crate::judge::{bucket_for, grade_for_hit, point_in_rect_with_width, Grade, WINDOWS_A};
use crate::runtime::RuntimeNote;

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
        let tier = self.tiers[note.side as usize];
        self.players[player].apply(grade, c0, bucket, is_type1, kind.judge_kind(), tier);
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
            let player = note.player_index();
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
    pub(super) fn judge_opponent_bodies(&mut self) -> usize {
        let hold = self.opponent.holds_long();
        let indices: Vec<usize> = self
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                a.alive
                    && a.head_done
                    && a.long.head.is_some()
                    && self.runtime.note(a.note_index).player_index() == 1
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
