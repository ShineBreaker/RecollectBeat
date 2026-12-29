//! Deterministic timing-deviation statistics and calibration eligibility.
//!
//! Both the Android player and the web viewer derive their timing readouts and calibration
//! suggestions from this module, so the sample filter, the statistics and the four-state
//! eligibility rule are identical on every platform.
//!
//! A local `Hit` event carries `c0` at the judgement step. On the arrival step `c0 == 1`; the
//! deviation in logic steps is `1 - c0`, so negative values are early and positive values are
//! late. One logic step is `MS_PER_STEP` milliseconds (16.67 ms at the 60 Hz rate), which is the
//! resolution of every sample. Only Game-mode local hits are timing samples: opponent events,
//! AutoPlay, misses, long-note ticks/tails and switch points are excluded.

use std::collections::BTreeMap;

use rbsim::{EventKind, JudgementEvent};
use serde::Serialize;

use crate::playback::Mode;
use crate::LOGIC_HZ;

/// Milliseconds covered by one 60 Hz logic step.
pub const MS_PER_STEP: f64 = 1000.0 / LOGIC_HZ;

/// Inclusive range accepted for the user audio offset, in milliseconds.
pub const AUDIO_OFFSET_MIN_MS: i32 = -300;
pub const AUDIO_OFFSET_MAX_MS: i32 = 300;

/// Minimum local `Hit` samples before a calibration suggestion is offered.
pub const CALIBRATION_MIN_SAMPLES: usize = 50;

/// Measurement statistics of one play run. Contains no calibration decision; see
/// [`calibration`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimingSummary {
    pub samples: usize,
    pub min_samples: usize,
    /// Signed deviation of the newest sample in milliseconds; `None` before the first sample.
    pub last_ms: Option<f64>,
    pub mean_ms: f64,
    pub median_ms: f64,
    pub early: u32,
    pub on_time: u32,
    pub late: u32,
}

impl Default for TimingSummary {
    fn default() -> Self {
        TimingSummary {
            samples: 0,
            min_samples: CALIBRATION_MIN_SAMPLES,
            last_ms: None,
            mean_ms: 0.0,
            median_ms: 0.0,
            early: 0,
            on_time: 0,
            late: 0,
        }
    }
}

/// Incremental accumulator over the accepted timing samples.
///
/// The summary is recomputed from the deviation histogram when a sample is pushed, so
/// `summary()` is a cached read and never rescans the append-only event log.
#[derive(Debug, Clone, Default)]
pub struct TimingTracker {
    samples: usize,
    sum_steps: i64,
    sum_squared_steps: f64,
    recent_steps: [i32; 16],
    distribution: BTreeMap<i32, u32>,
    last_steps: Option<i32>,
    early: u32,
    on_time: u32,
    late: u32,
    summary: TimingSummary,
}

impl TimingTracker {
    pub fn new() -> TimingTracker {
        TimingTracker::default()
    }

    /// Feed one judgement event. Events outside the timing sample filter are ignored.
    pub fn push(&mut self, event: &JudgementEvent, mode: Mode) {
        if mode != Mode::Game || event.player != 0 || event.kind != EventKind::Hit {
            return;
        }
        let steps = 1 - event.c0;
        self.recent_steps[self.samples % self.recent_steps.len()] = steps;
        self.sum_squared_steps += f64::from(steps).powi(2);
        self.samples += 1;
        self.sum_steps += i64::from(steps);
        *self.distribution.entry(steps).or_insert(0) += 1;
        self.last_steps = Some(steps);
        match steps.signum() {
            -1 => self.early += 1,
            0 => self.on_time += 1,
            _ => self.late += 1,
        }
        self.recompute();
    }

    pub fn summary(&self) -> TimingSummary {
        self.summary.clone()
    }

    /// Unstable rate is ten times the population standard deviation in milliseconds.
    pub(crate) fn unstable_rate(&self) -> f64 {
        if self.samples == 0 {
            return 0.0;
        }
        let n = self.samples as f64;
        let variance = self.sum_squared_steps / n - (self.sum_steps as f64 / n).powi(2);
        variance.max(0.0).sqrt() * MS_PER_STEP * 10.0
    }

    pub(crate) fn recent_ms(&self) -> impl ExactSizeIterator<Item = f64> + '_ {
        let cap = self.recent_steps.len();
        (self.samples.saturating_sub(cap)..self.samples)
            .map(move |i| f64::from(self.recent_steps[i % cap]) * MS_PER_STEP)
    }

    pub fn reset(&mut self) {
        *self = TimingTracker::default();
    }

    fn recompute(&mut self) {
        if self.samples == 0 {
            self.summary = TimingSummary::default();
            return;
        }
        let ms = |steps: f64| steps * MS_PER_STEP;
        let mean_ms = ms(self.sum_steps as f64 / self.samples as f64);
        // Median in steps: for an even sample count the mean of the two middle values, which
        // can land on a half-step (8.33 ms) even though no single sample can.
        let lower_rank = (self.samples - 1) / 2;
        let upper_rank = self.samples / 2;
        let mut cumulative = 0usize;
        let mut lower = 0i32;
        let mut upper = 0i32;
        let mut found_lower = false;
        for (&steps, &count) in &self.distribution {
            cumulative += count as usize;
            if !found_lower && cumulative > lower_rank {
                lower = steps;
                found_lower = true;
            }
            if cumulative > upper_rank {
                upper = steps;
                break;
            }
        }
        let median_steps = if self.samples.is_multiple_of(2) {
            (f64::from(lower) + f64::from(upper)) / 2.0
        } else {
            f64::from(lower)
        };
        self.summary = TimingSummary {
            samples: self.samples,
            min_samples: CALIBRATION_MIN_SAMPLES,
            last_ms: self.last_steps.map(|steps| ms(f64::from(steps))),
            mean_ms,
            median_ms: ms(median_steps),
            early: self.early,
            on_time: self.on_time,
            late: self.late,
        };
    }
}

/// Equivalent summary computed directly from an event log (no incremental tracker).
pub fn summarize(events: &[JudgementEvent], mode: Mode) -> TimingSummary {
    let mut tracker = TimingTracker::new();
    for event in events {
        tracker.push(event, mode);
    }
    tracker.summary()
}

/// Calibration eligibility shared by Android and the web viewer.
///
/// Priority: no audio clock driving the run (`no_audio`), then an offset/audio change inside the
/// run (`mixed_offset`), then too few samples (`insufficient`), and only then a rounded
/// median-based suggestion (`ready`). Audio ends without an added sample never contaminates the
/// run; see the platform timing state machines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CalibrationStatus {
    Ready { delta_ms: i32 },
    Insufficient,
    NoAudio,
    MixedOffset,
}

pub fn calibration(
    summary: &TimingSummary,
    audio_driven: bool,
    contaminated: bool,
) -> CalibrationStatus {
    if !audio_driven {
        CalibrationStatus::NoAudio
    } else if contaminated {
        CalibrationStatus::MixedOffset
    } else if summary.samples < summary.min_samples {
        CalibrationStatus::Insufficient
    } else {
        CalibrationStatus::Ready {
            delta_ms: summary.median_ms.round() as i32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbsim::Grade;

    fn event(player: u8, kind: EventKind, c0: i32) -> JudgementEvent {
        JudgementEvent {
            frame: 0,
            player,
            note_index: 0,
            note_id: 0,
            kind,
            grade: Grade::Just,
            c0,
            x: 0,
            y: 0,
            impact_position: (0, 0),
        }
    }

    fn hit(c0: i32) -> JudgementEvent {
        event(0, EventKind::Hit, c0)
    }

    fn summary_of(c0s: &[i32]) -> TimingSummary {
        summarize(
            &c0s.iter().map(|&c0| hit(c0)).collect::<Vec<_>>(),
            Mode::Game,
        )
    }

    #[test]
    fn error_window_wraps_but_ur_uses_the_whole_run() {
        let mut tracker = TimingTracker::new();
        for step in -9..=9 {
            tracker.push(&hit(1 - step), Mode::Game);
        }
        tracker.push(&hit(0), Mode::Auto);
        tracker.push(&event(1, EventKind::Hit, 0), Mode::Game);
        let recent: Vec<_> = tracker
            .recent_ms()
            .map(|ms| (ms / MS_PER_STEP).round() as i32)
            .collect();
        assert_eq!(recent, (-6..=9).collect::<Vec<_>>());
        assert!((tracker.unstable_rate() - 30f64.sqrt() * MS_PER_STEP * 10.0).abs() < 1e-8);
        tracker.reset();
        assert_eq!(tracker.recent_ms().len(), 0);
        assert_eq!(tracker.unstable_rate(), 0.0);
    }

    #[test]
    fn hit_deviation_uses_one_minus_c0_in_steps_and_milliseconds() {
        for (c0, steps, ms) in [
            (1, 0, 0.0),
            (3, -2, -2.0 * MS_PER_STEP),
            (-2, 3, 3.0 * MS_PER_STEP),
        ] {
            let summary = summarize(&[hit(c0)], Mode::Game);
            assert_eq!(summary.samples, 1);
            assert_eq!(summary.early, u32::from(steps < 0));
            assert_eq!(summary.on_time, u32::from(steps == 0));
            assert_eq!(summary.late, u32::from(steps > 0));
            let expected = f64::from(steps) * MS_PER_STEP;
            assert!(
                (summary.last_ms.unwrap() - expected).abs() < 1e-9,
                "c0={c0}: {summary:?} vs {ms}"
            );
            assert!((summary.mean_ms - expected).abs() < 1e-9);
            assert!((summary.median_ms - expected).abs() < 1e-9);
        }
        assert_eq!(MS_PER_STEP, 1000.0 / 60.0);
    }

    #[test]
    fn sample_filter_keeps_only_game_mode_local_hits() {
        let kept = [hit(1), hit(3), hit(-2)];
        let rejected = [
            event(1, EventKind::Hit, 1),
            event(0, EventKind::HeadMiss, -10),
            event(0, EventKind::TickKeep, 0),
            event(0, EventKind::TickMiss, 0),
            event(0, EventKind::TailKeep, 0),
            event(0, EventKind::TailMiss, 0),
            event(0, EventKind::PointKeep, 1),
            event(0, EventKind::PointMiss, 9),
            event(0, EventKind::AutoMiss, -12),
        ];
        let mut events = kept.to_vec();
        events.extend_from_slice(&rejected);
        assert_eq!(summarize(&events, Mode::Game).samples, 3);
        for mode in [Mode::Auto, Mode::Preview] {
            assert_eq!(summarize(&events, mode).samples, 0);
            assert_eq!(summarize(&[hit(1)], mode).last_ms, None);
        }
        // Dual play keeps both chart halves in player 0.
        let dual = summarize(&[hit(1), hit(2)], Mode::Game);
        assert_eq!(dual.samples, 2);
    }

    #[test]
    fn summary_tracks_mean_median_counts_and_last_sample() {
        // c0 2, 1, -1, 1 -> steps -1, 0, 2, 0: 4 samples, mean 0.25 steps, median 0.
        let summary = summary_of(&[2, 1, -1, 1]);
        assert_eq!(summary.samples, 4);
        assert_eq!(summary.early, 1);
        assert_eq!(summary.on_time, 2);
        assert_eq!(summary.late, 1);
        assert_eq!(summary.min_samples, CALIBRATION_MIN_SAMPLES);
        assert!((summary.mean_ms - 0.25 * MS_PER_STEP).abs() < 1e-9);
        assert!(summary.median_ms.abs() < 1e-9);
        assert!(summary.last_ms.unwrap().abs() < 1e-9);

        // c0 1, 1, 0, 0 -> steps 0, 0, 1, 1: median 0.5 steps = half a step in ms.
        let even = summary_of(&[1, 1, 0, 0]);
        assert!((even.median_ms - 0.5 * MS_PER_STEP).abs() < 1e-9);
        // c0 0, 1, 0, 1, 0 -> steps 1, 0, 1, 0, 1: odd median 1 step, last 1 step.
        let odd = summary_of(&[0, 1, 0, 1, 0]);
        assert!((odd.median_ms - MS_PER_STEP).abs() < 1e-9);
        assert_eq!(odd.early, 0);
        assert_eq!(odd.on_time, 2);
        assert_eq!(odd.late, 3);
        assert!((odd.last_ms.unwrap() - MS_PER_STEP).abs() < 1e-9);

        assert_eq!(summary_of(&[]).samples, 0);
        assert_eq!(summary_of(&[]).last_ms, None);
    }

    #[test]
    fn calibration_threshold_is_fifty_samples() {
        let insufficient = summary_of(&[1; 49]);
        assert_eq!(
            calibration(&insufficient, true, false),
            CalibrationStatus::Insufficient
        );
        let ready = summary_of(&[1; 50]);
        assert_eq!(
            calibration(&ready, true, false),
            CalibrationStatus::Ready { delta_ms: 0 }
        );
    }

    #[test]
    fn calibration_priorities_follow_no_audio_then_mixed_then_insufficient() {
        let empty = TimingSummary::default();
        let enough = summary_of(&[1; 50]);
        let offset_ready = summary_of(&[2; 50]);
        // 50 hits with c0=2 -> step deviation -1 = -16.67 ms -> rounds to -17 ms.
        assert_eq!(
            calibration(&offset_ready, true, false),
            CalibrationStatus::Ready { delta_ms: -17 }
        );
        // no_audio beats contaminated and insufficient.
        assert_eq!(
            calibration(&empty, false, false),
            CalibrationStatus::NoAudio
        );
        assert_eq!(
            calibration(&offset_ready, false, true),
            CalibrationStatus::NoAudio
        );
        // contaminated beats insufficient.
        assert_eq!(
            calibration(&empty, true, true),
            CalibrationStatus::MixedOffset
        );
        assert_eq!(
            calibration(&enough, true, true),
            CalibrationStatus::MixedOffset
        );
        assert_eq!(
            calibration(&empty, true, false),
            CalibrationStatus::Insufficient
        );
    }

    #[test]
    fn calibration_serializes_as_tagged_status() {
        let json = serde_json::to_value(CalibrationStatus::Ready { delta_ms: -17 }).unwrap();
        assert_eq!(json["status"], "ready");
        assert_eq!(json["delta_ms"], -17);
        for (status, text) in [
            (CalibrationStatus::Insufficient, "insufficient"),
            (CalibrationStatus::NoAudio, "no_audio"),
            (CalibrationStatus::MixedOffset, "mixed_offset"),
        ] {
            let json = serde_json::to_value(status).unwrap();
            assert_eq!(json["status"], text);
            assert!(json.get("delta_ms").is_none());
        }
    }

    #[test]
    fn tracker_matches_summarize_and_resets() {
        let events = [hit(1), hit(3), hit(-2), hit(1)];
        let mut tracker = TimingTracker::new();
        for event in &events {
            tracker.push(event, Mode::Game);
        }
        let from_tracker = tracker.summary();
        assert_eq!(from_tracker, summarize(&events, Mode::Game));
        tracker.reset();
        assert_eq!(tracker.summary(), TimingSummary::default());
        assert_eq!(tracker.summary().samples, 0);
        assert_eq!(tracker.summary().last_ms, None);
        tracker.push(&hit(1), Mode::Auto);
        assert_eq!(tracker.summary().samples, 0);
        tracker.push(&hit(1), Mode::Game);
        assert_eq!(tracker.summary().samples, 1);
        assert_eq!(tracker.summary().last_ms, Some(0.0));
    }
}
