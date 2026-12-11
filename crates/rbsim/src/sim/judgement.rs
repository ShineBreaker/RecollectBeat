//! Judgement and long-note body processing for the simulation state machine.

use rbchart::Kind;

use super::{EventKind, JudgementEvent, Sim, Touch};
use crate::actor::Actor;
use crate::judge::{
    bucket_for, grade_for_hit, judge_rect, point_in_rect_with_area, Grade, JudgeArea, Rect,
    LONG_HEAD_MISS_C0, SWITCH_POINT_WINDOW, WINDOWS_A, WINDOWS_B,
};
use crate::runtime::{hold_tick_c0, hold_tick_count, tail_keep_c0, tail_miss_c0, RuntimeNote};

enum BodyPolicy<'a> {
    Local {
        touches: &'a [Touch],
        line_y: i32,
        used: &'a mut [bool],
    },
    Auto,
    Opponent {
        holds: bool,
    },
}

impl Sim {
    fn record(
        &mut self,
        note_index: usize,
        actor_index: Option<usize>,
        kind: EventKind,
        grade: Grade,
        c0: i32,
    ) -> usize {
        let note = self.runtime.note(note_index);
        let player = note.player_index();
        let (x, y, impact_position) = actor_index.map_or((0, 0, (0, 0)), |i| {
            let actor = &self.actors[i];
            (actor.x, actor.y, actor.impact_position(note.kind))
        });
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
            impact_position,
        };
        self.log.push(event);
        let bucket = bucket_for(grade, c0);
        let is_type1 = note.kind == Kind::Long;
        let tier = self.tiers[note.chart_side_index()];
        let units = self.player_units(player);
        let life_before = self.players[player].life;
        let state = &mut self.players[player];
        state.apply(grade, bucket, is_type1, kind.judge_kind(), tier);
        if player == 0 && state.background_threshold_frame.is_none() && state.achievement() >= 0.7 {
            state.background_threshold_frame = Some(self.frame);
        }
        // K108/K119: when this side closes its last unit, the normal HUD
        // includes the combo bonus. The local finish starts both number rolls.
        if state.judged_total() == units {
            if state.counters[Grade::Miss.index()] == 0 {
                state.no_miss_frame = Some(self.frame);
            }
            state.display_bonus = crate::score::end_bonus(state, units);
            if player == 0 {
                for side in &mut self.players {
                    side.score_rolling = true;
                }
            }
        }
        // K211: dual play merges score and gauge into player 0 (a documented
        // approximation), but the HARD HUD shows each player's own life, so the HP
        // follows the note's chart half instead.
        let life_player = if self.runtime.player_side() == 2 {
            note.chart_side_index()
        } else {
            player
        };
        if life_player != player {
            self.players[player].life = life_before;
            self.players[life_player].life.apply(grade);
        }
        1
    }

    /// The rectangle a new press would be judged in for `actor_index` at this step, or `None`
    /// when a touch can no longer hit that object.
    ///
    /// Product extension (the arcade has no such query): the render scene draws "where a touch
    /// counts", and that must be the judgement's own rectangle rather than a second formula. This
    /// is the same `judge_rect` call `judge_actor` and `judge_long_body` use, with the
    /// simulation's area scale, at the actor's stepped integer position (not the render
    /// interpolation).
    ///
    /// `None` means the object is not touch-judgeable here: opponent objects, actors that are
    /// already dead, taps/slides after their head was judged, and every object under AutoPlay
    /// (touch input is ignored there, so there is no rectangle a press would be judged in).
    /// A long or switch-long body keeps returning its rectangle after the head because the hold
    /// uses the same rectangle.
    pub fn touch_rect(&self, actor_index: usize) -> Option<Rect> {
        if self.autoplay {
            return None;
        }
        let actor = self.actors.get(actor_index)?;
        if !actor.alive {
            return None;
        }
        let note = self.runtime.note(actor.note_index);
        if !note.is_local() || (!note.is_long() && actor.head_done) {
            return None;
        }
        judge_rect(
            note.kind,
            note.top,
            note.t190,
            note.isset,
            actor.x,
            actor.y,
            note.geo.judge_line(note.route_side),
            self.judge_area,
        )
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
        let note = self.runtime.note(note_index);
        let is_local = note.is_local();
        let is_long = note.is_long();
        let line_y = note.geo.judge_line(note.route_side);
        let area = self.judge_area;
        let mut events = 0;

        if !is_local {
            // The opponent's objects are not touch-driven; only their time-out is checked here.
            if !is_long && !self.actors[actor_index].head_done && !self.actors[actor_index].waiting
            {
                let actor = &self.actors[actor_index];
                let passed = note.geo.passed(note.route_side, actor.y);
                if passed {
                    let c0 = actor.c0;
                    events += self.record(
                        note_index,
                        Some(actor_index),
                        EventKind::AutoMiss,
                        Grade::Miss,
                        c0,
                    );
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
            // has crossed the pass line (`y + 36 > border + 18`, K52). The borders move with
            // e48/e4c, so the pass lines follow the arcade HI-SPEED geometry rather than a
            // fixed 106 px margin.
            let passed = note.geo.passed(note.route_side, self.actors[actor_index].y);
            if passed {
                let c0 = self.actors[actor_index].c0;
                events += self.record(
                    note_index,
                    Some(actor_index),
                    EventKind::AutoMiss,
                    Grade::Miss,
                    c0,
                );
                self.actors[actor_index].alive = false;
                self.schedule.cancel_note(note_index);
                self.spawn_reflections(note_index, frame, None);
                return events;
            }
            if let Some(touch_index) =
                first_press(&self.actors[actor_index], note, touches, used, line_y, area)
            {
                used[touch_index] = true;
                let actor = &self.actors[actor_index];
                let grade = grade_for_hit(WINDOWS_A, actor.c0);
                let c0 = actor.c0;
                events += self.record(note_index, Some(actor_index), EventKind::Hit, grade, c0);
                let actor = &mut self.actors[actor_index];
                actor.head_done = true;
                actor.alive = false;
                self.spawn_reflections(
                    note_index,
                    frame,
                    just_contact(grade, &touches[touch_index]),
                );
            }
            return events;
        }

        // Long notes and switch long notes: judge the head first, then share the body state
        // machine with AutoPlay and the opponent policy.
        if !self.actors[actor_index].head_done {
            let c0 = self.actors[actor_index].c0;
            if c0 <= LONG_HEAD_MISS_C0 {
                events += self.record(
                    note_index,
                    Some(actor_index),
                    EventKind::HeadMiss,
                    Grade::Miss,
                    c0,
                );
                let actor = &mut self.actors[actor_index];
                actor.head_done = true;
                actor.long.head_missed = true;
                actor.long.switch_off_frame = Some(frame);
            } else if let Some(touch_index) =
                first_press(&self.actors[actor_index], note, touches, used, line_y, area)
            {
                used[touch_index] = true;
                let actor = &self.actors[actor_index];
                let grade = grade_for_hit(WINDOWS_A, actor.c0);
                let c0 = actor.c0;
                events += self.record(note_index, Some(actor_index), EventKind::Hit, grade, c0);
                let actor = &mut self.actors[actor_index];
                actor.head_done = true;
                actor.long.head = Some(grade.index() as u8);
                actor.long.switch_light_frame = Some(self.frame);
                self.spawn_reflections(
                    note_index,
                    frame,
                    just_contact(grade, &touches[touch_index]),
                );
            }
        }
        if !self.actors[actor_index].head_done {
            return events;
        }

        events
            + self.judge_long_body(
                actor_index,
                &mut BodyPolicy::Local {
                    touches,
                    line_y,
                    used,
                },
            )
    }

    fn judge_long_body(&mut self, actor_index: usize, policy: &mut BodyPolicy<'_>) -> usize {
        let note_index = self.actors[actor_index].note_index;
        let note = self.runtime.note(note_index);
        let body_frames = note.body_frames();
        let is_local = matches!(policy, BodyPolicy::Local { .. });
        let autoplay = matches!(policy, BodyPolicy::Auto);
        let area = self.judge_area;
        let (held, new_press, mut switch_press) = match policy {
            BodyPolicy::Local {
                touches,
                line_y,
                used,
            } => {
                let actor = &self.actors[actor_index];
                let contact = touches.iter().any(|t| {
                    point_in_rect_with_area(
                        note.kind, note.top, note.t190, note.isset, actor.x, actor.y, t.x, t.y,
                        *line_y, area,
                    )
                });
                // K147: switch actions share the per-step press claims with note heads.
                // An ordinary hold also starts its contact effect on its own head press.
                let claims = if note.is_switch_long() {
                    &used[..]
                } else {
                    &[]
                };
                let press = first_press(actor, note, touches, claims, *line_y, area);
                (
                    contact,
                    press.is_some(),
                    press.map(|index| &mut used[index]),
                )
            }
            BodyPolicy::Auto => (true, true, None),
            BodyPolicy::Opponent { holds } => (*holds, *holds, None),
        };
        let mut events = 0;
        let c0 = self.actors[actor_index].c0;

        let frame = self.frame;

        if !note.is_switch_long() {
            let state = &mut self.actors[actor_index].long;
            // 0x1016b940 can start contact again after either a hit or a missed
            // head. 0x10158ba0 emits contact loss on the sixth absent step.
            if held {
                state.contact_gap = 0;
                if new_press
                    && (state.head.is_some() || c0 < LONG_HEAD_MISS_C0)
                    && body_frames + c0 >= 0
                {
                    state.contact_frame.get_or_insert(frame);
                }
            } else if state.contact_frame.is_some() && body_frames + c0 > 2 {
                state.contact_gap += 1;
                if state.contact_gap == 6 {
                    state.contact_frame = None;
                }
            }
            // Ordinary long note (K49/K60, two-source verified): ticks fire KEEP while the
            // body is held; a head hit without the hold discards its tick events silently;
            // a missed head turns every tick into a MISS. The tail is KEEP when held at the
            // body end, otherwise MISS five frames later.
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
                let (event_kind, grade) = if held {
                    (EventKind::TickKeep, Grade::Keep)
                } else {
                    (EventKind::TickMiss, Grade::Miss)
                };
                events += self.record(note_index, Some(actor_index), event_kind, grade, c0);
                if grade == Grade::Miss {
                    self.actors[actor_index].long.body_missed = true;
                }
                self.actors[actor_index].long.ticks_done += 1;
            }
            let tail_keep = tail_keep_c0(body_frames);
            let tail_miss = tail_miss_c0(body_frames);
            if !self.actors[actor_index].long.ended && held && c0 <= tail_keep {
                events += self.record(
                    note_index,
                    Some(actor_index),
                    EventKind::TailKeep,
                    Grade::Keep,
                    c0,
                );
                self.actors[actor_index].long.ended = true;
                self.actors[actor_index].alive = false;
            } else if !self.actors[actor_index].long.ended && !held && c0 <= tail_miss {
                events += self.record(
                    note_index,
                    Some(actor_index),
                    EventKind::TailMiss,
                    Grade::Miss,
                    c0,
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
        // the frame it registers. Only a previously acquired contact can produce a release.
        // An unperformed point records one MISS at due + 12 (measured on the arcade,
        // K87) and the body continues into the
        // next segment (K51); the final point — kept or missed — completes the object.
        let arrival = note.arrival();
        let n_points = note.switch_points.len() as i32;
        if self.actors[actor_index].long.seg_start_frame == 0 {
            self.actors[actor_index].long.seg_start_frame = arrival;
        }
        while self.actors[actor_index].long.body_ticks_done < n_points {
            let index = self.actors[actor_index].long.body_ticks_done;
            let due_frame = arrival + self.runtime.note(note_index).switch_points[index as usize];
            let offset = frame - due_frame;
            let (kind, grade, timing) = if is_local {
                let Some((kind, grade, timing)) = switch_input(
                    &mut self.actors[actor_index].long,
                    frame,
                    offset,
                    (held, switch_press.take()),
                    index + 1 == n_points,
                    body_frames + c0,
                ) else {
                    break;
                };
                (kind, grade, timing)
            } else if frame >= due_frame {
                let grade = if autoplay { Grade::Just } else { Grade::Keep };
                (EventKind::PointKeep, grade, 0)
            } else {
                break;
            };
            events += self.record(note_index, Some(actor_index), kind, grade, timing);
            let actor = &mut self.actors[actor_index];
            actor.long.body_missed |= kind == EventKind::PointMiss;
            actor.long.body_ticks_done += 1;
            actor.long.seg_start_frame = due_frame;
            if grade == Grade::Miss {
                actor.long.switch_off_frame = Some(frame);
            } else {
                actor.long.switch_light_frame = Some(frame);
            }
            actor.long.ticks_done = 0;
            actor.long.contact_gap = 0;
            if actor.long.body_ticks_done >= n_points {
                actor.long.ended = true;
                actor.alive = false;
                return events;
            }
            if is_local {
                break;
            }
        }

        // Segment-relative KEEP ticks at segment frame 15, 25, 35, ... (the arcade type-4
        // branch of FUN_10158640: `(elapsed - 15) % 10 == 0` once the segment passed 14
        // frames). The segment must also have at least 15 frames left (0x10158640).
        // 0x1016af00 keeps a tick in the active phase, including the step that
        // reports contact loss. 0x1016b050 misses a tick while waiting to reacquire.
        if !self.actors[actor_index].long.ended {
            let seg_start = self.actors[actor_index].long.seg_start_frame;
            let seg_elapsed = frame - seg_start;
            let index = self.actors[actor_index].long.body_ticks_done;
            let seg_end = if index < n_points {
                arrival + self.runtime.note(note_index).switch_points[index as usize]
            } else {
                i32::MAX
            };
            let tick_due = 15 + 10 * self.actors[actor_index].long.ticks_done;
            if seg_elapsed == tick_due && seg_end - frame >= 15 {
                let state = &self.actors[actor_index].long;
                let lost_this_step = state.switch_off_frame == Some(frame);
                let (event_kind, grade) =
                    if !is_local || state.switch_lit_since().is_some() || lost_this_step {
                        (EventKind::TickKeep, Grade::Keep)
                    } else {
                        (EventKind::TickMiss, Grade::Miss)
                    };
                events += self.record(note_index, Some(actor_index), event_kind, grade, c0);
                self.actors[actor_index].long.body_missed |= grade == Grade::Miss;
                self.actors[actor_index].long.ticks_done += 1;
            }
        }

        // A custom switch with no points still needs an end after its missed head.
        if n_points == 0 && self.actors[actor_index].long.head_missed && c0 <= -body_frames - 11 {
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
        let note = self.runtime.note(note_index);
        let actor_index = self
            .actors
            .iter()
            .position(|a| a.note_index == note_index && a.alive);
        let c0 = actor_index.map_or(note.arrival() - self.frame, |i| self.actors[i].c0);
        if let Some(i) = actor_index {
            let actor = &mut self.actors[i];
            actor.head_done = true;
            if note.is_long() {
                actor.long.head = Some(grade.index() as u8);
                actor.long.switch_light_frame = Some(self.frame);
            } else {
                actor.alive = false;
            }
        }
        let events = self.record(note_index, actor_index, EventKind::Hit, grade, c0);
        self.spawn_reflections(note_index, self.frame, None);
        events
    }

    /// Drive both sides in AutoPlay, or only successful opponent holds in normal play.
    pub(super) fn judge_automatic_bodies(&mut self) -> usize {
        let mut policy = if self.autoplay {
            BodyPolicy::Auto
        } else {
            BodyPolicy::Opponent {
                holds: self.opponent.holds_long(),
            }
        };
        let mut events = 0;
        for i in 0..self.actors.len() {
            let actor = &self.actors[i];
            if actor.alive && actor.head_done && actor.long.head.is_some() {
                let note = self.runtime.note(actor.note_index);
                if note.is_long() && (self.autoplay || !note.is_local()) {
                    events += self.judge_long_body(i, &mut policy);
                }
            }
        }
        events
    }
}

fn just_contact(grade: Grade, touch: &Touch) -> Option<u64> {
    touch
        .contact
        .filter(|_| grade == Grade::Just)
        .map(|(id, _, _)| id)
}

// K146: 0x10159610 requires a claimed contact for a release. Away from the
// window, 0x10159d10 / 0x10158ba0 check the current phase; kinds 7 and 8
// relight or extinguish the entire switch without spending a point.
fn switch_input(
    state: &mut crate::actor::LongState,
    frame: i32,
    offset: i32,
    (held, fresh_press): (bool, Option<&mut bool>),
    last: bool,
    remaining: i32,
) -> Option<(EventKind, Grade, i32)> {
    let pressing = state.body_ticks_done % 2 != 0;
    let lit = state.switch_lit_since().is_some();
    if offset > SWITCH_POINT_WINDOW.max + 2 {
        return Some((EventKind::PointMiss, Grade::Miss, SWITCH_POINT_WINDOW.max));
    }
    if SWITCH_POINT_WINDOW.contains(offset) {
        // 0x1016af00 / 0x10158700: the semicircular cap completes on time
        // while the preceding ON phase is still active.
        if last && !pressing && lit && offset >= 0 {
            return Some((EventKind::PointKeep, Grade::Just, 0));
        }
        if pressing {
            *fresh_press? = true;
        } else if !lit || held {
            return None;
        }
        return Some((
            EventKind::PointKeep,
            grade_for_hit(WINDOWS_B, offset),
            offset,
        ));
    }
    if offset < SWITCH_POINT_WINDOW.min && remaining > 2 {
        if !pressing && held {
            state.contact_gap = 0;
            if !lit {
                *fresh_press? = true;
                state.switch_light_frame = Some(frame);
            }
        } else if lit && !pressing {
            state.contact_gap += 1;
            if state.contact_gap == 6 {
                state.switch_off_frame = Some(frame);
            }
        } else if lit && held {
            state.switch_off_frame = Some(frame);
        }
    }
    None
}

/// Closest unused new press to the center of the candidate rectangle (0x10061cb0).
fn first_press(
    actor: &Actor,
    note: &RuntimeNote,
    touches: &[Touch],
    used: &[bool],
    line_y: i32,
    area: JudgeArea,
) -> Option<usize> {
    touches
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            if used.get(i).copied().unwrap_or(false) || !t.is_new {
                return None;
            }
            if point_in_rect_with_area(
                note.kind, note.top, note.t190, note.isset, actor.x, actor.y, t.x, t.y, line_y,
                area,
            ) {
                let dx = i64::from(t.x) - i64::from(actor.x);
                let dy = i64::from(t.y) - i64::from(actor.y);
                Some((dx * dx + dy * dy, i))
            } else {
                None
            }
        })
        .min()
        .map(|(_, i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbchart::{BpmChange, Chart, Note};

    /// One local tap: 1000 ms in, 1000 ms of flight, 120 BPM (arrival step 120).
    fn tap_chart() -> Chart {
        Chart {
            header: rbchart::HEADER_MAGIC,
            format_type: rbchart::FORMAT_VERSION_CURRENT,
            startbpm: 120.0,
            length: 60_000,
            numnotes: 1,
            numbpmchanges: 0,
            numgeneratednotes: 1,
            numsopoints: 0,
            notes: vec![Note {
                starttime: 1000,
                flytime: 1000,
                id: 0,
                source: -1,
                numreflectnotes: 0,
                reflectnotes: Vec::new(),
                numalsoreflectednotes: 0,
                side: 0,
                istop: 0,
                kind: 0,
                lolength: 0,
                position: 0,
                isset: 0,
                magicnumber: 0x10,
                param36: 0,
                chainlastid: -1,
                chainnextid: -1,
                chainid: 0,
                chaindeltatime: 0,
            }],
            bpmchanges: Vec::<BpmChange>::new(),
            sopoints: Vec::new(),
        }
    }

    #[test]
    fn touch_rect_stops_for_a_tap_whose_head_is_done() {
        // Query contract: a tap that was already judged reports no rectangle. `judge_actor` kills
        // the actor in the same step, so play never reaches this combination; the rule is kept
        // (and pinned here) because the renderer must never light up a judged tap.
        let runtime = crate::Runtime::build(&tap_chart(), 1, 0);
        let arrival = runtime.note(0).arrival();
        let mut sim = Sim::new(runtime, -10, Box::new(crate::sim::OnTimeOpponent));
        while sim.frame() < arrival - 1 {
            sim.step(&[]);
        }
        let index = sim
            .actors
            .iter()
            .position(|actor| actor.note_index == 0 && actor.alive)
            .expect("tap in flight");
        assert!(sim.touch_rect(index).is_some());
        sim.actors[index].head_done = true;
        assert!(sim.actors[index].alive, "the tap is still alive");
        assert_eq!(
            sim.touch_rect(index),
            None,
            "a judged tap is not hittable any more"
        );
    }

    #[test]
    fn touch_rect_is_none_under_autoplay() {
        // AutoPlay ignores touch input: there is no rectangle a press would be judged in, and
        // the scene derives its highlight from this query, so the highlight stays off.
        let runtime = crate::Runtime::build(&tap_chart(), 1, 0);
        let arrival = runtime.note(0).arrival();
        let mut sim = Sim::new_autoplay(runtime, -10);
        while sim.frame() < arrival - 1 {
            sim.step(&[]);
        }
        let index = sim
            .actors
            .iter()
            .position(|actor| actor.note_index == 0 && actor.alive)
            .expect("tap in flight");
        assert_eq!(sim.touch_rect(index), None);
    }
}
