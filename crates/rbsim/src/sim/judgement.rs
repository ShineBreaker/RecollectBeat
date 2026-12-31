//! Judgement and long-note body processing for the simulation state machine.

use rbchart::Kind;

use super::{EventKind, JudgementEvent, LocalPressProbe, Sim, Touch};
use crate::actor::Actor;
use crate::judge::{
    bucket_for, grade_for_hit, judge_outlines, judge_zones, point_in_rect_with_area,
    point_in_switch_release, Grade, JudgeArea, JudgeOutline, JudgeZone, Windows, LONG_HEAD_MISS_C0,
    SWITCH_POINT_WINDOW,
};
use crate::runtime::{hold_tick_c0, hold_tick_count, tail_keep_c0, tail_miss_c0, RuntimeNote};

enum BodyPolicy<'a> {
    Local {
        touches: &'a [Touch],
        line_y: i32,
        used: &'a mut [bool],
        relax: bool,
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
        let note_duration = if note.kind == Kind::Long {
            crate::NoteDuration::Long
        } else {
            crate::NoteDuration::Brief
        };
        let tier = self.tiers[note.chart_side_index()];
        let units = self.player_units(player);
        let score_multiplier = if player == 0 {
            self.score_multiplier_at(note.arrival())
        } else {
            1.0
        };
        let life_before = self.players[player].life;
        let state = &mut self.players[player];
        state.apply(
            grade,
            bucket,
            note_duration,
            kind.judge_kind(),
            tier,
            score_multiplier,
        );
        if player == 0 && state.background_threshold_frame.is_none() && state.achievement() >= 0.7 {
            state.background_threshold_frame = Some(self.frame);
        }
        // /: when this side closes its last unit, the normal HUD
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
        // : dual play merges score and gauge into player 0 (a documented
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
        if note.is_local() {
            let failure = if self.mods.sudden_death && grade == Grade::Miss {
                Some(crate::ModFailure::SuddenDeath)
            } else if self.mods.perfect && !is_max_grade(kind, grade) {
                Some(crate::ModFailure::Perfect)
            } else {
                None
            };
            if let Some(failure) = failure {
                if self.mod_failure.is_none() {
                    self.mod_failure = Some(failure);
                    self.mod_failure_frame = Some(self.frame);
                }
                self.players[player].failed_frame.get_or_insert(self.frame);
            }
        }
        1
    }

    /// The fixed touch-judgement zones of the halves the local player plays: the lower half,
    /// and in dual play both. The TOP zones follow this play's difficulty. Product extension,
    /// see [`judge_zones`](crate::judge::judge_zones).
    pub fn judge_zones(&self) -> Vec<JudgeZone> {
        judge_zones(
            self.runtime.geo(),
            self.judge_area,
            [self.runtime.player_side() == 2, true],
            self.difficulty,
        )
    }

    /// The long-note and slide rectangles of the same halves, for the dashed outlines. Product
    /// extension, see [`judge_outlines`](crate::judge::judge_outlines).
    pub fn judge_outlines(&self) -> Vec<JudgeOutline> {
        judge_outlines(
            self.runtime.geo(),
            self.judge_area,
            [self.runtime.player_side() == 2, true],
            self.difficulty,
        )
    }

    /// 只读预测：`touches[touch_index]` 这次新按下会在下一步判定里命中哪个本地对象。
    ///
    /// 复用真实判定使用的同一套矩形（`point_in_rect_with_area`）、同一个「最靠近中心的
    /// 未占用新按下」认领函数（`first_press`）、同一个对象遍历顺序与分级窗口
    /// （`grade_for_hit(windows_a, c0)`），因此返回的分级/对象与下一步的
    /// `JudgementEvent` 完全一致，不修改任何状态（不判定、不计分、不生成反射、不推进）。
    ///
    /// 仅当预测可以保证精确时才返回 `Some`：
    /// * AutoPlay（`self.autoplay`）与 `relax` 改写判定入口，直接放弃；
    /// * 触摸的到期步晚于下一步（`due_frame > self.frame + 1`）时，下一步不会处理它，
    ///   而更晚步的对象位置无法从当前状态确定，放弃；
    /// * 存在尚未完成点的本地 switch-long 身体时，它的点数判定会先占用手上的新按下，
    ///   放弃。
    pub fn probe_local_press(
        &self,
        touches: &[Touch],
        touch_index: usize,
        due_frame: i32,
    ) -> Option<LocalPressProbe> {
        if self.autoplay || self.mods.relax {
            return None;
        }
        let touch = touches.get(touch_index)?;
        if !touch.is_new {
            return None;
        }
        let next_frame = self.frame + 1;
        if due_frame > next_frame {
            return None;
        }
        // 本地 switch-long 身体在点名判定时会设置 `used[touch]`，与头部判定共享认领表；
        // 为避免漏算它先占用按下，只要有待处理点就保守放弃。
        let pending_switch_point = self.actors.iter().any(|actor| {
            if !actor.alive || !actor.head_done {
                return false;
            }
            let note = self.runtime.note(actor.note_index);
            note.is_local()
                && note.is_switch_long()
                && actor.long.body_ticks_done < note.switch_points.len() as i32
        });
        if pending_switch_point {
            return None;
        }
        // 与 `step()` 一样按 actor 顺序遍历；判定先于位置推进，所以当前 actor 的位置与
        // c0 正是下一步判定会读取的值。
        let mut used = vec![false; touches.len()];
        for actor in &self.actors {
            if !actor.alive {
                continue;
            }
            let note = self.runtime.note(actor.note_index);
            if !note.is_local() || actor.head_done {
                continue;
            }
            // 复刻 judge_actor 的 MISS 门槛：已过线或已超过长押头 MISS 线的对象不认领按下。
            if note.has_sustained_body() {
                if actor.c0 <= LONG_HEAD_MISS_C0 {
                    continue;
                }
            } else if note.geo.passed(note.route_side, actor.y) {
                continue;
            }
            let line_y = note.geo.judge_line(note.route_side);
            let Some((index, grade)) = claim_head_press(
                actor,
                note,
                touches,
                &used,
                line_y,
                self.judge_area,
                self.windows_a,
            ) else {
                continue;
            };
            used[index] = true;
            if index == touch_index {
                return Some(LocalPressProbe {
                    note_index: actor.note_index,
                    frame: next_frame,
                    grade,
                    c0: actor.c0,
                });
            }
        }
        None
    }

    /// Judge one actor on the local side. Returns the number of events produced.
    pub(super) fn judge_actor(
        &mut self,
        actor_index: usize,
        frame: i32,
        touches: &[Touch],
        used: &mut [bool],
    ) -> Result<usize, String> {
        let note_index = self.actors[actor_index].note_index;
        let note = self.runtime.note(note_index);
        let is_local = note.is_local();
        let is_long = note.is_long();
        let is_slider = note.is_slider();
        let line_y = note.geo.judge_line(note.route_side);
        let area = self.judge_area;
        let relax = self.mods.relax;
        let windows_a = self.windows_a;
        let mut events = 0;

        if !is_local {
            // The opponent's objects are not touch-driven; only their time-out is checked here.
            if self.actors[actor_index].head_done || self.actors[actor_index].waiting {
                return Ok(events);
            }
            if is_long || is_slider {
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
                    if is_slider {
                        actor.long.seg_start_frame = self.runtime.note(note_index).arrival();
                    }
                    self.schedule.cancel_note(note_index);
                    self.spawn_reflections(note_index, frame, None)?;
                }
                return Ok(events);
            }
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
                // Reflections are chart-authored descendants of this source. A missed
                // source still resolves, so its descendants must enter the scene instead of
                // silently disappearing from the local player's side.
                self.spawn_reflections(note_index, frame, None)?;
            }
            return Ok(events);
        }
        if is_slider {
            let arrival = note.arrival();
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
                    actor.long.seg_start_frame = arrival;
                    self.schedule.cancel_note(note_index);
                    self.spawn_reflections(note_index, frame, None)?;
                } else if relax {
                    if c0 == 1 {
                        if let Some(touch_index) = first_relax_contact(note, touches, used, area) {
                            used[touch_index] = true;
                            events += self.record(
                                note_index,
                                Some(actor_index),
                                EventKind::Hit,
                                Grade::Just,
                                c0,
                            );
                            let actor = &mut self.actors[actor_index];
                            actor.head_done = true;
                            actor.long.head = Some(Grade::Just.index() as u8);
                            actor.long.switch_light_frame = Some(frame);
                            actor.long.contact_frame = Some(frame);
                            actor.long.seg_start_frame = arrival;
                            self.spawn_reflections(
                                note_index,
                                frame,
                                just_contact(Grade::Just, &touches[touch_index]),
                            )?;
                        }
                    }
                } else if let Some((touch_index, grade)) = claim_head_press(
                    &self.actors[actor_index],
                    note,
                    touches,
                    used,
                    line_y,
                    area,
                    windows_a,
                ) {
                    used[touch_index] = true;
                    let c0 = self.actors[actor_index].c0;
                    events += self.record(note_index, Some(actor_index), EventKind::Hit, grade, c0);
                    let actor = &mut self.actors[actor_index];
                    actor.head_done = true;
                    actor.long.head = Some(grade.index() as u8);
                    actor.long.switch_light_frame = Some(frame);
                    actor.long.contact_frame = Some(frame);
                    actor.long.seg_start_frame = arrival;
                    self.spawn_reflections(
                        note_index,
                        frame,
                        just_contact(grade, &touches[touch_index]),
                    )?;
                }
            }
            if !self.actors[actor_index].head_done {
                return Ok(events);
            }
            return Ok(events
                + self.judge_slider_body(
                    actor_index,
                    &mut BodyPolicy::Local {
                        touches,
                        line_y,
                        used,
                        relax,
                    },
                )?);
        }

        if !is_long {
            if self.actors[actor_index].head_done {
                return Ok(0);
            }
            // Out of time? The captured game records the MISS on the step where the object's y
            // has crossed the pass line (`y + 36 > border + 18`, ). The borders move with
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
                self.spawn_reflections(note_index, frame, None)?;
                return Ok(events);
            }
            if relax {
                if self.actors[actor_index].c0 == 1 {
                    if let Some(touch_index) = first_relax_contact(note, touches, used, area) {
                        used[touch_index] = true;
                        let c0 = self.actors[actor_index].c0;
                        events += self.record(
                            note_index,
                            Some(actor_index),
                            EventKind::Hit,
                            Grade::Just,
                            c0,
                        );
                        let actor = &mut self.actors[actor_index];
                        actor.head_done = true;
                        actor.alive = false;
                        self.spawn_reflections(
                            note_index,
                            frame,
                            just_contact(Grade::Just, &touches[touch_index]),
                        )?;
                    }
                }
                return Ok(events);
            }
            if let Some((touch_index, grade)) = claim_head_press(
                &self.actors[actor_index],
                note,
                touches,
                used,
                line_y,
                area,
                windows_a,
            ) {
                used[touch_index] = true;
                let c0 = self.actors[actor_index].c0;
                events += self.record(note_index, Some(actor_index), EventKind::Hit, grade, c0);
                let actor = &mut self.actors[actor_index];
                actor.head_done = true;
                actor.alive = false;
                self.spawn_reflections(
                    note_index,
                    frame,
                    just_contact(grade, &touches[touch_index]),
                )?;
            }
            return Ok(events);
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
                self.spawn_reflections(note_index, frame, None)?;
            } else if relax {
                if c0 == 1 {
                    if let Some(touch_index) = first_relax_contact(note, touches, used, area) {
                        used[touch_index] = true;
                        let is_switch_long = note.is_switch_long();
                        events += self.record(
                            note_index,
                            Some(actor_index),
                            EventKind::Hit,
                            Grade::Just,
                            c0,
                        );
                        let actor = &mut self.actors[actor_index];
                        actor.head_done = true;
                        actor.long.head = Some(Grade::Just.index() as u8);
                        actor.long.switch_light_frame = Some(self.frame);
                        if !is_switch_long {
                            actor.long.contact_frame = Some(self.frame);
                        }
                        self.spawn_reflections(
                            note_index,
                            frame,
                            just_contact(Grade::Just, &touches[touch_index]),
                        )?;
                    }
                }
            } else if let Some((touch_index, grade)) = claim_head_press(
                &self.actors[actor_index],
                note,
                touches,
                used,
                line_y,
                area,
                windows_a,
            ) {
                used[touch_index] = true;
                let c0 = self.actors[actor_index].c0;
                events += self.record(note_index, Some(actor_index), EventKind::Hit, grade, c0);
                let actor = &mut self.actors[actor_index];
                actor.head_done = true;
                actor.long.head = Some(grade.index() as u8);
                actor.long.switch_light_frame = Some(self.frame);
                self.spawn_reflections(
                    note_index,
                    frame,
                    just_contact(grade, &touches[touch_index]),
                )?;
            }
        }
        if !self.actors[actor_index].head_done {
            return Ok(events);
        }

        Ok(events
            + self.judge_long_body(
                actor_index,
                &mut BodyPolicy::Local {
                    touches,
                    line_y,
                    used,
                    relax,
                },
            ))
    }

    fn judge_slider_body(
        &mut self,
        actor_index: usize,
        policy: &mut BodyPolicy<'_>,
    ) -> Result<usize, String> {
        let note_index = self.actors[actor_index].note_index;
        let area = self.judge_area;
        let frame = self.frame;
        let is_local = matches!(policy, BodyPolicy::Local { .. });
        let held = match policy {
            BodyPolicy::Local {
                touches, line_y, ..
            } => {
                let actor = &self.actors[actor_index];
                let note = self.runtime.note(note_index);
                touches.iter().any(|t| {
                    point_in_rect_with_area(
                        note.kind,
                        note.object_position(),
                        note.t190,
                        note.isset,
                        actor.x,
                        actor.y,
                        t.x,
                        t.y,
                        *line_y,
                        area,
                    )
                })
            }
            _ => false,
        };
        if is_local {
            let state = &mut self.actors[actor_index].long;
            if held {
                state.contact_gap = 0;
                state.contact_frame.get_or_insert(frame);
            } else if state.contact_frame.is_some() {
                state.contact_gap = state.contact_gap.saturating_add(1);
                if state.contact_gap >= 6 {
                    state.contact_frame = None;
                }
            }
        }

        let mut events = 0;
        let n_points = self.runtime.note(note_index).slider_points.len() as i32;
        while self.actors[actor_index].long.body_ticks_done < n_points {
            let index = self.actors[actor_index].long.body_ticks_done as usize;
            let point = self.runtime.note(note_index).slider_points[index];
            let due_frame = self.runtime.note(note_index).arrival() + point.offset;
            let offset = frame - due_frame;
            let (kind, grade, timing) = match policy {
                BodyPolicy::Auto => {
                    if frame < due_frame {
                        break;
                    }
                    (EventKind::PointKeep, Grade::Just, 0)
                }
                BodyPolicy::Opponent { holds } => {
                    if frame < due_frame {
                        break;
                    }
                    if *holds {
                        (EventKind::PointKeep, Grade::Just, 0)
                    } else {
                        (EventKind::PointMiss, Grade::Miss, 0)
                    }
                }
                BodyPolicy::Local {
                    touches, line_y, ..
                } => {
                    if offset > 9 {
                        (EventKind::PointMiss, Grade::Miss, 9)
                    } else if offset >= 0 {
                        let note = self.runtime.note(note_index);
                        let point_x = note.slider_point_x(point.slot)?;
                        let touch_at_point = touches.iter().any(|t| {
                            point_in_rect_with_area(
                                note.kind,
                                note.object_position(),
                                note.t190,
                                note.isset,
                                point_x,
                                *line_y,
                                t.x,
                                t.y,
                                *line_y,
                                area,
                            )
                        });
                        if held || touch_at_point {
                            (EventKind::PointKeep, Grade::Just, offset)
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            };
            events += self.record(note_index, Some(actor_index), kind, grade, timing);
            let state = &mut self.actors[actor_index].long;
            state.body_ticks_done += 1;
            state.seg_start_frame = due_frame;
            state.ticks_done = 0;
            state.last_body = Some(grade.index() as u8);
            state.held = held;
            state.body_missed |= kind == EventKind::PointMiss;
        }

        if self.actors[actor_index].long.body_ticks_done >= n_points {
            self.actors[actor_index].long.ended = true;
            self.actors[actor_index].alive = false;
            return Ok(events);
        }

        let index = self.actors[actor_index].long.body_ticks_done as usize;
        let note = self.runtime.note(note_index);
        let seg_end = note.arrival() + note.slider_points[index].offset;
        let state = &self.actors[actor_index].long;
        let seg_elapsed = frame - state.seg_start_frame;
        let tick_due = 15 + 10 * state.ticks_done;
        if seg_elapsed == tick_due && seg_end - frame >= 15 {
            let auto_or_opponent_held = match policy {
                BodyPolicy::Auto => true,
                BodyPolicy::Opponent { holds } => *holds,
                BodyPolicy::Local { .. } => false,
            };
            let keep = auto_or_opponent_held || held || state.contact_frame.is_some();
            let (kind, grade) = if keep {
                (EventKind::TickKeep, Grade::Keep)
            } else {
                (EventKind::TickMiss, Grade::Miss)
            };
            events += self.record(note_index, Some(actor_index), kind, grade, 0);
            let state = &mut self.actors[actor_index].long;
            state.ticks_done += 1;
            state.body_missed |= !keep;
        }
        Ok(events)
    }

    fn judge_long_body(&mut self, actor_index: usize, policy: &mut BodyPolicy<'_>) -> usize {
        let note_index = self.actors[actor_index].note_index;
        let note = self.runtime.note(note_index);
        let body_frames = note.body_frames();
        let is_local = matches!(policy, BodyPolicy::Local { .. });
        let autoplay = matches!(policy, BodyPolicy::Auto);
        let area = self.judge_area;
        let windows_b = self.windows_b;
        let (held, switch_off_contact, new_press, press_index, relax) = match policy {
            BodyPolicy::Local {
                touches,
                line_y,
                used,
                relax,
            } => {
                let actor = &self.actors[actor_index];
                let contact = touches.iter().any(|t| {
                    point_in_rect_with_area(
                        note.kind,
                        note.object_position(),
                        note.t190,
                        note.isset,
                        actor.x,
                        actor.y,
                        t.x,
                        t.y,
                        *line_y,
                        area,
                    )
                });
                let switch_off_contact = note.is_switch_long()
                    && touches
                        .iter()
                        .any(|t| point_in_switch_release(actor.x, actor.y, t.x, t.y));
                let claims = if note.is_switch_long() {
                    &used[..]
                } else {
                    &[]
                };
                let press = first_press(actor, note, touches, claims, *line_y, area);
                (
                    contact,
                    switch_off_contact,
                    *relax || press.is_some(),
                    press,
                    *relax,
                )
            }
            BodyPolicy::Auto => (true, true, true, None, false),
            BodyPolicy::Opponent { holds } => (*holds, *holds, *holds, None, false),
        };
        let mut events = 0;
        let c0 = self.actors[actor_index].c0;

        let frame = self.frame;

        if !note.is_switch_long() {
            let state = &mut self.actors[actor_index].long;
            // can start contact again after either a hit or a missed
            // head. emits contact loss on the sixth absent step.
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
            // Ordinary long note (/, two-source verified): ticks fire KEEP while the
            // body is held; a head hit without the hold discards its tick events silently;
            // a missed head turns every tick into a MISS. The tail is KEEP when held at the
            // body end, otherwise MISS five frames later.
            let ticks = hold_tick_count(body_frames);
            while self.actors[actor_index].long.ticks_done < ticks {
                let next = hold_tick_c0(self.actors[actor_index].long.ticks_done);
                if c0 > next {
                    break;
                }
                if is_local && !relax && !held && !self.actors[actor_index].long.head_missed {
                    // Head hit but the note is not held: the tick event is discarded (no MISS,
                    // no score). Ledger and the special-objects report.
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

        // Switch long note (research/switchlong-judgement-model.md, /
        // disassembly plus ledger ). All 13,642 shipped type-4 objects have lolength == 0:
        // the body ends exactly at the final switch point — there is no independent tail
        // event. The head press seeds the phase chain, so chart point i (0-based) is a
        // release for even i and a new press for odd i. The state change must be observed
        // inside +-9 frames of the point and is graded JUST/GREAT/GOOD with the B window at
        // the frame it registers. Only a previously acquired contact can produce a release.
        // An unperformed point records one MISS at due + 12 (measured on the arcade,
        // ) and the body continues into the
        // next segment ; the final point — kept or missed — completes the object.
        let arrival = note.arrival();
        let n_points = note.switch_points.len() as i32;
        if self.actors[actor_index].long.seg_start_frame == 0 {
            self.actors[actor_index].long.seg_start_frame = arrival;
        }
        if is_local && relax {
            let state = &mut self.actors[actor_index].long;
            // Relax 只放宽时机，不改变 switch 的相位灯：照亮/熄灭由 ON/OFF 点决定，
            // 触点只用来判定 KEEP 刻度（含松手那一帧，和正常模式的 lost_this_step 对齐）。
            state.contact_gap = if held {
                0
            } else {
                state.contact_gap.saturating_add(1)
            };
        }
        while self.actors[actor_index].long.body_ticks_done < n_points {
            let index = self.actors[actor_index].long.body_ticks_done;
            let due_frame = arrival + self.runtime.note(note_index).switch_points[index as usize];
            let offset = frame - due_frame;
            let (kind, grade, timing) = if is_local {
                if relax {
                    let pressing = index % 2 != 0;
                    let lit = self.actors[actor_index].long.switch_lit_since().is_some();
                    let last = index + 1 == n_points;
                    if offset > SWITCH_POINT_WINDOW.max + 2 {
                        (EventKind::PointMiss, Grade::Miss, SWITCH_POINT_WINDOW.max)
                    } else if offset == 0 {
                        // 只免时机：ON 点要求判定区内有触点（可提前按住）；OFF 点要求已点亮
                        // 且放开区域无触点（可提前放开）。终点的 OFF 帽沿用原版“保持点亮
                        // 即完成”的规则。
                        if last && !pressing && lit {
                            (EventKind::PointKeep, Grade::Just, 0)
                        } else if pressing {
                            let claimed = match &mut *policy {
                                BodyPolicy::Local { touches, used, .. } => first_relax_contact(
                                    self.runtime.note(note_index),
                                    touches,
                                    used,
                                    area,
                                )
                                .map(|index| {
                                    used[index] = true;
                                }),
                                _ => None,
                            };
                            if claimed.is_none() {
                                break;
                            }
                            (EventKind::PointKeep, Grade::Just, 0)
                        } else {
                            if !lit || switch_off_contact {
                                break;
                            }
                            (EventKind::PointKeep, Grade::Just, 0)
                        }
                    } else {
                        break;
                    }
                } else {
                    let outcome = match &mut *policy {
                        BodyPolicy::Local { used, .. } => {
                            let mut fresh_press = press_index.map(|index| &mut used[index]);
                            switch_input(
                                &mut self.actors[actor_index].long,
                                frame,
                                offset,
                                (
                                    if held {
                                        crate::ContactState::Held
                                    } else {
                                        crate::ContactState::Released
                                    },
                                    if switch_off_contact {
                                        crate::ContactState::Held
                                    } else {
                                        crate::ContactState::Released
                                    },
                                    fresh_press.take(),
                                ),
                                if index + 1 == n_points {
                                    crate::SwitchPointOrder::Last
                                } else {
                                    crate::SwitchPointOrder::Intermediate
                                },
                                body_frames + c0,
                                windows_b,
                            )
                        }
                        _ => None,
                    };
                    let Some((kind, grade, timing)) = outcome else {
                        break;
                    };
                    (kind, grade, timing)
                }
            } else if frame >= due_frame {
                if autoplay {
                    (EventKind::PointKeep, Grade::Just, 0)
                } else if held {
                    (EventKind::PointKeep, Grade::Keep, 0)
                } else {
                    (EventKind::PointMiss, Grade::Miss, 0)
                }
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
            } else if relax && index % 2 == 0 {
                // Relax 的 OFF 点收下后保持熄灭，等下一个 ON 点重新点亮。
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

        // Segment-relative KEEP ticks at segment frame 15, 25, 35,... (the arcade type-4
        // branch of : `(elapsed - 15) % 10 == 0` once the segment passed 14
        // frames). The segment must also have at least 15 frames left.
        // keeps a tick in the active phase, including the step that
        // reports contact loss. misses a tick while waiting to reacquire.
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
                let keep = if !is_local {
                    true
                } else if relax {
                    held || state.contact_gap == 1
                } else {
                    state.switch_lit_since().is_some() || lost_this_step
                };
                let (event_kind, grade) = if keep {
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
    pub(super) fn scheduled_judge(
        &mut self,
        note_index: usize,
        grade: Grade,
    ) -> Result<usize, String> {
        let note = self.runtime.note(note_index);
        let actor_index = self
            .actors
            .iter()
            .position(|a| a.note_index == note_index && a.alive);
        let c0 = actor_index.map_or(note.arrival() - self.frame, |i| self.actors[i].c0);
        if let Some(i) = actor_index {
            let actor = &mut self.actors[i];
            actor.head_done = true;
            if note.is_long() || note.is_slider() {
                actor.long.head = Some(grade.index() as u8);
                actor.long.switch_light_frame = Some(self.frame);
                if note.is_slider() {
                    actor.long.seg_start_frame = note.arrival();
                }
            } else {
                actor.alive = false;
            }
        }
        let events = self.record(note_index, actor_index, EventKind::Hit, grade, c0);
        self.spawn_reflections(note_index, self.frame, None)?;
        Ok(events)
    }

    /// Drive both sides in AutoPlay, or only successful opponent holds in normal play.
    pub(super) fn judge_automatic_bodies(&mut self) -> Result<usize, String> {
        let mut events = 0;
        for i in 0..self.actors.len() {
            let actor = &self.actors[i];
            if !actor.alive || !actor.head_done {
                continue;
            }
            let note = self.runtime.note(actor.note_index);
            let is_slider = note.is_slider();
            let hit_head = actor.long.head.is_some();
            let missed_opponent_head = !note.is_local() && actor.long.head_missed;
            if (!note.is_long() && !is_slider)
                || (!hit_head && !missed_opponent_head)
                || (!self.autoplay && note.is_local())
            {
                continue;
            }
            let mut policy = if self.autoplay {
                BodyPolicy::Auto
            } else {
                BodyPolicy::Opponent {
                    holds: hit_head && self.opponent.holds_long(),
                }
            };
            events += if is_slider {
                self.judge_slider_body(i, &mut policy)?
            } else {
                self.judge_long_body(i, &mut policy)
            };
        }
        Ok(events)
    }
}

fn just_contact(grade: Grade, touch: &Touch) -> Option<u64> {
    touch
        .contact
        .filter(|_| grade == Grade::Just)
        .map(|(id, _, _)| id)
}

// : requires a claimed contact for a release. Away from the
// window, / check the current phase; kinds 7 and 8
// relight or extinguish the entire switch without spending a point.
fn switch_input(
    state: &mut crate::actor::LongState,
    frame: i32,
    offset: i32,
    (on_contact, off_contact, fresh_press): (
        crate::ContactState,
        crate::ContactState,
        Option<&mut bool>,
    ),
    order: crate::SwitchPointOrder,
    remaining: i32,
    windows_b: crate::judge::Windows,
) -> Option<(EventKind, Grade, i32)> {
    let pressing = state.body_ticks_done % 2 != 0;
    let lit = state.switch_lit_since().is_some();
    if offset > SWITCH_POINT_WINDOW.max + 2 {
        return Some((EventKind::PointMiss, Grade::Miss, SWITCH_POINT_WINDOW.max));
    }
    if SWITCH_POINT_WINDOW.contains(offset) {
        // / : the semicircular cap completes on time
        // while the preceding ON phase is still active.
        if order == crate::SwitchPointOrder::Last && !pressing && lit && offset >= 0 {
            return Some((EventKind::PointKeep, Grade::Just, 0));
        }
        if pressing {
            *fresh_press? = true;
        } else if !lit || off_contact == crate::ContactState::Held {
            return None;
        }
        return Some((
            EventKind::PointKeep,
            grade_for_hit(windows_b, offset),
            offset,
        ));
    }
    if offset < SWITCH_POINT_WINDOW.min && remaining > 2 {
        if !pressing && on_contact == crate::ContactState::Held {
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
        } else if lit && off_contact == crate::ContactState::Held {
            state.switch_off_frame = Some(frame);
        }
    }
    None
}

/// 本地头部的新按下认领与分级：真实 `judge_actor` 与只读预测 `probe_local_press` 共用，
/// 保证判定矩形、最近中心选择与分级窗口完全一致。
#[allow(
    clippy::too_many_arguments,
    reason = "The shared claim helper keeps the model's explicit judgement inputs"
)]
fn claim_head_press(
    actor: &Actor,
    note: &RuntimeNote,
    touches: &[Touch],
    used: &[bool],
    line_y: i32,
    area: JudgeArea,
    windows_a: Windows,
) -> Option<(usize, Grade)> {
    let index = first_press(actor, note, touches, used, line_y, area)?;
    Some((index, grade_for_hit(windows_a, actor.c0)))
}

/// Closest unused new press to the center of the candidate rectangle.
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
                note.kind,
                note.object_position(),
                note.t190,
                note.isset,
                actor.x,
                actor.y,
                t.x,
                t.y,
                line_y,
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

fn arrival_judge_rect(note: &RuntimeNote, area: JudgeArea) -> Option<crate::judge::Rect> {
    let (tx, ty) = note.target_point().ok()?;
    let line_y = note.geo.judge_line(note.route_side);
    crate::judge::judge_rect(
        note.kind,
        note.object_position(),
        note.t190,
        note.isset,
        tx,
        ty,
        line_y,
        area,
    )
}

fn first_relax_contact(
    note: &RuntimeNote,
    touches: &[Touch],
    used: &[bool],
    area: JudgeArea,
) -> Option<usize> {
    let rect = arrival_judge_rect(note, area)?;
    let (tx, ty) = note.target_point().ok()?;
    touches
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            if used.get(i).copied().unwrap_or(false) || !rect.contains(t.x, t.y) {
                return None;
            }
            let dx = i64::from(t.x) - i64::from(tx);
            let dy = i64::from(t.y) - i64::from(ty);
            Some((dx * dx + dy * dy, i))
        })
        .min()
        .map(|(_, i)| i)
}

fn is_max_grade(kind: EventKind, grade: Grade) -> bool {
    match kind {
        EventKind::Hit | EventKind::PointKeep => grade == Grade::Just,
        EventKind::TickKeep | EventKind::TailKeep => grade == Grade::Keep,
        EventKind::HeadMiss
        | EventKind::TickMiss
        | EventKind::TailMiss
        | EventKind::PointMiss
        | EventKind::AutoMiss => false,
    }
}
#[cfg(test)]
#[path = "judgement/tests.rs"]
mod tests;
