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
//! Not implemented (not needed by the products' data and not established): the request
//! top-position options 1/2/3 (`request+0x430`); the shipped game's runs used option 0.

use crate::geometry::Geo;
mod contract;
pub use contract::{BpmPoint, RuntimeNote};
mod loader;

/// Convert chart milliseconds to logic steps using the arcade loader's truncation rule.
///
/// The cast to `i32` truncates toward zero, matching the game's `cvttsd2si` conversion for both
/// positive chart times and negative offsets between switch points.
pub fn frames_from_millis(ms: i64) -> i32 {
    (ms as f64 * 60.0 / 1000.0) as i32
}

/// Number of periodic hold ticks for a body with this many logic frames.
///
/// The first tick is due 15 frames after the head and later ticks are spaced by 10 frames. The
/// final 15 frames are reserved for the tail event, so a body shorter than 30 frames has no tick.
pub(crate) fn hold_tick_count(body_frames: i32) -> i32 {
    let mut count = 0;
    while body_frames + hold_tick_c0(count) > 14 {
        count += 1;
    }
    count
}

/// C0 value at which the periodic hold tick with this zero-based index is due.
pub(crate) fn hold_tick_c0(tick_index: i32) -> i32 {
    -15 - 10 * tick_index
}

/// C0 value at which a held ordinary long note records its tail.
pub(crate) fn tail_keep_c0(body_frames: i32) -> i32 {
    -(body_frames + 1)
}

/// C0 value at which an unheld ordinary long note records its missed tail.
pub(crate) fn tail_miss_c0(body_frames: i32) -> i32 {
    -(body_frames + 6)
}

/// The loaded chart: per-note runtime records plus the play-time constants.
#[derive(Debug, Clone)]
pub struct Runtime {
    notes: Vec<RuntimeNote>,
    seed: u32,
    player_side: u8,
    bpm: Vec<BpmPoint>,
    geo: Geo,
}

impl Runtime {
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

    /// HI-SPEED geometry the chart was loaded with (`Geo::arcade()` for `build`).
    pub fn geo(&self) -> Geo {
        self.geo
    }

    /// BPM at a logic step (the game looks the current BPM up by frame counter; ledger K44/K45
    /// source-object waiting uses `3600 / bpm`).
    pub fn bpm_at(&self, frame: i32) -> f64 {
        let mut value = self.bpm[0].bpm;
        for point in &self.bpm[1..] {
            if point.frame <= frame {
                value = point.bpm;
            } else {
                break;
            }
        }
        value
    }

    /// Base object count of one chart side, which selects the gauge increment tier
    /// (ledger K64: the tier is chosen by the base object count of the side).
    pub fn base_object_count(&self, player_side: u8) -> usize {
        self.notes
            .iter()
            .filter(|n| n.chart_side_index() == usize::from(player_side))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::{frames_from_millis, hold_tick_c0, hold_tick_count, tail_keep_c0, tail_miss_c0};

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
}
