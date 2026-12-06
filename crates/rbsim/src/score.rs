//! Score, gauge and the judgement counters (`CStageInfo`, player struct).
//!
//! Score: each judgement adds the weight 6/4/2/1/0 (`DAT_10284578`, JUST/GREAT/GOOD/KEEP/MISS),
//! capped at 9999. At the end of the song the side whose five counters sum to the chart's total
//! judgement units receives `min(50, max_combo * 50 / units)` points (ledger K22).
//!
//! Gauge: 0..=500, five display segments. The increment depends on the side's base object count
//! (`<= 200`, `201..=400`, `>= 401`), and MISS adds too (ledger K64). The one exception is the
//! long-note body: a tick MISS (kind 4) and any MISS of a type-1 long note add nothing. A local
//! Just Reflec spends 100 gauge and adds 10 points at activation (0x10164dc0, K110).

use crate::judge::Grade;

/// Normal-mode result record (+0x5e4). 0x1015fd60 passes the weighted rate
/// through 0x100afaf0 with x87 single precision before 0x100af570 selects art.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultRate(u16);

impl ResultRate {
    pub fn from_basis_points(points: u16) -> Self {
        Self(points.min(10_000))
    }

    pub fn from_achievement(rate: f32) -> Self {
        Self((rate.clamp(0.0, 1.0) * 10_000.0) as u16)
    }

    pub fn basis_points(self) -> u16 {
        self.0
    }

    pub fn rank(self) -> usize {
        [5500, 6500, 8000, 9000, 9500, 9800].partition_point(|&start| self.0 >= start)
    }

    pub fn rank_name(self) -> &'static str {
        ["C", "B", "A", "AA", "AAA", "AAA+", "S"][self.rank()]
    }
}

/// Per-chart skill in tenths (0x1008c5b0). Historical best score and combo
/// are updated independently. The coefficient is separate from the displayed level.
pub fn skill_tenths(
    coefficient: u16,
    score: u32,
    combo: u32,
    units: u32,
    heads_and_actions: u32,
    launches: u32,
) -> u32 {
    let score_limit =
        (u64::from(units) + 5 * u64::from(heads_and_actions) + 10 * u64::from(launches) + 50)
            as f32;
    let points = score as f32 / score_limit
        * (2 * u32::from(coefficient)) as f32
        * (combo as f32 / units.max(1) as f32);
    ((points + 0.05) * 10.) as u32
}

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
    /// +0x18, incremented by a successful Just Reflec activation (0x10164dc0).
    pub reflec_launches: u32,
    /// Score object's +0x74/+0x78, copied into the result record (0x1015fd60).
    pub reflec_limit: u32,
    /// `+0x1c..0x38`: eight timing buckets; bucket 0 is MISS.
    pub buckets: [u32; 8],
    /// `+0x3c`: current combo.
    pub combo: u32,
    /// `+0x40`: maximum combo.
    pub max_combo: u32,
    /// `+0x44`: second combo counter (not used for display).
    pub combo2: u32,
    /// `+0x60`: displayed Just Reflec charge (K111).
    pub display_gauge: i32,
    /// Full-chart denominator for the arcade achievement rate (0x101643b0).
    pub(crate) max_weight: u32,
    /// Normal-mode CLEAR GAUGE display, in thousandths of the bar (K111).
    pub clear_display: i32,
    /// `+0x64`: gauge, 0..=500.
    pub gauge: i32,
    /// Interface score of this side (`CStageInfo` object), capped at 9999.
    pub score: i32,
    /// Normal HUD readout (+8/+12 in the score object), including its final roll.
    pub display_score: i32,
    pub(crate) score_rolling: bool,
    pub(crate) display_bonus: i32,
    /// Step on which the last chart unit was successfully judged (K108).
    pub no_miss_frame: Option<i32>,
    /// First judgement step at or above the local 70% stage backdrop threshold (K129).
    pub background_threshold_frame: Option<i32>,
}

impl PlayerState {
    /// Settled score, including the last-unit bonus while the HUD is still rolling (K119).
    pub fn score_target(&self) -> i32 {
        (self.score + self.display_bonus).min(9999)
    }

    pub fn achievement(&self) -> f32 {
        if self.max_weight == 0 {
            return 0.0;
        }
        let [just, great, good, keep, _] = self.counters;
        (6 * just + 4 * great + 2 * good + keep) as f32 / self.max_weight as f32
    }

    /// Normal mode maps the difficulty's accuracy threshold to 70% bar length
    /// and the remaining accuracy to the last 30% (0x10164450).
    pub fn clear_basis_points(&self, difficulty: rbchart::Difficulty) -> i32 {
        let threshold = match difficulty {
            rbchart::Difficulty::Basic => 55.0,
            rbchart::Difficulty::Medium => 65.0,
            _ => 75.0,
        };
        let rate = self.achievement() * 100.0;
        // 0x10164450 runs with x87 single precision, including the final sum (K155).
        let below = rate.min(threshold) * 7000.0 / threshold;
        let above = (rate - threshold).max(0.0) * 3000.0 / (100.0 - threshold);
        (below + above) as i32
    }

    /// One judgement event.
    ///
    /// `note_is_long` is true for type 1 long notes. A MISS does not move the gauge when it
    /// belongs to a long note or is a hold tick. Hold ticks and tails bump the long-event counter
    /// `+0x14`.
    pub(crate) fn apply(
        &mut self,
        grade: Grade,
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

pub(crate) fn reflec_limit(eligible: u32, base_objects: usize) -> u32 {
    eligible * GAUGE_TABLE[gauge_tier(base_objects)][Grade::Just.index()] as u32 / 100
}

/// End-of-song combo bonus (`FUN_1015f6e0`): `min(50, max_combo * 50 / units)` when the side's
/// five counters have reached the chart's judgement units, else 0.
///
/// The chart units include ordinary hold tails and the individually timed switch segments (K108).
pub fn end_bonus(state: &PlayerState, units: u32) -> i32 {
    if units == 0 || state.judged_total() < units {
        return 0;
    }
    (state.max_combo as i32 * 50 / units as i32).min(50)
}

#[cfg(test)]
mod tests {
    #[test]
    fn skill_uses_independent_personal_bests_and_rounds_to_tenths() {
        for (score, combo, expected) in [
            (0, 0, 0),
            (3000, 500, 833),
            (3570, 605, 1200),
            (999, 225, 125),
        ] {
            assert_eq!(
                super::skill_tenths(60, score, combo, 605, 551, 16),
                expected
            );
        }
    }

    use super::*;

    #[test]
    fn normal_clear_gauge_matches_the_arcade_at_integer_boundaries() {
        for (just, notes, expected) in [(489, 997, 5282), (195, 300, 7000), (209, 300, 7400)] {
            let player = PlayerState {
                counters: [just, 0, 0, 0, notes - just],
                max_weight: notes * 6,
                ..Default::default()
            };
            assert_eq!(
                player.clear_basis_points(rbchart::Difficulty::Medium),
                expected
            );
        }
    }

    #[test]
    fn result_rank_uses_the_stored_single_precision_rate() {
        for (i, start) in [5500, 6500, 8000, 9000, 9500, 9800].into_iter().enumerate() {
            let rate = ResultRate::from_achievement(f32::from(start) / 10_000.0);
            assert_eq!(rate.basis_points(), start);
            assert_eq!(rate.rank(), i + 1);
            assert_eq!(ResultRate(start - 1).rank(), i);
        }
        assert_eq!(ResultRate::from_achievement(0.549999).basis_points(), 5499);
        assert_eq!(ResultRate::from_achievement(1.05).basis_points(), 10000);
        assert_eq!(ResultRate::default().rank_name(), "C");
    }

    #[test]
    fn score_and_gauge_tier_zero() {
        let mut p = PlayerState::default();
        for _ in 0..23 {
            p.apply(Grade::Just, 4, false, JudgementKind::Hit, 0);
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
        p.apply(Grade::Miss, 0, true, JudgementKind::Head, 0);
        // tick miss: no gauge, one +0x14 event
        p.apply(Grade::Miss, 0, true, JudgementKind::Tick, 0);
        // tail miss: no gauge, one +0x14 event
        p.apply(Grade::Miss, 0, true, JudgementKind::Tail, 0);
        // switch-long head miss is a normal miss for the gauge
        p.apply(Grade::Miss, 0, false, JudgementKind::Head, 0);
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
