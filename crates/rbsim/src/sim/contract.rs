//! Stable simulation inputs, opponent policy and judgement-log output types.

use super::Grade;
use crate::runtime::RuntimeNote;
use crate::score::JudgementKind;
use std::fmt::{self, Write};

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
    /// Unique for one down-to-up lifetime, with its initial playfield position (K110).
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
    /// Independent anchor sampled at judgement time for the stage impact actor (0x1015ecd0).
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

impl Write for LogHash {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        Ok(())
    }
}

impl JudgementEvent {
    fn write_line(&self, out: &mut impl Write) {
        writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{},{}",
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
        .expect("in-memory log writer");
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
        event.write_line(&mut self.hash);
        self.events.push(event);
    }

    /// One line per event, tab separated. The format is part of the test contract: the same
    /// inputs must produce byte-identical text on every platform.
    pub fn to_text(&self) -> String {
        let mut out = String::with_capacity(self.events.len() * 40);
        for e in &self.events {
            e.write_line(&mut out);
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
