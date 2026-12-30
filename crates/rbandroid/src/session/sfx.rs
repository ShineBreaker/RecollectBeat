use super::*;

/// Which chart half owns a sound or HUD readout. `rbsim` uses player 0 for the local half.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SoundSide {
    Local,
    Rival,
}

impl SoundSide {
    fn from_player(player: u8) -> Self {
        if player == 0 {
            Self::Local
        } else {
            Self::Rival
        }
    }

    fn is_rival(self) -> bool {
        self == Self::Rival
    }
}

/// Whether a requested judgement voice was produced by the audio bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundOutcome {
    Sounded,
    Silent,
}

impl SoundOutcome {
    fn sounded(self) -> bool {
        matches!(self, Self::Sounded)
    }
}

/// Gain of the rival half's hit sound relative to the local one. The viewer mixes the
/// opponent at 0.45 against 0.75 ; the cabinet's own balance is not measured.
const RIVAL_GAIN: f32 = 0.6;

#[derive(Clone, Copy)]
enum ScheduledLayer {
    Hit { rival: bool },
    Correct,
}

#[derive(Clone)]
enum ScheduledAction {
    OneShot {
        key: &'static str,
        fallback: Option<&'static str>,
        layer: ScheduledLayer,
    },
    LoopStart {
        key: &'static str,
        layer: ScheduledLayer,
    },
    LoopEnd,
}

#[derive(Clone)]
pub(super) struct ScheduledSfx {
    frame: i32,
    note_index: usize,
    action: ScheduledAction,
}

pub(super) const LOCAL_SFX_JUST: u16 = 1 << 0;
pub(super) const LOCAL_SFX_GREAT: u16 = 1 << 1;
pub(super) const LOCAL_SFX_GOOD: u16 = 1 << 2;
pub(super) const LOCAL_SFX_LONG_ON: u16 = 1 << 3;
pub(super) const LOCAL_SFX_LONG_END: u16 = 1 << 4;
const LOCAL_SFX_DAMAGE: u16 = 1 << 5;
const LOCAL_SFX_BIGBANG: u16 = 1 << 6;
const LOCAL_SFX_CORRECT: u16 = 1 << 7;

/// 已在真实 Down 时提前发声的本地命中记录：真实判定步据此跳过重复发声。
#[derive(Debug, Clone, Copy)]
pub(super) struct PrevoicedSound {
    pub(super) frame: i32,
    pub(super) note_index: usize,
    pub(super) kind: rbsim::EventKind,
    /// 预发时是否真的产生了声音（用于保持与未预发声路径一致的遥测计数）。
    pub(super) sounded: bool,
}

/// Counts of judgement sounds, logged every 64 local hits. On the device this tells a silent
/// stretch apart: hits that produced no trigger mean the bank lacks the voice (or sound is
/// off), while a run without hits means nothing was judged in the first place.
#[derive(Debug, Default)]
pub(super) struct SfxTelemetry {
    local_hits: u64,
    local_sounded: u64,
    rival_hits: u64,
    rival_sounded: u64,
}

impl SfxTelemetry {
    fn record(&mut self, side: SoundSide, outcome: SoundOutcome) {
        if side.is_rival() {
            self.rival_hits += 1;
            self.rival_sounded += u64::from(outcome.sounded());
        } else {
            self.local_hits += 1;
            self.local_sounded += u64::from(outcome.sounded());
        }
        if self.local_hits == 64 {
            log::info!(
                target: "rbtelemetry",
                "sfx over the last 64 local hits: local {}/64 sounded, rival {}/{} sounded",
                self.local_sounded,
                self.rival_sounded,
                self.rival_hits
            );
            *self = Self::default();
        }
    }
}

fn autoplay_hit_key(grade: Grade) -> Option<&'static str> {
    match grade {
        Grade::Just => Some("hit_just"),
        Grade::Great => Some("hit_great"),
        Grade::Good => Some("hit_good"),
        _ => None,
    }
}

fn local_hit_bit(grade: Grade) -> Option<u16> {
    match grade {
        Grade::Just => Some(LOCAL_SFX_JUST),
        Grade::Great => Some(LOCAL_SFX_GREAT),
        Grade::Good => Some(LOCAL_SFX_GOOD),
        _ => None,
    }
}

/// Build deterministic AutoPlay and CPU-opponent sound events ahead of the display clock.
///
/// AutoPlay has no input, and the CPU opponent is independent of local input, so a core replay
/// can convert their judgement frames into output sample positions before the first frame.
///
/// In manual play the rival's reflection targets are deliberately left out of this static
/// schedule: they are spawned by the source object's judgement and are triggered from the live
/// judgement log by [`Session::sound_new_judgements`]. Opponent source objects remain scheduled
/// here. AutoPlay keeps every event because both halves run through the same deterministic core.
pub(super) fn build_scheduled_sfx(
    source: &Playback,
    local_frames: Option<&LocalSoundFrames>,
) -> Result<Vec<ScheduledSfx>, String> {
    use rbsim::EventKind;

    let mut replay = Playback::new(source.chart().clone(), source.options())?;
    replay.set_opponent_level(source.opponent_level())?;
    replay.set_infinite_just_reflec(source.infinite_just_reflec())?;
    replay.set_opponent_just_reflec(source.opponent_just_reflec());
    let mut schedule = Vec::new();
    let note_meta = |index: usize| {
        source
            .runtime()
            .notes()
            .get(index)
            .map(|note| (note.kind.is_long(), note.arrival() + note.body_frames() + 4))
    };
    let mut seen_one_shots = std::collections::HashSet::new();
    // Local longs whose keep loop is scheduled, mapped to the frame of their latest
    // judgement event so far: the loop ends on that last event. An ordinary long ends
    // on its tail event; a switch long ends on its last switch point and records no
    // tail, so a tail-only rule left its loop running for the rest of the song.
    let mut keep_loops = std::collections::HashMap::new();
    let mut push_one_shot = |schedule: &mut Vec<ScheduledSfx>,
                             frame: i32,
                             note_index: usize,
                             key: &'static str,
                             fallback: Option<&'static str>,
                             side: SoundSide,
                             layer: ScheduledLayer| {
        if !seen_one_shots.insert((frame, key, side)) {
            return;
        }
        schedule.push(ScheduledSfx {
            frame,
            note_index,
            action: ScheduledAction::OneShot {
                key,
                fallback,
                layer,
            },
        });
    };
    let manual = source.options().mode != Mode::Auto;
    replay.advance_to(time_at_frame(replay.end_frame()))?;
    for event in replay.judgement_events() {
        let side = SoundSide::from_player(event.player);
        let rival = side.is_rival();
        if !rival && manual {
            continue;
        }
        if rival {
            if let Some(frames) = local_frames {
                let note = source.runtime().notes().get(event.note_index);
                // Manual reflections are spawned when their source is judged; schedule them
                // from the live judgement log so misses, late touches and long-note sources
                // all produce the same timeline as the simulation.
                if note.is_some_and(|note| note.source_index().is_some()) {
                    continue;
                }
                let nominal = match (event.kind, note) {
                    // A short-flight object can be scheduled at a clamped actor frame, so pair
                    // the chart's nominal arrival rather than event.frame.
                    (EventKind::Hit, Some(note)) => note.arrival(),
                    _ => event.frame,
                };
                if frames.has_pair(nominal) {
                    continue;
                }
            }
        }
        if let Some(end) = keep_loops.get_mut(&event.note_index) {
            *end = event.frame;
        }
        match event.kind {
            EventKind::Hit | EventKind::PointKeep => {
                // The manual CPU replay grades switch points as KEEP, while AutoPlay grades
                // them JUST; the rival's point voice is the same plain tap in both cases.
                let grade_key = match event.kind {
                    EventKind::PointKeep if rival => Some("hit_just"),
                    _ => autoplay_hit_key(event.grade),
                };
                if let Some(grade_key) = grade_key {
                    let wide = event.kind == EventKind::Hit
                        && source.runtime().note(event.note_index).kind.is_slide();
                    let (key, fallback) = match (wide, rival) {
                        (true, true) => ("bigbang_rival", Some(grade_key)),
                        (true, false) => ("bigbang", Some(grade_key)),
                        (false, true) => ("rival", Some(grade_key)),
                        (false, false) => (grade_key, None),
                    };
                    push_one_shot(
                        &mut schedule,
                        event.frame,
                        event.note_index,
                        key,
                        fallback,
                        side,
                        ScheduledLayer::Hit { rival },
                    );
                    if !rival && event.grade == Grade::Just {
                        push_one_shot(
                            &mut schedule,
                            event.frame,
                            event.note_index,
                            "hit_correct",
                            None,
                            SoundSide::Local,
                            ScheduledLayer::Correct,
                        );
                    }
                    if !rival
                        && event.kind == EventKind::Hit
                        && note_meta(event.note_index).is_some_and(|(long, _)| long)
                    {
                        push_one_shot(
                            &mut schedule,
                            event.frame,
                            event.note_index,
                            "long_on",
                            None,
                            SoundSide::Local,
                            ScheduledLayer::Hit { rival: false },
                        );
                        schedule.push(ScheduledSfx {
                            frame: event.frame,
                            note_index: event.note_index,
                            action: ScheduledAction::LoopStart {
                                key: "long_loop",
                                layer: ScheduledLayer::Hit { rival: false },
                            },
                        });
                        keep_loops.insert(event.note_index, event.frame);
                    }
                }
            }
            EventKind::TailKeep
                if !rival && note_meta(event.note_index).is_some_and(|(long, _)| long) =>
            {
                push_one_shot(
                    &mut schedule,
                    event.frame,
                    event.note_index,
                    "long_end",
                    None,
                    SoundSide::Local,
                    ScheduledLayer::Hit { rival: false },
                );
            }
            _ => {}
        }
    }
    // Queued after every loop start so the mixer finds the voice it releases, then sorted
    // back into frame order (stable: a start keeps its place before its end).
    for (note_index, frame) in keep_loops {
        schedule.push(ScheduledSfx {
            frame,
            note_index,
            action: ScheduledAction::LoopEnd,
        });
    }
    schedule.sort_by_key(|entry| entry.frame);
    Ok(schedule)
}

impl Session {
    /// Live-update the judgement sound configuration (volumes double as on/off switches).
    pub fn set_sfx_config(&mut self, sfx: SfxConfig) {
        self.sfx = sfx;
    }

    fn allow_local_sfx_with(
        &self,
        frame: i32,
        bit: u16,
        frame_cell: &std::cell::Cell<i32>,
        mask_cell: &std::cell::Cell<u16>,
    ) -> bool {
        if frame_cell.get() != frame {
            frame_cell.set(frame);
            mask_cell.set(0);
        }
        if mask_cell.get() & bit != 0 {
            return false;
        }
        mask_cell.set(mask_cell.get() | bit);
        true
    }

    /// Mark one local one-shot voice in a judgement frame. Chord objects and a long head with
    /// a same-frame switch point share one voice, matching the viewer's frame-grouped playback.
    fn allow_local_sfx(&self, frame: i32, bit: u16) -> bool {
        self.allow_local_sfx_with(frame, bit, &self.local_sfx_frame, &self.local_sfx_mask)
    }

    fn sound_local_hit_with_state(
        &self,
        frame: i32,
        note_index: usize,
        kind: rbsim::EventKind,
        grade: Grade,
        key: &'static str,
        dedupe: (&std::cell::Cell<i32>, &std::cell::Cell<u16>),
    ) -> bool {
        let (frame_cell, mask_cell) = dedupe;
        let gain = self.sfx.hit_gain;
        let wide = kind == rbsim::EventKind::Hit
            && self.playback.runtime().note(note_index).kind.is_slide();
        if wide && !self.allow_local_sfx_with(frame, LOCAL_SFX_BIGBANG, frame_cell, mask_cell) {
            return false;
        }
        let sounded = gain > 0.0
            && ((wide && self.audio.trigger_sfx("bigbang", gain))
                || (local_hit_bit(grade).is_some_and(|bit| {
                    self.allow_local_sfx_with(frame, bit, frame_cell, mask_cell)
                }) && self.audio.trigger_sfx(key, gain)));
        if grade == Grade::Just
            && self.sfx.correct_gain > 0.0
            && self.allow_local_sfx_with(frame, LOCAL_SFX_CORRECT, frame_cell, mask_cell)
        {
            self.audio.trigger_sfx("hit_correct", self.sfx.correct_gain);
        }
        sounded
    }

    /// A wide hit prefers its own sample; if absent it shares the regular chord attack.
    fn sound_local_hit(
        &self,
        frame: i32,
        note_index: usize,
        kind: rbsim::EventKind,
        grade: Grade,
        key: &'static str,
    ) -> bool {
        self.sound_local_hit_with_state(
            frame,
            note_index,
            kind,
            grade,
            key,
            (&self.local_sfx_frame, &self.local_sfx_mask),
        )
    }

    /// 在真实 Down 到达、且下一步必定判定命中该本地对象时立刻预发声。
    ///
    /// 复刻 `sound_new_judgements` 的本地 Hit 分支：同一套帧内去重掩码（同帧和弦只响一次
    /// 同一种声音）、宽键/分级/正解音以及长押的 `long_on` 与 `long_loop`。真实判定步读取到
    /// 预留后跳过这些声音，因此不会复响；发声内容与正常判定路径完全一致。
    pub(super) fn prevoice_local_hit(
        &mut self,
        note_index: usize,
        frame: i32,
        kind: rbsim::EventKind,
        grade: Grade,
    ) {
        use rbsim::EventKind;
        if kind != EventKind::Hit {
            return;
        }
        // 声音被禁用（或只禁用打击音且没有正解音）时绝不预播，避免误响。
        if self.sfx.hit_gain <= 0.0 && self.sfx.correct_gain <= 0.0 {
            return;
        }
        let Some(key) = autoplay_hit_key(grade) else {
            return;
        };
        let Some(note) = self.playback.runtime().notes().get(note_index) else {
            return;
        };
        if self.prevoiced.iter().any(|entry| {
            entry.frame == frame && entry.note_index == note_index && entry.kind == kind
        }) {
            return;
        }
        let is_long = note.kind.is_long();
        let sounded = self.sound_local_hit_with_state(
            frame,
            note_index,
            kind,
            grade,
            key,
            (&self.prevoice_sfx_frame, &self.prevoice_sfx_mask),
        );
        self.prevoiced.push(PrevoicedSound {
            frame,
            note_index,
            kind,
            sounded,
        });
        if is_long && self.sfx.hit_gain > 0.0 {
            let loop_id = format!("keep{note_index}");
            if self.allow_local_sfx_with(
                frame,
                LOCAL_SFX_LONG_ON,
                &self.prevoice_sfx_frame,
                &self.prevoice_sfx_mask,
            ) {
                self.audio.trigger_sfx("long_on", self.sfx.hit_gain);
            }
            self.audio
                .loop_sfx(&loop_id, "long_loop", self.sfx.hit_gain * 0.8);
        }
    }

    /// 丢弃已过去逻辑步的预留：没有兑现的预测事件不会再来，不能误压后续真实发声。
    fn expire_prevoiced(&mut self, logic_frame: i32) {
        self.prevoiced.retain(|entry| {
            if entry.frame > logic_frame {
                return true;
            }
            // 同一步内的滑出或取消可能让预判长押未兑现，不能让循环声一直播放。
            if self
                .playback
                .runtime()
                .note(entry.note_index)
                .kind
                .is_long()
            {
                self.audio
                    .release_sfx_loop(&format!("keep{}", entry.note_index));
            }
            false
        });
    }

    /// Only a new local judgement can close the last unit. This also covers AutoPlay,
    /// without replaying its already scheduled hit sounds or retriggering on rival hits.
    fn sound_finish(&self) {
        let Some(state) = self.playback.game_state() else {
            return;
        };
        let [just, great, good, keep, miss] = state.counters[0];
        if state.normal_clear && miss == 0 && just + great + good + keep == state.judgement_units[0]
        {
            if great == 0 && good == 0 && self.audio.trigger_sfx("exc", 1.0) {
                return;
            }
            self.audio.trigger_sfx("fc", 1.0);
        }
    }

    /// Phase 2C：在真实 Down 上立刻预测下一步判定并预发声。
    ///
    /// 只在能精确复用真实判定路径时发声（Game 模式、非回放、非 AutoPlay、声音已开启，
    /// 且触摸到期步不晚于下一步）；否则保持静默，由步边界精确唤醒的正常判定路径发声。
    pub(super) fn prevoice_down(&mut self, event: PointerEvent) {
        if event.action != PointerAction::Down {
            return;
        }
        if self.phase != Phase::Playing || self.replay_events.is_some() {
            return;
        }
        if self.playback.options().mode != Mode::Game || self.playback.options().mods.autoplay {
            return;
        }
        if self.sfx.hit_gain <= 0.0 && self.sfx.correct_gain <= 0.0 {
            return;
        }
        let due_frame = event.due_frame();
        let next_frame = self.playback.logic_frame().saturating_add(1);
        // 事件若晚于下一步到期，只能在更晚的步判定，而那时的对象位置无法从当前状态精确
        // 预测，保守放弃预发声。
        if due_frame > next_frame {
            return;
        }
        // 只读预演真实步的触摸集合（包含此前同帧排队的多指按下），不复制整条输入轨迹；
        // 按指针生命周期找到本次 Down 在集合里的位置。
        let lifetime = (u64::from(event.pointer) << 32) | u64::from(next_frame as u32);
        let contact = Some((lifetime, event.x, event.y));
        let touches = self.tracker.peek_touches_for_step_with(next_frame, event);
        let Some(index) = touches
            .iter()
            .position(|touch| touch.is_new && touch.contact == contact)
        else {
            return;
        };
        let Some(hit) = self.playback.probe_local_press(&touches, index, due_frame) else {
            return;
        };
        // 合法时间窗：`grade_for_hit` 对窗外也给 GOOD，几何矩形在 TOP 对象或刚生成的
        // 远距离对象上仍可能命中；预发声必须同时落在该对象的真实触摸可达窗口内，
        // 窗外一律不预播（交给步边界的正常判定发声）。
        let inside_window = {
            let note = self.playback.runtime().note(hit.note_index);
            let bpm = self.playback.runtime().bpm_at(note.arrival());
            let judge_area = self.playback.options().judge_area();
            match rbviewer_core::playback::local_touch_reach(note, bpm, judge_area) {
                Ok((early, late)) => {
                    // 判定步 F 的 `c0 = arrival - F + 1`；触摸可达帧区间
                    // `[arrival - early, arrival + late]` 换算为 `[1 - late, 1 + early]`。
                    hit.c0 >= 1 - late && hit.c0 <= 1 + early
                }
                Err(_) => false,
            }
        };
        if !inside_window {
            return;
        }
        self.prevoice_local_hit(hit.note_index, hit.frame, rbsim::EventKind::Hit, hit.grade);
    }

    /// Scan new judgement events: trigger sounds for both halves and maintain the local
    /// active-hold table that drives keep loops and the KEEP caption.
    ///
    /// Sound policy (approximations marked, since the original's exact mixing is unknown):
    /// - tap/slide/head hits: graded one-shot hit_just/great/good, plus hit_correct on JUST;
    /// - the rival half sounds whether it is drawn or not: its hits take the family's `rival`
    ///   voice when the bank has one, else the graded tap, at `RIVAL_GAIN`, and never the
    ///   accent or the long-note voices (the viewer's rule). In manual play a rival hit whose
    ///   nominal arrival is within the local touch window is silent regardless of lane: the
    ///   local tap is the player's feedback, and layering the perfectly timed rival tap turns an
    ///   early/late touch into a flam. AutoPlay keeps both halves because there is no local
    ///   touch to conflict with;
    /// - manual-mode rival reflections are spawned by their source's judgement, so they are not
    ///   in the static schedule; they are queued onto the mixer timeline here, using the same
    ///   frame and the same pairing window as the scheduled rival voices;
    /// - long-note heads additionally open the `long_on` accent and the keyed `long_loop`
    ///   voice when the family ships them (exported arcade families do);
    /// - switch-point keeps replay the graded one-shot (the families ship no point sound);
    /// - the tail ends the keep and releases the loop. A switch long records no tail: the
    ///   sweep below ends its loop once its body is over.
    ///
    /// Misses stay silent unless the preset provides a damage sound.
    pub(super) fn sound_new_judgements(&mut self) {
        let events = self.playback.judgement_events();
        let new_events = &events[self.sfx_cursor..];
        if new_events.iter().any(|event| event.player == 0) {
            self.sound_finish();
        }
        if self.playback.options().mode == Mode::Auto {
            self.sfx_cursor = events.len();
            return;
        }
        use rbsim::{EventKind, Grade};
        let frame_now = self.playback.frame();
        let note_meta = |index: usize| {
            self.playback.runtime().notes().get(index).map(|note| {
                (
                    note.kind.is_long(),
                    note.arrival() + note.body_frames() + 4,
                    note.body_frames(),
                )
            })
        };
        for event in new_events {
            if event.player != 0 {
                let Some(note) = self.playback.runtime().notes().get(event.note_index) else {
                    continue;
                };
                if note.source_index().is_some()
                    && matches!(event.kind, EventKind::Hit | EventKind::PointKeep)
                {
                    let sounded = self.rival_reflection_sfx(event, note);
                    self.sfx_telemetry.record(
                        SoundSide::Rival,
                        if sounded {
                            SoundOutcome::Sounded
                        } else {
                            SoundOutcome::Silent
                        },
                    );
                }
                continue;
            }
            if event.grade == Grade::Miss
                && self.sfx.hit_gain > 0.0
                && self.allow_local_sfx(event.frame, LOCAL_SFX_DAMAGE)
            {
                self.audio.trigger_sfx("damage", self.sfx.hit_gain);
            }
            let hit_key = autoplay_hit_key(event.grade);
            match event.kind {
                EventKind::Hit => {
                    let prevoiced_index = self.prevoiced.iter().position(|entry| {
                        entry.frame == event.frame
                            && entry.note_index == event.note_index
                            && entry.kind == event.kind
                    });
                    let prevoiced = prevoiced_index.map(|position| self.prevoiced.remove(position));
                    if let Some(key) = hit_key {
                        let sounded = match prevoiced {
                            Some(entry) => entry.sounded,
                            None => self.sound_local_hit(
                                event.frame,
                                event.note_index,
                                event.kind,
                                event.grade,
                                key,
                            ),
                        };
                        self.sfx_telemetry.record(
                            SoundSide::Local,
                            if sounded {
                                SoundOutcome::Sounded
                            } else {
                                SoundOutcome::Silent
                            },
                        );
                    }
                    if hit_key.is_some() {
                        if let Some((is_long, end_frame, _)) = note_meta(event.note_index) {
                            if is_long {
                                let loop_id = format!("keep{}", event.note_index);
                                if self.sfx.hit_gain > 0.0 && prevoiced.is_none() {
                                    if self.allow_local_sfx(event.frame, LOCAL_SFX_LONG_ON) {
                                        self.audio.trigger_sfx("long_on", self.sfx.hit_gain);
                                    }
                                    self.audio.loop_sfx(
                                        &loop_id,
                                        "long_loop",
                                        self.sfx.hit_gain * 0.8,
                                    );
                                }
                                self.active_holds
                                    .insert(event.note_index, (event.frame, end_frame));
                            }
                        }
                    }
                }
                EventKind::PointKeep => {
                    if let Some(key) = hit_key {
                        let sounded = self.sound_local_hit(
                            event.frame,
                            event.note_index,
                            event.kind,
                            event.grade,
                            key,
                        );
                        self.sfx_telemetry.record(
                            SoundSide::Local,
                            if sounded {
                                SoundOutcome::Sounded
                            } else {
                                SoundOutcome::Silent
                            },
                        );
                    }
                }
                EventKind::TickKeep | EventKind::TickMiss | EventKind::PointMiss => {}
                EventKind::TailKeep | EventKind::TailMiss => {
                    if self.active_holds.remove(&event.note_index).is_some() {
                        self.audio
                            .release_sfx_loop(&format!("keep{}", event.note_index));
                        if event.kind == EventKind::TailKeep
                            && self.sfx.hit_gain > 0.0
                            && self.allow_local_sfx(event.frame, LOCAL_SFX_LONG_END)
                        {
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
        let logic_now = self.playback.logic_frame();
        self.expire_prevoiced(logic_now);
    }

    /// Queue one dynamic rival reflection tap on the mixer timeline.
    ///
    /// Reflections belong to the opponent half, so their one-shots share the mixer timeline with
    /// the pre-scheduled rival voices and the song instead of using the local SoundPool path.
    /// The manual pairing window still applies; same-frame reflections share one attack.
    fn rival_reflection_sfx(
        &self,
        event: &rbsim::JudgementEvent,
        note: &rbsim::RuntimeNote,
    ) -> bool {
        if self.sfx.hit_gain <= 0.0 || !self.rival_sfx_enabled {
            return false;
        }
        let nominal = match event.kind {
            rbsim::EventKind::Hit => note.arrival(),
            _ => event.frame,
        };
        if self
            .local_sound_frames
            .as_ref()
            .is_some_and(|frames| frames.has_pair(nominal))
        {
            return false;
        }
        if self.reflection_sfx_frame.get() == event.frame {
            return false;
        }
        let stream_seconds = self.clock.stream_time_for_chart(time_at_frame(event.frame));
        if !stream_seconds.is_finite() || stream_seconds < 0.0 {
            return false;
        }
        self.reflection_sfx_frame.set(event.frame);
        let stream_frame = (stream_seconds * f64::from(self.audio.sample_rate())).round() as u64;
        let gain = self.sfx.hit_gain * RIVAL_GAIN;
        (note.kind.is_slide() && self.audio.schedule_sfx("bigbang_rival", gain, stream_frame))
            || self.audio.schedule_sfx("rival", gain, stream_frame)
            || self.audio.schedule_sfx("hit_just", gain, stream_frame)
    }

    pub(super) fn schedule_autoplay_sfx(&self) {
        if self.scheduled_sfx.is_empty() {
            return;
        }
        let rate = self.audio.sample_rate();
        // A wide and a regular note can share a chord. Deduplicate their actual fallback
        // voices too, since the preset is not installed yet when the schedule is built.
        let mut attacks = std::collections::HashSet::new();
        let mut chord = None;
        for entry in &self.scheduled_sfx {
            if chord != Some(entry.frame) {
                chord = Some(entry.frame);
                attacks.clear();
            }
            let stream_seconds = self.clock.stream_time_for_chart(time_at_frame(entry.frame));
            if !stream_seconds.is_finite() || stream_seconds < 0.0 {
                continue;
            }
            let stream_frame = (stream_seconds * f64::from(rate)).round() as u64;
            match &entry.action {
                ScheduledAction::OneShot {
                    key,
                    fallback,
                    layer,
                } => {
                    let gain = match layer {
                        ScheduledLayer::Hit { rival } => {
                            self.sfx.hit_gain
                                * if *rival {
                                    if self.rival_sfx_enabled {
                                        RIVAL_GAIN
                                    } else {
                                        0.0
                                    }
                                } else {
                                    1.0
                                }
                        }
                        ScheduledLayer::Correct => self.sfx.correct_gain,
                    };
                    if gain <= 0.0 {
                        continue;
                    }
                    let rival = matches!(layer, ScheduledLayer::Hit { rival: true });
                    let middle = (*key == "bigbang_rival").then_some("rival");
                    for voice in [Some(*key), middle, *fallback].into_iter().flatten() {
                        if !attacks.insert((rival, voice))
                            || self.audio.schedule_sfx(voice, gain, stream_frame)
                        {
                            break;
                        }
                    }
                }
                ScheduledAction::LoopStart { key, layer } => {
                    let loop_id = format!("keep{}", entry.note_index);
                    let gain = match layer {
                        ScheduledLayer::Hit { rival } => {
                            self.sfx.hit_gain
                                * if *rival {
                                    if self.rival_sfx_enabled {
                                        RIVAL_GAIN
                                    } else {
                                        0.0
                                    }
                                } else {
                                    1.0
                                }
                                * 0.8
                        }
                        ScheduledLayer::Correct => 0.0,
                    };
                    if gain > 0.0 {
                        self.audio
                            .schedule_loop_sfx(&loop_id, key, gain, stream_frame);
                    }
                }
                ScheduledAction::LoopEnd => {
                    self.audio
                        .release_sfx_loop_at(&format!("keep{}", entry.note_index), stream_frame);
                }
            }
        }
    }
}
