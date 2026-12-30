//! Stable simulation inputs, opponent policy and judgement-log output types.

use super::Grade;
use crate::runtime::RuntimeNote;
use crate::score::JudgementKind;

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
    /// Unique for one down-to-up lifetime, with its initial playfield position.
    pub contact: Option<(u64, i32, i32)>,
}

impl Touch {
    pub fn new_press(x: i32, y: i32) -> Touch {
        Touch {
            x,
            y,
            is_new: true,
            contact: None,
        }
    }

    pub fn hold(x: i32, y: i32) -> Touch {
        Touch {
            x,
            y,
            is_new: false,
            contact: None,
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

#[derive(Debug, Clone, Copy)]
pub struct CpuOpponent {
    level: u8,
}

impl CpuOpponent {
    pub fn new(level: u8) -> Self {
        Self {
            level: level.clamp(1, 10),
        }
    }
}

impl OpponentPolicy for CpuOpponent {
    fn decide(&mut self, note: &RuntimeNote) -> OpponentOutcome {
        if self.level == 10 {
            return OpponentOutcome::Hit {
                grade: Grade::Just,
                offset: 0,
            };
        }
        let key = u64::from(note.id)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .wrapping_add((note.start_frames as u32 as u64) << 17)
            .wrapping_add((note.final_slot as u32 as u64) << 9)
            .wrapping_add(note.index as u64);
        let roll = cpu_roll(key);
        let error = u32::from(10 - self.level);
        if roll < error * 2 {
            return OpponentOutcome::Skip;
        }
        let (grade, offset) = if roll < error * 4 {
            (Grade::Good, timing_offset(key, 5, 7))
        } else if roll < error * 7 {
            (Grade::Great, timing_offset(key, 2, 4))
        } else {
            (Grade::Just, timing_offset(key, 0, 1))
        };
        OpponentOutcome::Hit { grade, offset }
    }
}

fn cpu_roll(key: u64) -> u32 {
    let mixed = key ^ (key >> 30);
    (mixed.wrapping_mul(0xbf58_476d_1ce4_e5b9) % 100) as u32
}

fn timing_offset(key: u64, minimum: i32, maximum: i32) -> i32 {
    if minimum == 0 {
        return (key % 3) as i32 - 1;
    }
    let magnitude = minimum + ((key >> 8) % (maximum - minimum + 1) as u64) as i32;
    if key & 1 == 0 {
        -magnitude
    } else {
        magnitude
    }
}

#[cfg(test)]
mod cpu_tests {
    use super::{cpu_roll, CpuOpponent, OpponentOutcome, OpponentPolicy};
    use crate::runtime::RuntimeNote;
    use crate::Grade;

    #[test]
    fn cpu_levels_are_deterministic_and_level_ten_is_perfect() {
        let mut cpu = CpuOpponent::new(10);
        for index in 0..256 {
            let note = RuntimeNote {
                index,
                id: index as u16,
                source: -1,
                reflect_notes: Vec::new(),
                also_reflected: 0,
                side: 1,
                kind: rbchart::Kind::Tap,
                top: false,
                is_vertical: false,
                lolength_ms: 0,
                position: 0,
                isset: 0,
                magic: 0,
                chain_last: -1,
                chain_next: -1,
                chain_id: -1,
                chain_delta: 0,
                start_frames: index as i32,
                fly_frames: 0,
                lol_frames: 0,
                lane160: 0,
                f148: 1,
                t190: -1,
                dur154: 0,
                mask: [false; 10],
                lane184: -1,
                final_slot: 9,
                rnd16c: -1,
                rndpos170: -1,
                entry: (0, 0),
                route_side: 0,
                geo: crate::geometry::Geo::new(1.0).unwrap(),
                is_source: true,
                switch_points: Vec::new(),
                switch_markers: Vec::new(),
                slider_points: Vec::new(),
            };
            assert!(matches!(
                cpu.decide(&note),
                OpponentOutcome::Hit {
                    grade: Grade::Just,
                    ..
                }
            ));
        }
        assert_eq!(cpu_roll(17), cpu_roll(17));
        assert_ne!(cpu_roll(17), cpu_roll(18));
    }

    #[test]
    fn weaker_cpu_levels_miss_more_notes() {
        let missed = |level: u8| {
            (0..10_000u64)
                .filter(|key| cpu_roll(*key) < u32::from(10 - level) * 2)
                .count()
        };
        for level in 1..10 {
            assert!(missed(level) >= missed(level + 1));
        }
        assert!(missed(1) > missed(9));
    }
}

/// Event families recorded in the judgement log.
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

    /// Score classification used by the gauge and long-event counters.
    pub(super) fn judge_kind(self) -> JudgementKind {
        match self {
            EventKind::Hit => JudgementKind::Hit,
            EventKind::HeadMiss => JudgementKind::Head,
            EventKind::TickKeep | EventKind::TickMiss => JudgementKind::Tick,
            EventKind::TailKeep | EventKind::TailMiss => JudgementKind::Tail,
            EventKind::PointKeep | EventKind::PointMiss => JudgementKind::Point,
            EventKind::AutoMiss => JudgementKind::Head,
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
    /// Independent anchor sampled at judgement time for the stage impact actor.
    pub impact_position: (i32, i32),
}

/// Append-only judgement log with a deterministic text form and a stable hash.
#[derive(Debug, Clone, Default)]
pub struct JudgementLog {
    events: Vec<JudgementEvent>,
    hash: LogHash,
}

#[derive(Debug, Clone)]
struct LogHash(u64);

impl Default for LogHash {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl LogHash {
    fn update(&mut self, text: &str) {
        for byte in text.bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

impl JudgementEvent {
    fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{},{}\n",
            self.frame,
            self.player,
            self.note_index,
            self.note_id,
            self.kind.as_str(),
            self.grade.as_str(),
            self.c0,
            self.x,
            self.y
        )
    }
}

impl JudgementLog {
    pub fn events(&self) -> &[JudgementEvent] {
        &self.events
    }

    pub fn clear(&mut self) {
        self.events.clear();
        self.hash = LogHash::default();
    }

    pub(super) fn push(&mut self, event: JudgementEvent) {
        self.hash.update(&event.line());
        self.events.push(event);
    }

    /// One line per event, tab separated. The format is part of the test contract: the same
    /// inputs must produce byte-identical text on every platform.
    pub fn to_text(&self) -> String {
        let mut out = String::with_capacity(self.events.len() * 40);
        for e in &self.events {
            out.push_str(&e.line());
        }
        out
    }

    /// FNV-1a 64 of the text form.
    pub fn hash(&self) -> u64 {
        self.hash.0
    }
}

/// What one step did.
#[derive(Debug, Clone, Copy, Default)]
pub struct StepReport {
    pub events: usize,
    pub spawned: usize,
}

/// 下一步判定对一次新按下（`Touch::is_new`）的只读预测结果。
///
/// 与 [`Sim::probe_local_press`] 一起用于即时预发声：字段就是该步真实判定会写进
/// `JudgementEvent` 的帧、对象、分级与 `c0`。预测只在完全复刻真实判定路径时返回
/// `Some`，否则返回 `None`，调用方应保守回退到步边界唤醒。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalPressProbe {
    pub note_index: usize,
    /// 预测的判定步（始终是当前 `Sim::frame()` 的下一步）。
    pub frame: i32,
    pub grade: Grade,
    pub c0: i32,
}
