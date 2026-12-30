//! Score, gauge and the judgement counters (`CStageInfo`, player struct).
//!
//! Score: each judgement adds the weight 6/4/2/1/0 (`DAT_10284578`, JUST/GREAT/GOOD/KEEP/MISS)
//! multiplied by the play mods' per-note score multiplier, accumulated at `f64` precision and
//! rounded to the displayed integer score. The score is not capped. Just Reflec activations
//! (`+10`) and the end-of-song combo bonus (`min(50, max_combo * 50 / units)`) are added
//! unscaled.
//!
//! Gauge: 0..=500, five display segments. The increment depends on the side's base object count
//! (`<= 200`, `201..=400`, `>= 401`), and MISS adds too (ledger ). The one exception is the
//! long-note body: a tick MISS (kind 4) and any MISS of a type-1 long note add nothing. A local
//! Just Reflec spends 100 gauge and adds 10 points at activation.

use crate::judge::Grade;

/// Normal-mode result record (+0x5e4). passes the weighted rate
/// through with x87 single precision before selects art.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultRate(u16);

impl ResultRate {
    const THRESHOLDS: [u16; 6] = [5500, 6500, 8000, 9000, 9500, 9800];

    pub(crate) fn next_rank(self) -> Option<Self> {
        Self::THRESHOLDS.get(self.rank()).copied().map(Self)
    }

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
        Self::THRESHOLDS.partition_point(|&start| self.0 >= start)
    }

    pub fn rank_name(self) -> &'static str {
        ["C", "B", "A", "AA", "AAA", "AAA+", "S"][self.rank()]
    }
}

/// Per-chart skill in tenths. Historical best score and combo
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

/// Normal-mode gauge rule. The arcade keeps it in the play request's `+0x434` field
/// (`stage+0x33b0` after the stage copy at ), independently of the chart
/// difficulty: BASIC through WHITE HARD all reachable either rule.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GaugeMode {
    /// `+0x434 == 0`: the CLEAR GAUGE (`cl_gauge`, 0..=10000 basis points).
    #[default]
    Standard,
    /// Non-zero rule: HARD/HP. loads `hard_gauge` for 1/2/3; the HARD HUD
    /// (selects `gmbase_01`) reads life from the rule object (+0x20 local,
    /// +0x24 rival) and shows DANGER while life <= 30% of the maximum.
    Hard,
}

impl GaugeMode {
    pub const fn is_hard(self) -> bool {
        matches!(self, Self::Hard)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Hard => "hard",
        }
    }
}

/// HARD/HP life for one side, in tenths of a point.
///
/// The arcade keeps the local life as a float in the rule object's `+0x20` and the rival's
/// in `+0x24` (copied from `stage+0x6a8/+0x6ac` by ). Tenths match the smallest
/// authored step (0.9 damage multipliers) while keeping the simulation integral.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Life {
    /// `+0x20`/`+0x24`: current life, 0..=max.
    pub current: i32,
    /// `+0x48`/`+0x4c`: maximum life. The reference HARD HUD ran 130.
    pub max: i32,
}

impl Default for Life {
    fn default() -> Self {
        Self {
            current: 1300,
            max: 1300,
        }
    }
}

impl Life {
    /// on the +0x20 channel: JUST +1.0, GOOD -2 * `stage+0x694`, MISS -5 *
    /// `stage+0x694`, KEEP/GREAT unchanged. The multiplier defaults to 1.0 (,
    /// live-verified on a normal stage), i.e. 2.0 and 5.0; can retune it per
    /// play. The 130-point maximum is the value the reference HARD HUD implies: 23 MISS *
    /// 5.0 + 15 = 130 with no hits in its judge row.
    pub(crate) fn apply(&mut self, grade: Grade) {
        let delta = match grade {
            Grade::Just => 10,
            Grade::Good => -20,
            Grade::Miss => -50,
            Grade::Great | Grade::Keep => 0,
        };
        self.current = (self.current + delta).clamp(0, self.max.max(0));
    }

    /// rounds the float through the runtime `ftol` (nearest).
    pub const fn display(self) -> i32 {
        (self.current + 5) / 10
    }

    pub const fn max_display(self) -> i32 {
        (self.max + 5) / 10
    }

    /// Bar fraction: the `reflesia_life_gauge_*` timelines run 0..=240 at one pixel per
    /// frame, and the observed HARD HUD advanced one tick per life point at max 100.
    pub fn fraction(self) -> f32 {
        if self.max <= 0 {
            0.0
        } else {
            self.current as f32 / self.max as f32
        }
    }

    /// : DANGER while `life <= max * 0.3`, only for a non-zero gauge rule.
    pub const fn danger(self) -> bool {
        self.current * 10 <= self.max * 3
    }

    /// tints the digits red below one third of the maximum.
    pub const fn low(self) -> bool {
        self.current * 3 <= self.max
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
    /// +0x18, incremented by a successful Just Reflec activation.
    pub reflec_launches: u32,
    /// Score object's +0x74/+0x78, copied into the result record.
    pub reflec_limit: u32,
    /// `+0x1c..0x38`: eight timing buckets; bucket 0 is MISS.
    pub buckets: [u32; 8],
    /// `+0x3c`: current combo.
    pub combo: u32,
    /// `+0x40`: maximum combo.
    pub max_combo: u32,
    /// `+0x44`: second combo counter (not used for display).
    pub combo2: u32,
    /// `+0x60`: displayed Just Reflec charge.
    pub display_gauge: i32,
    /// Full-chart denominator for the arcade achievement rate.
    pub(crate) max_weight: u32,
    /// Normal-mode CLEAR GAUGE display, in thousandths of the bar.
    pub clear_display: i32,
    /// `+0x64`: gauge, 0..=500.
    pub gauge: i32,
    /// HARD/HP life (rule object `+0x20`); tracked for every gauge rule like the arcade.
    pub life: Life,
    /// Interface score of this side (`CStageInfo` object); not capped.
    pub score: i32,
    /// Sum of every judgement's `score_value * multiplier` at high precision.
    pub note_score_accum: f64,
    /// Unscaled integer bonuses: Just Reflec activations and the finalized combo bonus.
    pub bonus_score: i32,
    /// Optional cap restoring the pre-19-mod 9999 limit during legacy replay verification.
    pub score_cap: Option<i32>,
    /// Normal HUD readout (+8/+12 in the score object), including its final roll.
    pub display_score: i32,
    pub(crate) score_rolling: bool,
    pub(crate) display_bonus: i32,
    /// Step on which the last chart unit was successfully judged.
    pub no_miss_frame: Option<i32>,
    /// Step on which the HARD/HP life reached zero (`` sets the fail flag).
    /// Tracked for every gauge rule; only the HARD mode ends the song on it.
    pub failed_frame: Option<i32>,
    /// First judgement step at or above the local 70% stage backdrop threshold.
    pub background_threshold_frame: Option<i32>,
}

impl PlayerState {
    /// Settled score, including the last-unit bonus while the HUD is still rolling.
    pub fn score_target(&self) -> i32 {
        let total = self.score + self.display_bonus;
        match self.score_cap {
            Some(cap) => total.min(cap),
            None => total,
        }
    }

    pub(crate) fn refresh_score(&mut self) {
        let total = self.note_score_accum.round() as i32 + self.bonus_score;
        self.score = match self.score_cap {
            Some(cap) => total.min(cap),
            None => total,
        };
    }

    pub fn achievement(&self) -> f32 {
        if self.max_weight == 0 {
            return 0.0;
        }
        self.earned_weight() as f32 / self.max_weight as f32
    }

    pub(crate) fn earned_weight(&self) -> u32 {
        let [just, great, good, keep, _] = self.counters;
        6 * just + 4 * great + 2 * good + keep
    }

    /// Normal mode maps the difficulty's accuracy threshold to 70% bar length
    /// and the remaining accuracy to the last 30%.
    pub fn clear_basis_points(&self, difficulty: rbchart::Difficulty) -> i32 {
        let threshold = match difficulty {
            rbchart::Difficulty::Basic => 55.0,
            rbchart::Difficulty::Medium => 65.0,
            _ => 75.0,
        };
        let rate = self.achievement() * 100.0;
        // runs with x87 single precision, including the final sum.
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
        note_duration: crate::NoteDuration,
        judgement_kind: JudgementKind,
        gauge_tier: usize,
        score_multiplier: f64,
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
        self.note_score_accum += f64::from(grade.score_value()) * score_multiplier;
        self.refresh_score();
        let skip_gauge = grade == Grade::Miss
            && (note_duration == crate::NoteDuration::Long || judgement_kind.is_tick());
        if !skip_gauge {
            self.gauge = (self.gauge + GAUGE_TABLE[gauge_tier.min(2)][grade.index()]).clamp(0, 500);
        }
        if judgement_kind.counts_long_event() {
            self.long_events += 1;
        }
        // Unlike the Just Reflec gauge, the HP channel takes every MISS, long bodies
        // included (case 4 does not test the holder kind).
        self.life.apply(grade);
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

/// End-of-song combo bonus (``): `min(50, max_combo * 50 / units)` when the side's
/// five counters have reached the chart's judgement units, else 0.
///
/// The chart units include ordinary hold tails and the individually timed switch segments.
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
        assert!(super::skill_tenths(60, 15_000, 605, 605, 551, 16) > 0);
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
            p.apply(
                Grade::Just,
                4,
                crate::NoteDuration::Brief,
                JudgementKind::Hit,
                0,
                1.0,
            );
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
        p.apply(
            Grade::Miss,
            0,
            crate::NoteDuration::Long,
            JudgementKind::Head,
            0,
            1.0,
        );
        // tick miss: no gauge, one +0x14 event
        p.apply(
            Grade::Miss,
            0,
            crate::NoteDuration::Long,
            JudgementKind::Tick,
            0,
            1.0,
        );
        // tail miss: no gauge, one +0x14 event
        p.apply(
            Grade::Miss,
            0,
            crate::NoteDuration::Long,
            JudgementKind::Tail,
            0,
            1.0,
        );
        // switch-long head miss is a normal miss for the gauge
        p.apply(
            Grade::Miss,
            0,
            crate::NoteDuration::Brief,
            JudgementKind::Head,
            0,
            1.0,
        );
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

    #[test]
    fn hard_life_uses_the_authored_deltas_and_clamps() {
        let mut p = PlayerState::default();
        assert_eq!(
            p.life,
            Life {
                current: 1300,
                max: 1300
            }
        );
        p.apply(
            Grade::Just,
            4,
            crate::NoteDuration::Brief,
            JudgementKind::Hit,
            0,
            1.0,
        );
        assert_eq!(p.life.current, 1300, "a JUST at full life clamps");
        p.apply(
            Grade::Great,
            3,
            crate::NoteDuration::Brief,
            JudgementKind::Hit,
            0,
            1.0,
        );
        p.apply(
            Grade::Good,
            2,
            crate::NoteDuration::Brief,
            JudgementKind::Hit,
            0,
            1.0,
        );
        assert_eq!(
            p.life.current, 1280,
            "GOOD costs 2.0 with the 1.0 multiplier"
        );
        p.apply(
            Grade::Miss,
            0,
            crate::NoteDuration::Brief,
            JudgementKind::Hit,
            0,
            1.0,
        );
        assert_eq!(p.life.current, 1230, "MISS costs 5.0");
        assert_eq!(p.life.display(), 123);
        for _ in 0..40 {
            p.apply(
                Grade::Miss,
                0,
                crate::NoteDuration::Brief,
                JudgementKind::Hit,
                0,
                1.0,
            );
        }
        assert_eq!(p.life.current, 0);
        assert!(p.life.danger());
        assert!(p.life.low());
    }

    #[test]
    fn hard_life_damage_covers_long_bodies_but_the_reflec_gauge_still_skips_them() {
        let mut p = PlayerState::default();
        p.apply(
            Grade::Miss,
            0,
            crate::NoteDuration::Long,
            JudgementKind::Tick,
            0,
            1.0,
        );
        assert_eq!(p.gauge, 0, "the Just Reflec gauge ignores hold ticks");
        assert_eq!(p.life.current, 1250, "HP takes the miss");
    }

    #[test]
    fn danger_and_red_digits_follow_the_arcade_thresholds() {
        let life = |current| Life { current, max: 1300 };
        assert!(!life(391).danger());
        assert!(life(390).danger());
        assert!(life(0).danger());
        assert!(!life(434).low());
        assert!(life(433).low());
        assert_eq!(life(955).display(), 96);
        assert_eq!(life(950).display(), 95);
        assert!(
            (Life {
                current: 150,
                max: 1300
            }
            .fraction()
                - 150.0 / 1300.0)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn the_gauge_rule_defaults_to_standard_and_is_not_a_difficulty_property() {
        assert_eq!(GaugeMode::default(), GaugeMode::Standard);
        assert!(!GaugeMode::default().is_hard());
        assert_eq!(GaugeMode::Hard.as_str(), "hard");
    }

    #[test]
    fn bonus_points_are_not_scaled_by_the_note_multiplier() {
        let mut p = PlayerState::default();
        p.apply(
            Grade::Just,
            4,
            crate::NoteDuration::Brief,
            JudgementKind::Hit,
            0,
            1.25,
        );
        assert_eq!(p.score, 8, "7.5 rounds to 8");
        p.bonus_score += 10;
        p.refresh_score();
        assert_eq!(p.score, 18, "7.5 + unscaled Just Reflec bonus 10");
        p.bonus_score += 50;
        p.refresh_score();
        assert_eq!(p.score, 68, "7.5 + unscaled end bonus 50");
        assert_eq!(p.score_target(), 68);
    }
}
