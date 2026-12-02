//! Judgement rules: timing windows, object grades, the touch rectangle and the timing bucket.
//!
//! Windows (ledger K20, read from the live process as `[9,9,5,3,-2,-5,-9,-9]` at
//! `0x10a70f30`): a hit with `c0 = arrival - frame` is
//!
//! * JUST for -2 <= c0 <= 3,
//! * GREAT for -5 <= c0 <= 5,
//! * GOOD for any other `c0` inside the object's rectangle (the window is *not* the hit
//!   boundary; pressing far too early or late still counts GOOD while the object is in the
//!   rectangle, unless the GOOD-suppression switch is on, which it was not in the verified run),
//! * MISS only when the object is no longer hittable (it passed the line) or was never pressed.
//!
//! Switch long notes use the B windows for their later points (JUST -3..=4).

use rbchart::Kind;

/// Judgement grade; the numeric order is the game's (`0`..`4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Grade {
    Just = 0,
    Great = 1,
    Good = 2,
    Keep = 3,
    Miss = 4,
}

impl Grade {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Grade::Just => "JUST",
            Grade::Great => "GREAT",
            Grade::Good => "GOOD",
            Grade::Keep => "KEEP",
            Grade::Miss => "MISS",
        }
    }

    /// Score weight table `DAT_10284578`.
    pub fn score_value(self) -> i32 {
        match self {
            Grade::Just => 6,
            Grade::Great => 4,
            Grade::Good => 2,
            Grade::Keep => 1,
            Grade::Miss => 0,
        }
    }
}

/// A pair of inclusive `c0` bounds.
#[derive(Debug, Clone, Copy)]
pub struct Window {
    pub min: i32,
    pub max: i32,
}

impl Window {
    pub fn contains(self, c0: i32) -> bool {
        self.min <= c0 && c0 <= self.max
    }
}

/// The A window (normal objects, long heads, switch-long heads).
#[derive(Debug, Clone, Copy)]
pub struct Windows {
    pub just: Window,
    pub great: Window,
}

pub const WINDOWS_A: Windows = Windows {
    just: Window { min: -2, max: 3 },
    great: Window { min: -5, max: 5 },
};

/// The B window (switch long note follow-up points).
pub const WINDOWS_B: Windows = Windows {
    just: Window { min: -3, max: 4 },
    great: Window { min: -5, max: 5 },
};

/// The full timing range in which a switch-long follow-up point can be kept.
pub const SWITCH_POINT_WINDOW: Window = Window { min: -9, max: 9 };

/// C0 threshold at which an unjudged long-note head becomes a MISS.
pub const LONG_HEAD_MISS_C0: i32 = -10;

/// Grade of a spatial hit at `c0` (`FUN_1016b050`): the window only selects JUST/GREAT; anything
/// else is GOOD.
pub fn grade_for_hit(windows: Windows, c0: i32) -> Grade {
    if windows.just.contains(c0) {
        Grade::Just
    } else if windows.great.contains(c0) {
        Grade::Great
    } else {
        Grade::Good
    }
}

/// Timing bucket index (`0x1015530e`): MISS goes to bucket 0, everything else to
/// `clamp(c0, -3, 3) + 4`.
pub fn bucket_for(grade: Grade, c0: i32) -> usize {
    if grade == Grade::Miss {
        0
    } else {
        (c0.clamp(-3, 3) + 4) as usize
    }
}

/// Half width of the touch rectangle (`FUN_10159820`).
///
/// `t190` is the slide marker: 0 -> 180, 1 -> 120. Otherwise the width is
/// `round(144 * 0.9)` = 130 for normal objects and 144 for long notes (the 0.9 factor is skipped
/// for long notes, as it is for objects with the "large" flag, which this game version never
/// sets).
pub fn half_width(kind: Kind, t190: i32) -> i32 {
    match t190 {
        0 => 180,
        1 => 120,
        _ => {
            if kind.is_long() {
                144
            } else {
                130
            }
        }
    }
}

/// Half width of a wide note. Chart isset values select the two arcade bigbang sprites.
pub fn half_width_with_width(kind: Kind, t190: i32, isset: u8) -> i32 {
    match isset {
        1 => 120,
        2 => 180,
        _ => half_width(kind, t190),
    }
}

/// Half height of the touch rectangle: 97 normally, 108 for long notes.
pub fn half_height(kind: Kind) -> i32 {
    if kind.is_long() {
        108
    } else {
        97
    }
}

/// Lowest object y at which a bottom object can be hit (`0x3d0`).
pub const MIN_BOTTOM_HIT_Y: i32 = 976;

/// Is the point inside the object's judgement rectangle?
///
/// The rectangle is centred on the object's *current pixel position*. For bottom objects the
/// vertical range is clamped to the judge line band: top edge `line_y - 108 - half_h`, bottom
/// edge mirrored around the object's y, so the window grows downwards as the object passes the
/// line. An object whose y is above 976 is not hittable at all.
///
/// The original game only ever touch-judges objects of the lower half, so the single-sided
/// rules above are an arcade measurement. Dual play (player_side 2) needs the same window on
/// the upper half, whose objects fly *towards* their judgement line; that variant mirrors
/// every vertical constant of the lower half through the screen centre — a product extension,
/// not an arcade fact.
#[allow(clippy::too_many_arguments)]
pub fn point_in_rect(
    kind: Kind,
    top: bool,
    t190: i32,
    x: i32,
    y: i32,
    tap_x: i32,
    tap_y: i32,
    line_y: i32,
) -> bool {
    point_in_rect_with_width(kind, top, t190, 0, x, y, tap_x, tap_y, line_y)
}

/// Is the point inside the object's judgement rectangle, including the chart width flag.
#[allow(clippy::too_many_arguments)]
pub fn point_in_rect_with_width(
    kind: Kind,
    top: bool,
    t190: i32,
    isset: u8,
    x: i32,
    y: i32,
    tap_x: i32,
    tap_y: i32,
    line_y: i32,
) -> bool {
    let half_w = half_width_with_width(kind, t190, isset);
    let half_h = half_height(kind);
    if (tap_x - x).abs() > half_w {
        return false;
    }
    if top {
        return (tap_y - y).abs() <= half_h;
    }
    // The line below the screen centre uses the measured lower-half window; the upper half
    // (dual play only) uses its exact vertical mirror through the screen centre
    // `(LINE_1P + LINE_2P) / 2`: the earliest-hittable y 976 mirrors to 326, and the band
    // opens towards the flight direction.
    let lower_half = line_y > (crate::geometry::LINE_1P + crate::geometry::LINE_2P) / 2;
    if lower_half {
        if y < MIN_BOTTOM_HIT_Y {
            return false;
        }
        let upper = line_y - 108 - half_h;
        let lower = 2 * y - upper;
        (upper..=lower).contains(&tap_y)
    } else {
        let mirrored_gate = crate::geometry::LINE_1P + crate::geometry::LINE_2P - MIN_BOTTOM_HIT_Y;
        if y > mirrored_gate {
            return false;
        }
        let lower_edge = line_y + 108 + half_h;
        let upper_edge = 2 * y - lower_edge;
        (upper_edge..=lower_edge).contains(&tap_y)
    }
}

// The pass-line rules (`y + 36 > bottom border + 18`, ledger K52: still alive at y = 1200,
// recorded as MISS at y = 1207; mirrored at the top for the upper half) live on the geometry
// as `Geo::pass_line`/`Geo::passed`, where the HI-SPEED model can scale the 106 px margin.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_grades() {
        assert_eq!(grade_for_hit(WINDOWS_A, 3), Grade::Just);
        assert_eq!(grade_for_hit(WINDOWS_A, -2), Grade::Just);
        assert_eq!(grade_for_hit(WINDOWS_A, 4), Grade::Great);
        assert_eq!(grade_for_hit(WINDOWS_A, -5), Grade::Great);
        assert_eq!(grade_for_hit(WINDOWS_A, 6), Grade::Good);
        assert_eq!(grade_for_hit(WINDOWS_A, -6), Grade::Good);
        assert_eq!(grade_for_hit(WINDOWS_A, 16), Grade::Good);
    }

    #[test]
    fn switch_point_window_uses_the_b_great_boundary_and_good_range() {
        assert_eq!(WINDOWS_B.great.max, 5);
        assert!(SWITCH_POINT_WINDOW.contains(-9));
        assert!(SWITCH_POINT_WINDOW.contains(9));
        assert!(!SWITCH_POINT_WINDOW.contains(-10));
        assert_eq!(LONG_HEAD_MISS_C0, -10);
    }

    #[test]
    fn buckets() {
        assert_eq!(bucket_for(Grade::Miss, 0), 0);
        assert_eq!(bucket_for(Grade::Just, 0), 4);
        assert_eq!(bucket_for(Grade::Great, -2), 2);
        assert_eq!(bucket_for(Grade::Good, -12), 1);
        assert_eq!(bucket_for(Grade::Good, 16), 7);
    }

    #[test]
    fn rect_grows_downwards_and_blocks_early_objects() {
        // local tap at (192, 1101), tap at (192, 1101)
        assert!(point_in_rect(
            Kind::Tap,
            false,
            -1,
            192,
            1101,
            192,
            1101,
            1098
        ));
        assert!(point_in_rect(
            Kind::Tap,
            false,
            -1,
            192,
            1200,
            192,
            1200,
            1098
        ));
        // too early: y below 976
        assert!(!point_in_rect(
            Kind::Tap,
            false,
            -1,
            192,
            970,
            192,
            970,
            1098
        ));
        // slide wide rectangle
        assert!(point_in_rect(
            Kind::Slide,
            false,
            0,
            192,
            1101,
            192 + 179,
            1101,
            1098
        ));
        assert!(!point_in_rect(
            Kind::Slide,
            false,
            1,
            192,
            1101,
            192 + 121,
            1101,
            1098
        ));
    }

    #[test]
    fn wide_note_rectangles_follow_the_chart_width_flag() {
        assert!(point_in_rect_with_width(
            Kind::Tap,
            true,
            -1,
            1,
            500,
            500,
            500,
            500,
            1098
        ));
        assert!(!point_in_rect_with_width(
            Kind::Tap,
            true,
            -1,
            1,
            500,
            500,
            621,
            500,
            1098
        ));
        assert!(point_in_rect_with_width(
            Kind::Tap,
            true,
            -1,
            2,
            500,
            500,
            680,
            500,
            1098
        ));
        assert!(!point_in_rect_with_width(
            Kind::Tap,
            true,
            -1,
            2,
            500,
            500,
            681,
            500,
            1098
        ));
    }
}
