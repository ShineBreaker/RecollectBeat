//! Score, gauge and the judgement counters (`CStageInfo`, player struct).
//!
//! Score: each judgement adds the weight 6/4/2/1/0 (`DAT_10284578`, JUST/GREAT/GOOD/KEEP/MISS),
//! capped at 9999. At the end of the song the side whose five counters sum to the chart's total
//! judgement units receives `min(50, max_combo * 50 / units)` points (ledger K22).
//!
//! Gauge: 0..=500, five display segments. The increment depends on the side's base object count
//! (`<= 200`, `201..=400`, `>= 401`), and MISS adds too (ledger K64). The one exception is the
//! long-note body: a tick MISS (kind 4) and any MISS of a type-1 long note add nothing. Just
//! Reflec is **not** implemented: its gesture condition is unresolved (ledger K64, tech profile
//! 6 item 4), so no gauge is ever spent and no bonus points are granted.

use crate::judge::Grade;

/// Internal score classification for one judgement event.
///
/// The arcade stores these categories as numeric judge kinds, but score and gauge rules only
/// need the semantic groups below. Keeping the conversion at the simulation boundary prevents
/// raw kind numbers from spreading through the score state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JudgementKind {
    Hit,
    Head,
    Tick,
    Tail,
    Point,
}

impl JudgementKind {
    const fn is_tick(self) -> bool {
        matches!(self, Self::Tick)
    }

    const fn counts_long_event(self) -> bool {
        matches!(self, Self::Tick | Self::Tail)
    }
}

/// Gauge increment table by tier: `[JUST, GREAT, GOOD, KEEP, MISS]`.
const GAUGE_TABLE: [[i32; 5]; 3] = [[5, 3, 1, 0, 5], [4, 2, 1, 0, 4], [3, 2, 1, 0, 3]];

/// One side's player struct (`player+0x00..`, 0x84 bytes in the game).
#[derive(Debug, Clone, Default)]
pub struct PlayerState {
    /// `+0x00..0x10`: JUST, GREAT, GOOD, KEEP, MISS counts.
    pub counters: [u32; 5],
    /// `+0x14`: long-note tick/tail event counter.
    pub long_events: u32,
    /// `+0x1c..0x38`: eight timing buckets; bucket 0 is MISS.
    pub buckets: [u32; 8],
    /// `+0x3c`: current combo.
    pub combo: u32,
    /// `+0x40`: maximum combo.
    pub max_combo: u32,
    /// `+0x44`: second combo counter (not used for display).
    pub combo2: u32,
    /// `+0x64`: gauge, 0..=500.
    pub gauge: i32,
    /// Interface score of this side (`CStageInfo` object), capped at 9999.
    pub score: i32,
}

impl PlayerState {
    /// One judgement event.
    ///
    /// `note_is_long` is true for type 1 long notes. A MISS does not move the gauge when it
    /// belongs to a long note or is a hold tick. Hold ticks and tails bump the long-event counter
    /// `+0x14`.
    pub(crate) fn apply(
        &mut self,
        grade: Grade,
        c0: i32,
        bucket: usize,
        note_is_long: bool,
        judgement_kind: JudgementKind,
        gauge_tier: usize,
    ) {
        self.counters[grade.index()] += 1;
        self.buckets[bucket.min(7)] += 1;
        if grade == Grade::Miss {
            self.combo = 0;
            self.combo2 = 0;
        } else {
            self.combo += 1;
            self.combo2 += 1;
            self.max_combo = self.max_combo.max(self.combo);
        }
        let _ = c0;
        let add = self.score + grade.score_value();
        self.score = add.min(9999);
        let skip_gauge = grade == Grade::Miss && (note_is_long || judgement_kind.is_tick());
        if !skip_gauge {
            self.gauge = (self.gauge + GAUGE_TABLE[gauge_tier.min(2)][grade.index()]).clamp(0, 500);
        }
        if judgement_kind.counts_long_event() {
            self.long_events += 1;
        }
    }

    /// Sum of the five judgement counters.
    pub fn judged_total(&self) -> u32 {
        self.counters.iter().sum()
    }
}

/// Gauge tier of a side by its base object count (`scoreObj+0x64/+0x68`).
pub fn gauge_tier(base_objects: usize) -> usize {
    if base_objects <= 200 {
        0
    } else if base_objects <= 400 {
        1
    } else {
        2
    }
}

/// End-of-song combo bonus (`FUN_1015f6e0`): `min(50, max_combo * 50 / units)` when the side's
/// five counters have reached the chart's judgement units, else 0.
///
/// The unit count per note is one plus the long-note ticks (`1 + (lo >= 30 ? 1 + (lo-30)/10 : 0)`).
/// The granted condition is computed from the counters, which include one extra tail event per
/// long note; the shipped code compares the counter sum with the unit sum, so the tail event can
/// make the sum exceed the units. Both `>=` and `==` are equivalent for the songs verified here;
/// `>=` is used.
pub fn end_bonus(state: &PlayerState, units: u32) -> i32 {
    if units == 0 || state.judged_total() < units {
        return 0;
    }
    (state.max_combo as i32 * 50 / units as i32).min(50)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_and_gauge_tier_zero() {
        let mut p = PlayerState::default();
        for _ in 0..23 {
            p.apply(Grade::Just, 0, 4, false, JudgementKind::Hit, 0);
        }
        assert_eq!(p.counters[0], 23);
        assert_eq!(p.score, 138);
        assert_eq!(p.gauge, 115);
        assert_eq!(p.max_combo, 23);
    }

    #[test]
    fn long_misses_do_not_move_the_gauge() {
        let mut p = PlayerState::default();
        // type 1 head miss: no gauge, no +0x14 event
        p.apply(Grade::Miss, 0, 0, true, JudgementKind::Head, 0);
        // tick miss: no gauge, one +0x14 event
        p.apply(Grade::Miss, 0, 0, true, JudgementKind::Tick, 0);
        // tail miss: no gauge, one +0x14 event
        p.apply(Grade::Miss, 0, 0, true, JudgementKind::Tail, 0);
        // switch-long head miss is a normal miss for the gauge
        p.apply(Grade::Miss, 0, 0, false, JudgementKind::Head, 0);
        assert_eq!(p.counters[4], 4);
        assert_eq!(p.gauge, 5);
        assert_eq!(p.long_events, 2);
    }

    #[test]
    fn gauge_tiers() {
        assert_eq!(gauge_tier(200), 0);
        assert_eq!(gauge_tier(201), 1);
        assert_eq!(gauge_tier(401), 2);
    }
}
