//! Chart load: build the per-note runtime table exactly the way the arcade loader does.
//!
//! The rules implemented here are the ones verified against real game memory in
//! `.agents/workfile/scout/random-lanes` and the ledger:
//!
//! * milliseconds are converted to logic steps with `trunc(ms * 60 / 1000)` (the game uses
//!   truncation, and clamps a start time to -150);
//! * the chart position is mapped to an internal lane/slot value (`+0x160`), with the special
//!   slide remap that also produces the `t190` marker;
//! * the per-note conflict window (`+0x154`) is computed (long notes, switch long notes, chain
//!   roots);
//! * object order is the file order; the random destination area maker picks lanes for bottom
//!   objects whose chart position is -1, the same file order drives two independent random
//!   streams (one for the lanes, one for the reflection bits and entry lanes);
//! * top objects use the fixed slot map 0 -> 25, 1 -> 27, 2 -> 26;
//! * non-root chain members inherit the root's lane;
//! * a reflected object enters at its source object's target point.
//!
//!   Not implemented (not needed by the products' data and not established): the request
//!   top-position options 1/2/3 (`request+0x430`); the shipped game's runs used option 0.

use crate::geometry::Geo;
mod contract;
pub use contract::{BpmPoint, RuntimeNote, SliderPoint, SwitchMarker};
mod loader;

#[derive(Debug, Clone, Copy)]
struct TempoSegment {
    point: BpmPoint,
    beat: f32,
}

impl TempoSegment {
    fn beat_at(self, frame: i32) -> f32 {
        // rounds the period, elapsed beats and sum to f32 separately.
        let period = 3600.0 / self.point.bpm as f32;
        let elapsed = i64::from(frame) - i64::from(self.point.frame);
        self.beat + elapsed as f32 / period
    }
}

/// Convert chart milliseconds to logic steps using the arcade loader's truncation rule.
///
/// The cast to `i32` truncates toward zero, matching the game's `cvttsd2si` conversion for both
/// positive chart times and negative offsets between switch points.
pub fn frames_from_millis(ms: i64) -> i32 {
    (ms as f64 * 60.0 / 1000.0) as i32
}

/// Length of the source object's waiting beat (,..).
/// The cabinet stores the absolute end step as a float before subtracting the start.
pub fn source_entry_steps(start_frame: i32, arrival_bpm: f64) -> f32 {
    let start = start_frame as f32;
    (start + 3600.0 / arrival_bpm as f32) - start
}

/// Number of periodic hold ticks for a body with this many logic frames.
///
/// The first tick is due 15 frames after the head and later ticks are spaced by 10 frames. The
/// final 15 frames are reserved for the tail event, so a body shorter than 30 frames has no tick.
pub(crate) fn hold_tick_count(body_frames: i32) -> i32 {
    body_frames.saturating_sub(20).max(0) / 10
}

/// C0 value at which the periodic hold tick with this zero-based index is due.
pub(crate) fn hold_tick_c0(tick_index: i32) -> i32 {
    -15 - 10 * tick_index
}

/// C0 value at which a held ordinary long note records its tail.
pub(crate) fn tail_keep_c0(body_frames: i32) -> i32 {
    -(body_frames + 1)
}

/// C0 value at which an unheld long body records its missed tail.
pub(crate) fn tail_miss_c0(body_frames: i32) -> i32 {
    -(body_frames + 6)
}

/// The loaded chart: per-note runtime records plus the play-time constants.
#[derive(Debug, Clone)]
pub struct Runtime {
    notes: Vec<RuntimeNote>,
    base_objects: [usize; 2],
    pub(crate) reflec_limits: [u32; 2],
    seed: u32,
    player_side: u8,
    note_tempos: Vec<BpmPoint>,
    field_tempos: Vec<TempoSegment>,
    geo: Geo,
    chart_length_ms: u32,
}

/// Nightcore drum voice codes emitted by [`Runtime::nightcore_beats`].
pub const NIGHTCORE_KICK: u8 = 0;
pub const NIGHTCORE_HAT: u8 = 1;
pub const NIGHTCORE_CLAP: u8 = 2;
pub const NIGHTCORE_FINISH: u8 = 3;

impl Runtime {
    /// Chart duration from the source chart (`Chart::length`), used for rate-mod scoring.
    pub fn chart_length_ms(&self) -> u32 {
        self.chart_length_ms
    }

    pub fn notes(&self) -> &[RuntimeNote] {
        &self.notes
    }

    pub fn note(&self, index: usize) -> &RuntimeNote {
        &self.notes[index]
    }

    pub fn len(&self) -> usize {
        self.notes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    /// Note indices in the order the runtime spawner consumes them. Equal start frames retain
    /// file order, which makes source scheduling deterministic across simulation and preview.
    pub fn spawn_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.notes.len()).collect();
        order.sort_by_key(|&index| (self.notes[index].start_frames, index));
        order
    }

    pub fn seed(&self) -> u32 {
        self.seed
    }

    pub fn player_side(&self) -> u8 {
        self.player_side
    }

    /// HI-SPEED geometry the chart was loaded with (`Geo::arcade` for `build`).
    pub fn geo(&self) -> Geo {
        self.geo
    }

    /// Arrival BPM queried by a note. This lookup scans all
    /// consecutive due records, independently of the field's clock cursor.
    pub fn bpm_at(&self, frame: i32) -> f64 {
        let index = self.note_tempos[1..].partition_point(|point| point.frame <= frame);
        self.note_tempos[index].bpm
    }

    /// BPM applied by the field clock on this step.
    pub fn field_bpm_at(&self, frame: i32) -> f64 {
        self.tempo_at(frame).point.bpm
    }

    fn tempo_at(&self, frame: i32) -> TempoSegment {
        let index = self.field_tempos[1..].partition_point(|segment| segment.point.frame <= frame);
        self.field_tempos[index]
    }

    /// Beat envelope used by the judgement circles.
    pub fn beat_pulse(&self, frame: i32) -> f32 {
        if frame <= 0 {
            return 1.0;
        }
        1.0 - self.tempo_at(frame).beat_at(frame).fract()
    }

    /// Outer judgement-line bands, in integer percent.
    /// The line extrapolates one step from the two clock readings. At a BPM
    /// change those readings coincide for one step.
    pub fn judge_line_glow_percent(&self, frame: i32) -> u8 {
        if frame <= 0 {
            return 100;
        }
        let current = self.tempo_at(frame).beat_at(frame);
        let previous = self.tempo_at(frame - 1).beat_at(frame - 1);
        let predicted = current + (current - previous);
        judge_line_glow_from_predicted(predicted)
    }

    /// Continuous beat position at `frame` on the field BPM timeline.
    pub fn beat_position_at(&self, frame: i32) -> f32 {
        self.tempo_at(frame).beat_at(frame)
    }

    /// Half-beat electronic drum schedule (`(chart_s, voice_code)`) for Nightcore accompaniment.
    ///
    /// Follows the chart's BPM segments up to `end_frame`, emitting the classic
    /// kick / off-beat hat / clap / off-beat hat pattern (`NIGHTCORE_*`) with a downbeat finish
    /// accent every 2 bars (8 beats).
    pub fn nightcore_beats(&self, end_frame: i32) -> Vec<(f64, u8)> {
        const MAX_BEATS: usize = 20_000;
        let end_s = f64::from(end_frame) / 60.0;
        if !end_s.is_finite() || end_s <= 0.0 || self.field_tempos.is_empty() {
            return Vec::new();
        }
        let mut beats = Vec::new();
        for (idx, seg) in self.field_tempos.iter().enumerate() {
            let bpm = seg.point.bpm;
            if !bpm.is_finite() || bpm <= 0.0 {
                continue;
            }
            let seg_start_s = f64::from(seg.point.frame) / 60.0;
            let seg_end_s = self.field_tempos.get(idx + 1).map_or(end_s, |next| {
                (f64::from(next.point.frame) / 60.0).min(end_s)
            });
            if seg_end_s <= 0.0 || seg_end_s <= seg_start_s {
                continue;
            }
            let half_beat_s = 30.0 / bpm;
            let base_step = (f64::from(seg.beat) * 2.0).round() as i64;
            let first_local = if seg_start_s < 0.0 {
                ((-seg_start_s) / half_beat_s).ceil() as i64
            } else {
                0
            };
            let mut local = first_local;
            loop {
                let t_s = seg_start_s + local as f64 * half_beat_s;
                if t_s >= seg_end_s - 1e-6 || beats.len() >= MAX_BEATS {
                    break;
                }
                if t_s >= -1e-6 {
                    let step = (base_step + local).rem_euclid(16);
                    let kind = match step % 4 {
                        0 if step == 0 => NIGHTCORE_FINISH,
                        0 => NIGHTCORE_KICK,
                        2 => NIGHTCORE_CLAP,
                        _ => NIGHTCORE_HAT,
                    };
                    beats.push((t_s.max(0.0), kind));
                }
                local += 1;
            }
            if beats.len() >= MAX_BEATS {
                break;
            }
        }
        beats
    }

    /// Base object count of one chart side, which selects the gauge increment tier
    /// (ledger : the tier is chosen by the base object count of the side).
    pub fn base_object_count(&self, player_side: u8) -> usize {
        self.base_objects
            .get(usize::from(player_side))
            .copied()
            .unwrap_or(0)
    }
}

/// : the beat envelope is formed in x87 extended precision, multiplied by the f64
/// constant at (-70.0), and converted to an integer with `_ftol2` (truncation).
/// Keeping the multiply in f64 matters at values such as 0.67142856 * 70 = 46.999999...
/// where an f32 multiply rounds up to 47 and brightens the band by one percent.
fn judge_line_glow_from_predicted(predicted: f32) -> u8 {
    let envelope = 1.0 - (predicted - predicted.trunc());
    let scaled = f64::from(envelope) * -70.0;
    (30 - scaled.trunc() as i32) as u8
}

#[cfg(test)]
mod tests {
    use super::{
        frames_from_millis, hold_tick_c0, hold_tick_count, judge_line_glow_from_predicted,
        tail_keep_c0, tail_miss_c0,
    };

    #[test]
    fn milliseconds_use_truncation_toward_zero() {
        assert_eq!(frames_from_millis(1000), 60);
        assert_eq!(frames_from_millis(999), 59);
        assert_eq!(frames_from_millis(-1), 0);
        assert_eq!(frames_from_millis(-17), -1);
    }

    #[test]
    fn hold_ticks_leave_the_tail_window_reserved() {
        assert_eq!(hold_tick_count(29), 0);
        assert_eq!(hold_tick_count(30), 1);
        assert_eq!(hold_tick_count(39), 1);
        assert_eq!(hold_tick_count(40), 2);
        assert_eq!(hold_tick_c0(0), -15);
        assert_eq!(hold_tick_c0(1), -25);
        assert_eq!(tail_keep_c0(40), -41);
        assert_eq!(tail_miss_c0(40), -46);
    }

    #[test]
    fn judge_line_glow_truncates_the_double_precision_envelope() {
        // The f32 product rounds these exact products up to the next integer. The original
        // f64 multiply keeps them below it, so the band is one percent darker.
        assert_eq!(judge_line_glow_from_predicted(0.328_571_44), 76);
        assert_eq!(judge_line_glow_from_predicted(-0.299_999_95), 120);
        // The full-beat and half-beat endpoints remain unchanged.
        assert_eq!(judge_line_glow_from_predicted(0.0), 100);
        assert_eq!(judge_line_glow_from_predicted(0.5), 65);
    }

    #[test]
    fn nightcore_beats_emit_kick_hat_clap_hat_pattern_across_bpm_changes() {
        let chart = rbchart::Chart {
            header: 1179009618,
            format_type: 20,
            startbpm: 120.0,
            length: 4000,
            numnotes: 0,
            numbpmchanges: 1,
            numgeneratednotes: 0,
            numsopoints: 0,
            notes: Vec::new(),
            bpmchanges: vec![rbchart::BpmChange {
                kind: 3,
                id: 0,
                time: 2000,
                event: 240.0,
            }],
            sopoints: Vec::new(),
        };
        let runtime = super::Runtime::build(&chart, 1, 0).expect("runtime builds");
        let beats = runtime.nightcore_beats(240);
        // At 120 BPM for 2.0s: 8 half-beats (0.00, 0.25, ..., 1.75).
        // At 240 BPM from 2.0s to 4.0s: 16 half-beats (2.00, 2.125, ..., 3.875).
        assert_eq!(beats.len(), 24);
        assert_eq!(
            beats[..8].iter().map(|&(_, k)| k).collect::<Vec<_>>(),
            vec![
                super::NIGHTCORE_FINISH,
                super::NIGHTCORE_HAT,
                super::NIGHTCORE_CLAP,
                super::NIGHTCORE_HAT,
                super::NIGHTCORE_KICK,
                super::NIGHTCORE_HAT,
                super::NIGHTCORE_CLAP,
                super::NIGHTCORE_HAT,
            ]
        );
        assert!((beats[1].0 - 0.25).abs() < 1e-9);
        assert!((beats[8].0 - 2.0).abs() < 1e-9);
        assert!((beats[9].0 - 2.125).abs() < 1e-9);
        // Step 16 (2 bars = 8 beats) restarts on NIGHTCORE_FINISH.
        assert_eq!(beats[16].1, super::NIGHTCORE_FINISH);
    }
}
