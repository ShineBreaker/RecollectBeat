//! Chart-aware one-shot sound eligibility and automatic scheduling.
//!
//! Manual play has local touch feedback and a perfectly timed CPU rival. When both chart halves
//! have an object near the same arrival, the rival attack can land next to the player's early or
//! late touch and read as a flam. The rival's voice yields to any local sound inside the audible
//! flam guard window; opponent-only objects keep their voice. AutoPlay has no local touch
//! conflict, so both halves remain audible.
//!
//! Opponent source objects and both halves in AutoPlay are decided at chart-load time by a
//! deterministic AutoPlay run. The browser can therefore schedule `AudioBufferSource` start
//! times ahead of the render loop. Manual reflection targets exist only after their source is
//! judged, so they are left out of that static schedule and triggered from the live judgement log.

use std::collections::HashSet;

use rbsim::{EventKind, JudgementEvent, Sim};

use super::{Mode, Playback};

/// Largest reach accepted for one local attack, in logic frames (one second). A degenerate route
/// direction must not turn the flam guard into a chart-wide mute.
const RIVAL_PAIR_MAX_REACH_STEPS: i32 = 60;

/// Padding after a local attack's touch window that still reads as one flam. Five logic frames
/// (~83 ms) covers the measured Android SoundPool-to-mixer skew (~74 ms) and leaves WebAudio
/// headroom for input and scheduling jitter.
const RIVAL_PAIR_AUDIO_PAD_STEPS: i32 = 5;

/// One automatic one-shot in the WebAudio pre-schedule.
///
/// `frame` is the judgement frame in the 60 Hz chart clock. `key` uses the browser sound-key
/// order: 0 JUST, 1 GREAT, 2 GOOD, 3 long end. `hit` selects the rival sample for player 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AutomaticSfx {
    pub frame: i32,
    pub player: u8,
    pub key: u8,
    pub hit: bool,
}

impl AutomaticSfx {
    /// Identity of the voice the browser actually starts. A rival head uses the family's
    /// dedicated rival sample; every other event uses its graded key. Collapsing matching
    /// voices matches the live event path's per-frame dedupe.
    fn voice(self) -> (i32, u8, u8, bool) {
        (
            self.frame,
            self.player,
            self.key,
            self.hit && self.player == 1,
        )
    }
}

/// Per-run lookup for rival one-shots that must yield to local chart objects.
#[derive(Debug, Clone, Default)]
pub struct LocalSoundFrames {
    windows: Vec<(i32, i32)>,
}

impl LocalSoundFrames {
    /// Collect the frame spans in which a local attack can sound.
    pub fn collect(source: &Playback) -> Result<Self, String> {
        use rbsim::judge::SWITCH_POINT_WINDOW;

        let judge_area = source.options().judge_area();
        let mut windows = Vec::new();
        for note in source.runtime().notes() {
            if !note.is_local() {
                continue;
            }
            let arrival = note.arrival();
            let bpm = source.runtime().bpm_at(arrival);
            let (early, late) = local_touch_reach(note, bpm, judge_area)?;
            windows.push((
                arrival.saturating_sub(early + RIVAL_PAIR_AUDIO_PAD_STEPS),
                arrival.saturating_add(late + RIVAL_PAIR_AUDIO_PAD_STEPS),
            ));
            for point in &note.switch_points {
                let frame = arrival.saturating_add(*point);
                windows.push((
                    frame.saturating_add(SWITCH_POINT_WINDOW.min - RIVAL_PAIR_AUDIO_PAD_STEPS),
                    frame.saturating_add(SWITCH_POINT_WINDOW.max + RIVAL_PAIR_AUDIO_PAD_STEPS),
                ));
            }
            for point in &note.slider_points {
                let frame = arrival.saturating_add(point.offset);
                windows.push((
                    frame.saturating_sub(RIVAL_PAIR_AUDIO_PAD_STEPS),
                    frame.saturating_add(SWITCH_POINT_WINDOW.max + RIVAL_PAIR_AUDIO_PAD_STEPS),
                ));
            }
        }
        Ok(Self {
            windows: merge_windows(windows),
        })
    }

    /// True when a rival voice at `frame` can interleave with a local attack. Simultaneous chart
    /// objects sound as one local attack in manual play; lane identity is deliberately ignored
    /// because random lanes are resolved per side.
    pub fn has_pair(&self, frame: i32) -> bool {
        let index = self.windows.partition_point(|&(_, hi)| hi < frame);
        self.windows.get(index).is_some_and(|&(lo, _)| lo <= frame)
    }
}

/// Frames before and after a local note's nominal arrival during which a touch can judge it.
///
/// A tap's GOOD judgement has no timing window of its own. Bottom objects can be touched as soon
/// as they enter their judge rectangle (`MIN_BOTTOM_HIT_Y`, 122 px before the 1P line and
/// mirrored on the upper half) and stay hittable until they cross the pass line (`pass_line`,
/// 106 px past the line). TOP objects instead use `judge_rect`'s direct `|tap_y - y| <=
/// half_height` test, scaled by the same judge area. Both spans are converted to frames with
/// the note's actual route speed: the folded template length from `note_route_points` over the
/// note's actual flight steps (a chart source waits `source_entry_steps` at the entry before
/// its route table is rebuilt), matching `rbsim::route::segments`. Long heads pin at the
/// target and are missed once `c0 <= LONG_HEAD_MISS_C0`; because the arrival step judges at
/// `c0 == 1`, the last hittable late frame is `-LONG_HEAD_MISS_C0` (10 frames after arrival).
/// Switch points use the fixed `SWITCH_POINT_WINDOW` (`-9..=9`).
pub fn local_touch_reach(
    note: &rbsim::RuntimeNote,
    arrival_bpm: f64,
    judge_area: rbsim::JudgeArea,
) -> Result<(i32, i32), String> {
    use rbsim::geometry::{LINE_1P, LINE_2P};
    use rbsim::judge::{judge_rect, LONG_HEAD_MISS_C0, MIN_BOTTOM_HIT_Y};

    let (early_px, late_px) = if note.top {
        let reach = judge_rect(
            note.kind,
            rbsim::ObjectPosition::Top,
            note.t190,
            note.isset,
            0,
            0,
            0,
            judge_area,
        )
        .map_or(0, |rect| rect.y1);
        (reach, reach)
    } else {
        let line = note.geo.judge_line(note.route_side);
        let gate = if note.route_side == 1 {
            MIN_BOTTOM_HIT_Y
        } else {
            LINE_1P + LINE_2P - MIN_BOTTOM_HIT_Y
        };
        let pass = note.geo.pass_line(note.route_side);
        ((line - gate).abs(), (pass - line).abs())
    };

    let (points, cmds) = rbsim::actor::note_route_points(note)?;
    let mut total = 0.0_f64;
    let mut prev = points[0];
    let mut dir_y = 0.0_f64;
    for &cmd in cmds.iter() {
        if matches!(cmd, 0 | 4 | 5 | 6) {
            continue;
        }
        let Some(next) = points.get(usize::from(cmd)).copied().flatten() else {
            continue;
        };
        let Some(a) = prev else {
            continue;
        };
        let (dx, dy) = (f64::from(next.0 - a.0), f64::from(next.1 - a.1));
        let len = (dx * dx + dy * dy).sqrt();
        total += len;
        if len > 0.0 {
            dir_y = dy / len;
        }
        prev = Some(next);
    }
    if let (Some(a), Some(b)) = (prev, points[4]) {
        let (dx, dy) = (f64::from(b.0 - a.0), f64::from(b.1 - a.1));
        let len = (dx * dx + dy * dy).sqrt();
        total += len;
        if len > 0.0 {
            dir_y = dy / len;
        }
    }
    let flight_frames = if note.is_source {
        let wait = f64::from(rbsim::runtime::source_entry_steps(
            note.start_frames,
            arrival_bpm,
        ));
        (f64::from(note.fly_frames) - wait).max(1.0)
    } else {
        f64::from(note.fly_frames)
    };
    if total <= 0.0 || note.fly_frames <= 0 {
        return Ok((0, 0));
    }
    let speed = total / flight_frames;
    let vy = (dir_y.abs() * speed).max(f64::EPSILON);
    let frames =
        |px: i32| ((f64::from(px) / vy).ceil() as i32).clamp(0, RIVAL_PAIR_MAX_REACH_STEPS);
    let early = frames(early_px);
    // Long and slider heads pin at the target line and never fly past the pass line; the
    // late reach is set by the c0 miss threshold alone.
    let late = if note.has_sustained_body() {
        -LONG_HEAD_MISS_C0
    } else {
        frames(late_px)
    };
    Ok((early, late))
}

fn merge_windows(mut windows: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    windows.sort_unstable_by_key(|&(lo, _)| lo);
    let mut merged: Vec<(i32, i32)> = Vec::with_capacity(windows.len());
    for (lo, hi) in windows {
        debug_assert!(lo <= hi);
        if let Some(last) = merged.last_mut() {
            if lo <= last.1.saturating_add(1) {
                last.1 = last.1.max(hi);
                continue;
            }
        }
        merged.push((lo, hi));
    }
    merged
}

/// Per-run lookup for rival one-shots that must yield to local chart objects.
#[derive(Debug, Clone, Default)]
pub struct SfxGate {
    local_frames: LocalSoundFrames,
}

impl SfxGate {
    /// Build the gate for manual play only. AutoPlay and Preview return `None`, so every event is
    /// audible.
    pub fn from_playback(playback: &Playback) -> Result<Option<Self>, String> {
        if playback.options().mode != Mode::Game {
            return Ok(None);
        }
        Ok(Some(Self {
            local_frames: LocalSoundFrames::collect(playback)?,
        }))
    }

    /// Whether a live judgement event should request its one-shot sound.
    ///
    /// Local events always sound. In manual play, opponent source objects are already in the
    /// pre-schedule, so live events must not repeat them. Reflection targets exist only after
    /// their source is judged, so an unpaired reflection target sounds from the live event while
    /// a paired one yields to the local chart attack.
    pub fn audible(&self, playback: &Playback, event: &JudgementEvent) -> bool {
        if event.player == 0 {
            return true;
        }
        let Some(note) = playback.runtime().notes().get(event.note_index) else {
            return false;
        };
        match event.kind {
            EventKind::Hit | EventKind::PointKeep => {
                note.source_index().is_some() && !self.paired(note, event)
            }
            _ => false,
        }
    }

    /// Whether a manual rival event belongs in the automatic pre-schedule.
    ///
    /// Opponent source objects use the detached AutoPlay run. Reflection targets are triggered
    /// from the live judgement log so misses and late local sources follow the real timeline.
    fn scheduled_audible(&self, playback: &Playback, event: &JudgementEvent) -> bool {
        if event.player == 0 {
            return false;
        }
        let Some(note) = playback.runtime().notes().get(event.note_index) else {
            return false;
        };
        note.source_index().is_none()
            && matches!(event.kind, EventKind::Hit | EventKind::PointKeep)
            && !self.paired(note, event)
    }

    fn paired(&self, note: &rbsim::RuntimeNote, event: &JudgementEvent) -> bool {
        let frame = match event.kind {
            // A short-flight object can be scheduled at a clamped actor frame, so pair the
            // chart's nominal arrival rather than event.frame.
            EventKind::Hit => note.arrival(),
            _ => event.frame,
        };
        self.local_frames.has_pair(frame)
    }
}

/// Build the one-shot schedule for every voice the chart itself controls.
///
/// A detached AutoPlay run produces exactly the same automatic judgement frames as the on-time
/// rival in manual play. AutoPlay keeps both halves; manual play keeps only unpaired opponent
/// source objects, so local touch feedback remains the only local one-shot source and reflection
/// targets stay on the live judgement path.
pub fn automatic_sfx_schedule(playback: &Playback) -> Result<Vec<AutomaticSfx>, String> {
    let mode = playback.options().mode;
    if mode == Mode::Preview {
        return Ok(Vec::new());
    }
    let gate = SfxGate::from_playback(playback)?;
    let mut sim = Sim::new_autoplay(playback.runtime().clone(), playback.first_frame());
    let mut schedule = Vec::new();
    let mut seen = HashSet::new();
    let mut previous = 0;
    while sim.frame() < playback.end_frame() {
        sim.step(&[])?;
        sim.compact_dead_actors();
        for event in &sim.log().events()[previous..] {
            let Some((key, hit)) = automatic_key(event) else {
                continue;
            };
            if mode == Mode::Game {
                if event.player == 0 {
                    continue;
                }
                if gate
                    .as_ref()
                    .is_some_and(|gate| !gate.scheduled_audible(playback, event))
                {
                    continue;
                }
            }
            let entry = AutomaticSfx {
                frame: event.frame,
                player: event.player,
                key,
                hit,
            };
            if seen.insert(entry.voice()) {
                schedule.push(entry);
            }
        }
        previous = sim.log().events().len();
    }
    Ok(schedule)
}

fn automatic_key(event: &JudgementEvent) -> Option<(u8, bool)> {
    match event.kind {
        EventKind::Hit => Some((event.grade.index() as u8, true)),
        EventKind::PointKeep => Some((0, false)),
        // The rival half never plays long-note voices. Manual local tails are handled by the
        // live touch path; AutoPlay keeps only the local half's long_end in this schedule.
        EventKind::TailKeep if event.player == 0 => Some((3, false)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rbsim::{EventKind, Grade, JudgementEvent, OnTimeOpponent, Sim};

    use super::{automatic_key, automatic_sfx_schedule as schedule_result, AutomaticSfx, SfxGate};
    use crate::playback::{Mode, Options, Playback};

    fn tap(id: u8, side: u8, position: i16) -> serde_json::Value {
        serde_json::json!({
            "starttime": 0,
            "flytime": 2300,
            "id": id,
            "source": -1,
            "numreflectnotes": 0,
            "reflectnotes": [],
            "numalsoreflectednotes": 0,
            "side": side,
            "istop": 0,
            "type": 0,
            "lolength": 0,
            "position": position,
            "isset": 0,
            "magicnumber": 16,
            "chainlastid": -1,
            "chainnextid": -1,
            "chainid": 0,
            "chaindeltatime": 0
        })
    }

    fn chart(local: bool, rival: bool) -> String {
        let mut notes = Vec::new();
        if local {
            notes.push(tap(0, 0, 3));
        }
        if rival {
            notes.push(tap(notes.len() as u8, 1, 4));
        }
        serde_json::json!({
            "header": 1179009618,
            "type": 20,
            "startbpm": 120.0,
            "length": 6000,
            "numnotes": notes.len(),
            "numbpmchanges": 0,
            "numgeneratednotes": notes.len(),
            "numsopoints": 0,
            "notes": notes,
            "bpmchanges": [],
            "sopoints": []
        })
        .to_string()
    }

    fn chart_with_notes(notes: Vec<serde_json::Value>) -> String {
        let generated = notes
            .iter()
            .filter(|note| note["magicnumber"].as_u64().unwrap_or(0) & 0x10 != 0)
            .count();
        serde_json::json!({
            "header": 1179009618,
            "type": 20,
            "startbpm": 120.0,
            "length": 6000,
            "numnotes": notes.len(),
            "numbpmchanges": 0,
            "numgeneratednotes": generated,
            "numsopoints": 0,
            "notes": notes,
            "bpmchanges": [],
            "sopoints": []
        })
        .to_string()
    }

    fn reflection_chart(local_guard: bool) -> String {
        let mut source = tap(0, 0, 3);
        source["flytime"] = serde_json::json!(600);
        source["numreflectnotes"] = serde_json::json!(1);
        source["reflectnotes"] = serde_json::json!([1]);
        let mut target = tap(1, 1, 4);
        target["starttime"] = serde_json::json!(600);
        target["flytime"] = serde_json::json!(600);
        target["source"] = serde_json::json!(0);
        target["magicnumber"] = serde_json::json!(0);
        let mut notes = vec![source, target];
        if local_guard {
            let mut guard = tap(2, 0, 5);
            guard["starttime"] = serde_json::json!(600);
            guard["flytime"] = serde_json::json!(600);
            notes.push(guard);
        }
        chart_with_notes(notes)
    }

    fn chart_with_rival_offset(local_starttime: i32, rival_starttime: i32) -> String {
        let mut local = tap(0, 0, 3);
        local["starttime"] = serde_json::json!(local_starttime);
        let mut rival = tap(1, 1, 4);
        rival["starttime"] = serde_json::json!(rival_starttime);
        chart_with_notes(vec![local, rival])
    }

    fn playback(text: &str, mode: Mode) -> Playback {
        Playback::from_json(
            text,
            Options {
                mode,
                ..Options::default()
            },
        )
        .unwrap()
    }

    fn automatic_sfx_schedule(playback: &Playback) -> Vec<AutomaticSfx> {
        schedule_result(playback).expect("synthetic playback has a valid sound schedule")
    }

    fn one_shots(
        sim: &mut Sim,
        end_frame: i32,
        mode: Mode,
        playback: &Playback,
        gate: Option<&SfxGate>,
    ) -> Vec<AutomaticSfx> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut previous = 0;
        while sim.frame() < end_frame {
            sim.step(&[])
                .expect("synthetic playback produces valid simulation steps");
            sim.compact_dead_actors();
            for event in &sim.log().events()[previous..] {
                let Some((key, hit)) = automatic_key(event) else {
                    continue;
                };
                if mode == Mode::Game
                    && (event.player == 0
                        || gate.is_some_and(|gate| !gate.scheduled_audible(playback, event)))
                {
                    continue;
                }
                let entry = AutomaticSfx {
                    frame: event.frame,
                    player: event.player,
                    key,
                    hit,
                };
                if seen.insert(entry.voice()) {
                    out.push(entry);
                }
            }
            previous = sim.log().events().len();
        }
        out
    }

    fn event(playback: &Playback, note_index: usize, frame: i32) -> JudgementEvent {
        let note = playback.runtime().note(note_index);
        JudgementEvent {
            frame,
            player: note.player_index() as u8,
            note_index,
            note_id: note.id,
            kind: EventKind::Hit,
            grade: Grade::Just,
            c0: 0,
            x: 0,
            y: 0,
            impact_position: (0, 0),
        }
    }

    #[test]
    fn manual_rival_source_is_scheduled_and_yields_to_a_local_object() {
        let playback = playback(&chart(true, true), Mode::Game);
        let gate = SfxGate::from_playback(&playback)
            .unwrap()
            .expect("game playback has a sound gate");
        let rival = playback
            .runtime()
            .notes()
            .iter()
            .position(|note| !note.is_local())
            .unwrap();
        let local = playback
            .runtime()
            .notes()
            .iter()
            .position(|note| note.is_local())
            .unwrap();
        let rival_arrival = playback.runtime().note(rival).arrival();
        let rival_event = event(&playback, rival, rival_arrival);
        let local_event = event(&playback, local, rival_arrival);
        assert!(gate.audible(&playback, &local_event));
        assert!(
            !gate.audible(&playback, &rival_event),
            "live rival sources must not repeat the static schedule"
        );
        assert!(!gate.scheduled_audible(&playback, &rival_event));
    }

    #[test]
    fn manual_rival_source_keeps_its_voice_in_the_static_schedule_only() {
        let playback = playback(&chart(false, true), Mode::Game);
        let gate = SfxGate::from_playback(&playback)
            .unwrap()
            .expect("game playback has a sound gate");
        let rival = playback
            .runtime()
            .notes()
            .iter()
            .position(|note| !note.is_local())
            .unwrap();
        let arrival = playback.runtime().note(rival).arrival();
        let rival_event = event(&playback, rival, arrival);
        assert!(!gate.audible(&playback, &rival_event));
        assert!(gate.scheduled_audible(&playback, &rival_event));
    }

    #[test]
    fn flam_guard_window_covers_adjacent_rounding_but_not_independent_hits() {
        let playback = playback(&chart(true, true), Mode::Game);
        let gate = SfxGate::from_playback(&playback)
            .unwrap()
            .expect("game playback has a sound gate");
        let rival = playback
            .runtime()
            .notes()
            .iter()
            .position(|note| !note.is_local())
            .unwrap();
        let arrival = playback.runtime().note(rival).arrival();
        let at = |frame| {
            let mut event = event(&playback, rival, frame);
            event.kind = EventKind::PointKeep;
            event
        };
        assert!(!gate.scheduled_audible(&playback, &at(arrival)));
        assert!(gate.scheduled_audible(&playback, &at(arrival + 61)));
    }

    #[test]
    fn early_and_late_good_touch_windows_mute_a_rival_at_250ms() {
        for (local_start, rival_start) in [(0, 250), (250, 0)] {
            let playback = playback(
                &chart_with_rival_offset(local_start, rival_start),
                Mode::Game,
            );
            let gate = SfxGate::from_playback(&playback)
                .unwrap()
                .expect("game playback has a sound gate");
            let rival = playback
                .runtime()
                .notes()
                .iter()
                .position(|note| !note.is_local())
                .unwrap();
            let rival_arrival = playback.runtime().note(rival).arrival();
            assert!(!gate.scheduled_audible(&playback, &event(&playback, rival, rival_arrival)));
            assert!(automatic_sfx_schedule(&playback).is_empty());
        }
    }

    #[test]
    fn manual_reflections_are_live_only_when_unpaired() {
        let unpaired = playback(&reflection_chart(false), Mode::Game);
        let gate = SfxGate::from_playback(&unpaired)
            .unwrap()
            .expect("unpaired game playback has a sound gate");
        let source_event = event(&unpaired, 0, unpaired.runtime().note(0).arrival());
        let target_arrival = unpaired.runtime().note(1).arrival();
        let target_event = event(&unpaired, 1, target_arrival);
        assert!(gate.audible(&unpaired, &source_event));
        assert!(gate.audible(&unpaired, &target_event));
        assert!(!gate.scheduled_audible(&unpaired, &target_event));
        assert!(
            automatic_sfx_schedule(&unpaired).is_empty(),
            "manual reflections are not part of the static schedule"
        );

        let paired = playback(&reflection_chart(true), Mode::Game);
        let gate = SfxGate::from_playback(&paired)
            .unwrap()
            .expect("paired game playback has a sound gate");
        let target_arrival = paired.runtime().note(1).arrival();
        assert!(!gate.audible(&paired, &event(&paired, 1, target_arrival)));
        let mut point = event(&paired, 1, target_arrival);
        point.kind = EventKind::PointKeep;
        assert!(!gate.audible(&paired, &point));
        point.frame = target_arrival + 61;
        assert!(gate.audible(&paired, &point));
    }

    #[test]
    fn manual_rival_long_tails_never_use_the_live_path() {
        let playback = playback(&reflection_chart(false), Mode::Game);
        let gate = SfxGate::from_playback(&playback)
            .unwrap()
            .expect("game playback has a sound gate");
        let mut tail = event(&playback, 1, playback.runtime().note(1).arrival());
        tail.kind = EventKind::TailKeep;
        assert!(!gate.audible(&playback, &tail));
    }

    #[test]
    fn autoplay_keeps_both_halves() {
        let playback = playback(&chart(true, true), Mode::Auto);
        assert!(SfxGate::from_playback(&playback).unwrap().is_none());
    }

    #[test]
    fn autoplay_schedule_contains_both_sides_and_dedupes_a_frame_group() {
        let both = playback(&chart(true, true), Mode::Auto);
        let schedule = automatic_sfx_schedule(&both);
        assert_eq!(schedule.len(), 2);
        assert_eq!(schedule[0].player, 0);
        assert_eq!(schedule[1].player, 1);
        assert!(schedule.iter().all(|event| event.key == 0 && event.hit));

        let doubled = playback(
            &serde_json::json!({
                "header": 1179009618,
                "type": 20,
                "startbpm": 120.0,
                "length": 6000,
                "numnotes": 2,
                "numbpmchanges": 0,
                "numgeneratednotes": 2,
                "numsopoints": 0,
                "notes": [
                    tap(0, 0, 3),
                    tap(1, 0, 4),
                ],
                "bpmchanges": [],
                "sopoints": []
            })
            .to_string(),
            Mode::Auto,
        );
        assert_eq!(automatic_sfx_schedule(&doubled).len(), 1);
    }

    #[test]
    fn a_local_hit_and_point_on_one_frame_share_the_same_voice() {
        let hit = AutomaticSfx {
            frame: 120,
            player: 0,
            key: 0,
            hit: true,
        };
        let point = AutomaticSfx { hit: false, ..hit };
        assert_eq!(hit.voice(), point.voice());

        let rival_hit = AutomaticSfx { player: 1, ..hit };
        let rival_point = AutomaticSfx { player: 1, ..point };
        assert_ne!(rival_hit.voice(), rival_point.voice());
    }

    #[test]
    fn manual_schedule_keeps_only_unpaired_rival_heads() {
        let paired = playback(&chart(true, true), Mode::Game);
        assert!(automatic_sfx_schedule(&paired).is_empty());

        let independent = playback(&chart(false, true), Mode::Game);
        let schedule = automatic_sfx_schedule(&independent);
        assert_eq!(schedule.len(), 1);
        assert_eq!(schedule[0].player, 1);
        assert!(schedule[0].hit);

        let local_only = playback(&chart(true, false), Mode::Game);
        assert!(automatic_sfx_schedule(&local_only).is_empty());

        let preview = playback(&chart(true, true), Mode::Preview);
        assert!(automatic_sfx_schedule(&preview).is_empty());
    }

    #[test]
    fn autoplay_schedules_only_the_local_long_tail() {
        let mut long_tap = tap(0, 0, 3);
        long_tap["type"] = serde_json::json!(1);
        long_tap["lolength"] = serde_json::json!(500);
        let mut rival_long = tap(1, 1, 4);
        rival_long["type"] = serde_json::json!(1);
        rival_long["lolength"] = serde_json::json!(500);
        let text = serde_json::json!({
            "header": 1179009618,
            "type": 20,
            "startbpm": 120.0,
            "length": 6000,
            "numnotes": 2,
            "numbpmchanges": 0,
            "numgeneratednotes": 2,
            "numsopoints": 0,
            "notes": [long_tap, rival_long],
            "bpmchanges": [],
            "sopoints": []
        })
        .to_string();
        let schedule = automatic_sfx_schedule(&playback(&text, Mode::Auto));
        assert!(schedule
            .iter()
            .any(|event| event.player == 0 && event.key == 3));
        assert!(!schedule
            .iter()
            .any(|event| event.player == 1 && event.key == 3));
    }

    #[test]
    fn schedules_match_full_deterministic_runs() {
        let text = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../viewer/tests/fixtures/synthetic.json"
        ));

        let manual = playback(text, Mode::Game);
        let gate = SfxGate::from_playback(&manual)
            .unwrap()
            .expect("manual playback has a sound gate");
        let mut manual_sim = Sim::new(
            manual.runtime().clone(),
            manual.first_frame(),
            Box::new(OnTimeOpponent),
        );
        assert_eq!(
            automatic_sfx_schedule(&manual),
            one_shots(
                &mut manual_sim,
                manual.end_frame(),
                Mode::Game,
                &manual,
                Some(&gate),
            ),
        );

        let auto = playback(text, Mode::Auto);
        let mut auto_sim = Sim::new_autoplay(auto.runtime().clone(), auto.first_frame());
        let auto_schedule = automatic_sfx_schedule(&auto);
        assert!(auto_schedule.iter().any(|event| event.hit));
        assert!(auto_schedule
            .iter()
            .any(|event| !event.hit && event.key == 0));
        assert!(auto_schedule
            .iter()
            .any(|event| !event.hit && event.key == 3));
        assert_eq!(
            auto_schedule,
            one_shots(&mut auto_sim, auto.end_frame(), Mode::Auto, &auto, None,),
        );
    }

    fn slider_vs_rival_chart(rival_start_ms: i32) -> String {
        serde_json::json!({
            "header": 1179009618,
            "type": 20,
            "startbpm": 120.0,
            "length": 8000,
            "numnotes": 2,
            "numbpmchanges": 0,
            "numgeneratednotes": 2,
            "numsopoints": 2,
            "notes": [
                {
                    "starttime": 0, "flytime": 1200, "id": 0, "source": -1,
                    "numreflectnotes": 0, "reflectnotes": [], "numalsoreflectednotes": 0,
                    "side": 0, "istop": 0, "type": 2, "lolength": 0, "position": 0,
                    "isset": 0, "magicnumber": 16, "chainlastid": -1, "chainnextid": -1,
                    "chainid": 0, "chaindeltatime": 0
                },
                {
                    "starttime": rival_start_ms, "flytime": 1200, "id": 1, "source": -1,
                    "numreflectnotes": 0, "reflectnotes": [], "numalsoreflectednotes": 0,
                    "side": 1, "istop": 0, "type": 0, "lolength": 0, "position": 3,
                    "isset": 0, "magicnumber": 16, "chainlastid": -1, "chainnextid": -1,
                    "chainid": 0, "chaindeltatime": 0
                }
            ],
            "bpmchanges": [],
            "sopoints": [
                {"noteid": 0, "id": 0, "position": 6, "starttime": 800, "flytime": 1200},
                {"noteid": 0, "id": 1, "position": 2, "starttime": 1400, "flytime": 1200}
            ]
        })
        .to_string()
    }

    #[test]
    fn manual_rival_yields_to_local_slider_point_window() {
        // Place the rival so its arrival lands on the slider's first inflection point.
        let probe = playback(&slider_vs_rival_chart(0), Mode::Game);
        let slider = probe
            .runtime()
            .notes()
            .iter()
            .find(|n| n.is_local())
            .unwrap();
        let point_frame = slider.arrival() + slider.slider_points[0].offset;
        let rival_arrival_ms = ((point_frame as f64) * 1000.0 / 60.0).round() as i32 - 1200;
        let mut chosen = None;
        for delta in -30..=30 {
            let pb = playback(&slider_vs_rival_chart(rival_arrival_ms + delta), Mode::Game);
            let rival = pb.runtime().notes().iter().find(|n| !n.is_local()).unwrap();
            if rival.arrival() == point_frame {
                chosen = Some(pb);
                break;
            }
        }
        let pb = chosen.expect("expected a rival start that lands on the slider point frame");
        let rival = pb.runtime().notes().iter().find(|n| !n.is_local()).unwrap();
        let rival_idx = pb
            .runtime()
            .notes()
            .iter()
            .position(|n| !n.is_local())
            .unwrap();
        let gate = SfxGate::from_playback(&pb)
            .unwrap()
            .expect("game playback has a sound gate");
        let rival_event = event(&pb, rival_idx, rival.arrival());
        assert!(
            !gate.scheduled_audible(&pb, &rival_event),
            "rival at slider inflection point must yield to local slider point"
        );
        assert!(automatic_sfx_schedule(&pb).is_empty());
    }

    #[test]
    fn local_slider_touch_reach_is_clamped_like_long_head() {
        let pb = playback(&slider_vs_rival_chart(5000), Mode::Game);
        let slider = pb.runtime().notes().iter().find(|n| n.is_local()).unwrap();
        let bpm = pb.runtime().bpm_at(slider.arrival());
        let (_, late) = super::local_touch_reach(slider, bpm, pb.options().judge_area()).unwrap();
        assert_eq!(late, -rbsim::judge::LONG_HEAD_MISS_C0);
    }
}
