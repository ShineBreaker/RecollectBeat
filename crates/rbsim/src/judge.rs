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

/// Default judgement area, in percent of the arcade rectangle.
pub const JUDGE_AREA_DEFAULT_PERCENT: u16 = 100;
/// Smallest accepted judgement area, in percent of the arcade rectangle.
pub const JUDGE_AREA_MIN_PERCENT: u16 = 50;
/// Largest accepted judgement area, in percent of the arcade rectangle.
pub const JUDGE_AREA_MAX_PERCENT: u16 = 150;

/// Scale of the touch judgement rectangle, in percent of the arcade size.
///
/// **Product extension.** The arcade rectangle is a fixed per-kind measurement with no player
/// setting for "where a touch counts". This simulator exposes one uniform factor that scales the
/// half width and the half height of every rectangle together (one factor, no per-axis split) and
/// leaves the timing windows untouched.
///
/// Only the half extents scale. The `976` gate and the `108` band constant inside the rectangle
/// formulas keep their measured values: they say where the judgement band starts, not how large
/// the object's own receipt area is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JudgeArea(u16);

impl Default for JudgeArea {
    fn default() -> JudgeArea {
        JudgeArea(JUDGE_AREA_DEFAULT_PERCENT)
    }
}

impl JudgeArea {
    /// Percent -> scale, checked instead of clamped: an out-of-range value must fail at the
    /// playback option boundary (`rbviewer_core::Options::validate`) rather than silently play
    /// with an area the caller did not ask for.
    pub fn from_percent(percent: u16) -> Result<JudgeArea, String> {
        if (JUDGE_AREA_MIN_PERCENT..=JUDGE_AREA_MAX_PERCENT).contains(&percent) {
            Ok(JudgeArea(percent))
        } else {
            Err(format!(
                "judge area must be in {JUDGE_AREA_MIN_PERCENT}..={JUDGE_AREA_MAX_PERCENT} percent"
            ))
        }
    }

    pub const fn percent(self) -> u16 {
        self.0
    }

    /// Scale a half extent, rounding half away from zero. Half extents are always positive.
    fn scale_half(self, half: i32) -> i32 {
        let scaled = i64::from(half) * i64::from(self.0);
        ((scaled + 50) / 100) as i32
    }
}

/// An inclusive axis-aligned pixel rectangle: the region a touch is judged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x0: i32,
    pub x1: i32,
    pub y0: i32,
    pub y1: i32,
}

impl Rect {
    pub fn contains(self, x: i32, y: i32) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.y0..=self.y1).contains(&y)
    }
}

/// The object's judgement rectangle at `(x, y)` with the given area scale.
///
/// The rectangle is centred on the object's *current integer pixel position*. For bottom objects
/// the vertical range is clamped to the judge line band: top edge `line_y - 108 - half_h`, bottom
/// edge mirrored around the object's y, so the window grows downwards as the object passes the
/// line. An object whose y is above 976 is not hittable at all and yields `None`.
///
/// The original game only ever touch-judges objects of the lower half, so the single-sided rules
/// above are an arcade measurement. Dual play (player_side 2) needs the same window on the upper
/// half, whose objects fly *towards* their judgement line; that variant mirrors every vertical
/// constant of the lower half through the screen centre — a product extension, not an arcade fact.
/// Its band can be empty (the object has not entered the band, which the high HI-SPEED levels make
/// reachable); that also yields `None`, so "no rectangle" and the arcade's "empty range" answer
/// agree.
///
/// `area` is the product extension described on [`JudgeArea`]; [`JudgeArea::default`] reproduces
/// the arcade rectangle exactly.
#[allow(clippy::too_many_arguments)]
pub fn judge_rect(
    kind: Kind,
    top: bool,
    t190: i32,
    isset: u8,
    x: i32,
    y: i32,
    line_y: i32,
    area: JudgeArea,
) -> Option<Rect> {
    let half_w = area.scale_half(half_width_with_width(kind, t190, isset));
    let half_h = area.scale_half(half_height(kind));
    let (y0, y1) = if top {
        (y - half_h, y + half_h)
    } else {
        // The line below the screen centre uses the measured lower-half window; the upper half
        // (dual play only) uses its exact vertical mirror through the screen centre
        // `(LINE_1P + LINE_2P) / 2`: the earliest-hittable y 976 mirrors to 326, and the band
        // opens towards the flight direction.
        let lower_half = line_y > (crate::geometry::LINE_1P + crate::geometry::LINE_2P) / 2;
        if lower_half {
            if y < MIN_BOTTOM_HIT_Y {
                return None;
            }
            let upper = line_y - 108 - half_h;
            (upper, 2 * y - upper)
        } else {
            let mirrored_gate =
                crate::geometry::LINE_1P + crate::geometry::LINE_2P - MIN_BOTTOM_HIT_Y;
            if y > mirrored_gate {
                return None;
            }
            let lower_edge = line_y + 108 + half_h;
            (2 * y - lower_edge, lower_edge)
        }
    };
    if y0 > y1 {
        return None;
    }
    Some(Rect {
        x0: x - half_w,
        x1: x + half_w,
        y0,
        y1,
    })
}

/// One fixed touch-judgement zone of a screen half: the judgement rectangle of an ordinary tap
/// standing on its arrival point. Product extension, see [`judge_zones`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JudgeZone {
    /// Screen half the zone lies in (`RuntimeNote::route_side`): 0 upper, 1 lower.
    pub route_side: usize,
    /// A TOP object's zone stands on a judgement ring (the auxiliary line); otherwise it is a
    /// lane's zone on the judgement line.
    pub top: bool,
    pub rect: Rect,
}

/// `(slot, is TOP)` of every arrival point of one screen half: the seven lanes (slots 9..=15)
/// and the judgement rings the difficulty shows. Slots 25 and 26 are the outer rings
/// (x = 128 / 640), 27 the centre one (x = 384).
fn arrival_slots(difficulty: rbchart::Difficulty) -> impl Iterator<Item = (i32, bool)> {
    let ring_slots: &'static [i32] = if difficulty > rbchart::Difficulty::Medium {
        &[25, 26, 27]
    } else {
        &[25, 26]
    };
    (9..=15)
        .map(|slot| (slot, false))
        .chain(ring_slots.iter().copied().map(|slot| (slot, true)))
}

/// The touch-judgement zones of the screen halves: seven lane zones on the judgement line and
/// the TOP zones on the judgement rings of every half whose `[upper, lower]` entry in
/// `local_halves` is true.
///
/// The rings follow the difficulty the way the drawn rings do (`0x10150260`: the two outer ones,
/// plus the centre one above difficulty index 1, ledger K214): BASIC and MEDIUM get two TOP
/// zones, HARD, SPECIAL and WHITE HARD three.
///
/// **Product extension.** The arcade judges a touch against the rectangle around the object's
/// *current* pixel position, so "where a touch counts" moves with every object. These zones pin
/// that rectangle where the player aims: each is [`judge_rect`] for an ordinary tap standing on
/// its arrival point (`Geo::slot_point`), with the same `area` the judgement uses. A lane zone is
/// exact for a tap on its arrival step; until then only its edge away from the line has moved. A
/// TOP zone is the tap's own box, which travels with the object until it lands on the ring.
///
/// The zones describe ordinary taps only. [`judge_outlines`] adds the rectangles long notes and
/// slides are judged in; the chart width flag only widens a tap's rectangle past its zone.
///
/// Lanes are 96 px apart and a zone is wider than that, so neighbouring lane zones overlap: a
/// press there is inside both rectangles, and one press still judges one object.
pub fn judge_zones(
    geo: crate::geometry::Geo,
    area: JudgeArea,
    local_halves: [bool; 2],
    difficulty: rbchart::Difficulty,
) -> Vec<JudgeZone> {
    let mut zones = Vec::with_capacity(20);
    for side in [0, 1] {
        if !local_halves[side] {
            continue;
        }
        // `-1` is the plain-object marker; a slide remaps the outer lanes by 64 px.
        for (slot, top) in arrival_slots(difficulty) {
            let (x, y) = geo.slot_point(slot, side, -1);
            if let Some(rect) = judge_rect(Kind::Tap, top, -1, 0, x, y, y, area) {
                zones.push(JudgeZone {
                    route_side: side,
                    top,
                    rect,
                });
            }
        }
    }
    zones
}

/// The object shape a dashed judgement outline belongs to. Product extension, see
/// [`judge_outlines`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutlineShape {
    /// A long note, ordinary or switch.
    Long,
    /// A slide.
    Slide,
}

/// One dashed outline: the judgement rectangle of a long note or a slide standing on its
/// arrival point, on one screen half. Product extension, see [`judge_outlines`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JudgeOutline {
    /// Screen half the outline lies in (`RuntimeNote::route_side`): 0 upper, 1 lower.
    pub route_side: usize,
    /// The outline stands on a judgement ring (a TOP long note) instead of the judgement line.
    pub top: bool,
    pub shape: OutlineShape,
    pub rect: Rect,
}

/// The rectangles long notes and slides are judged in, on the screen halves whose `[upper,
/// lower]` entry in `local_halves` is true: a long note on every lane and every ring of
/// [`judge_zones`], and the five slide shapes of the loader's lane remap (`runtime::loader`).
/// Slides land on lanes 1/3/5 only: position 0 and 6 give the wide slide on lane 1 and 5, every
/// other position the narrow one, which also arrives 64 px beside the lane centre.
///
/// **Product extension.** The zones show where a touch counts for an ordinary tap; these are the
/// same [`judge_rect`] call for the other two shapes, standing on the same arrival points with
/// the same `area`. A slide is judged exactly like a tap, in its own rectangle on its arrival
/// step. A long note reaches its arrival point one step after its head is due and pins there
/// (K62, K106): the outline is the head's rectangle from that step on and the body's for the
/// whole hold. Pressed earlier, the head's edge away from the line is higher.
///
/// The chart width flag selects the rectangle by itself (120 or 180 px half width, whichever
/// shape carries it); that variant is not drawn.
pub fn judge_outlines(
    geo: crate::geometry::Geo,
    area: JudgeArea,
    local_halves: [bool; 2],
    difficulty: rbchart::Difficulty,
) -> Vec<JudgeOutline> {
    let mut outlines = Vec::with_capacity(32);
    for side in [0, 1] {
        if !local_halves[side] {
            continue;
        }
        // `-1` is the plain-object marker: long notes are never remapped.
        for (slot, top) in arrival_slots(difficulty) {
            let (x, y) = geo.slot_point(slot, side, -1);
            if let Some(rect) = judge_rect(Kind::Long, top, -1, 0, x, y, y, area) {
                outlines.push(JudgeOutline {
                    route_side: side,
                    top,
                    shape: OutlineShape::Long,
                    rect,
                });
            }
        }
        // (lane, remap marker) after `loader`: position 0 → (1, 0), 1|2 → (1, 1), 3 → (3, 1),
        // 4|5 → (5, 1), 6 → (5, 0).
        for (lane, marker) in [(1, 0), (1, 1), (3, 1), (5, 0), (5, 1)] {
            let (x, y) = geo.slot_point(9 + lane, side, marker);
            if let Some(rect) = judge_rect(Kind::Slide, false, marker, 0, x, y, y, area) {
                outlines.push(JudgeOutline {
                    route_side: side,
                    top: false,
                    shape: OutlineShape::Slide,
                    rect,
                });
            }
        }
    }
    outlines
}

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

/// Is the point inside the object's judgement rectangle, including the chart width flag?
///
/// Uses the arcade rectangle (`JudgeArea::default()`). Callers that carry a player setting use
/// [`point_in_rect_with_area`].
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
    point_in_rect_with_area(
        kind,
        top,
        t190,
        isset,
        x,
        y,
        tap_x,
        tap_y,
        line_y,
        JudgeArea::default(),
    )
}

/// Is the point inside the object's judgement rectangle at `area`?
#[allow(clippy::too_many_arguments)]
pub fn point_in_rect_with_area(
    kind: Kind,
    top: bool,
    t190: i32,
    isset: u8,
    x: i32,
    y: i32,
    tap_x: i32,
    tap_y: i32,
    line_y: i32,
    area: JudgeArea,
) -> bool {
    judge_rect(kind, top, t190, isset, x, y, line_y, area)
        .is_some_and(|rect| rect.contains(tap_x, tap_y))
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

    /// The pre-refactor point test, kept verbatim. The default scale must agree with it
    /// everywhere, so the reference must not be `point_in_rect` (which now delegates to
    /// `judge_rect` and would pass by construction).
    #[allow(clippy::too_many_arguments)]
    fn arcade_point_in_rect(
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
        let lower_half = line_y > (crate::geometry::LINE_1P + crate::geometry::LINE_2P) / 2;
        if lower_half {
            if y < MIN_BOTTOM_HIT_Y {
                return false;
            }
            let upper = line_y - 108 - half_h;
            let lower = 2 * y - upper;
            (upper..=lower).contains(&tap_y)
        } else {
            let mirrored_gate =
                crate::geometry::LINE_1P + crate::geometry::LINE_2P - MIN_BOTTOM_HIT_Y;
            if y > mirrored_gate {
                return false;
            }
            let lower_edge = line_y + 108 + half_h;
            let upper_edge = 2 * y - lower_edge;
            (upper_edge..=lower_edge).contains(&tap_y)
        }
    }

    /// A contiguous window plus the three integers around each rectangle edge, so the sweep
    /// covers interior, exterior and both sides of every boundary.
    fn sweep_axis(base: i32, radius: i32, edges: [i32; 2]) -> Vec<i32> {
        let mut values: Vec<i32> = (base - radius..=base + radius).collect();
        for edge in edges {
            for delta in -1..=1 {
                values.push(edge + delta);
            }
        }
        values.sort_unstable();
        values.dedup();
        values
    }

    #[test]
    fn default_area_matches_the_arcade_point_test_on_a_full_grid() {
        // Product extension (`JudgeArea`): at the default scale the rectangle must accept
        // exactly the points the arcade predicate accepted, including the empty mirrored band.
        let positions = [(192, 1101), (384, 204), (640, 976)];
        let line_ys = [1098, 204, 26];
        let mut compared = 0usize;
        for kind in [Kind::Tap, Kind::Long, Kind::Slide, Kind::SwitchLong] {
            for top in [false, true] {
                for t190 in [-1, 0, 1] {
                    for isset in [0u8, 1, 2] {
                        for line_y in line_ys {
                            for (x, y) in positions {
                                let rect = judge_rect(
                                    kind,
                                    top,
                                    t190,
                                    isset,
                                    x,
                                    y,
                                    line_y,
                                    JudgeArea::default(),
                                );
                                let (x_edges, y_edges) =
                                    rect.map_or(([x, x], [y, y]), |r| ([r.x0, r.x1], [r.y0, r.y1]));
                                let xs = sweep_axis(x, 200, x_edges);
                                let ys = sweep_axis(y, 120, y_edges);
                                for &tap_x in &xs {
                                    for &tap_y in &ys {
                                        let expected = arcade_point_in_rect(
                                            kind, top, t190, isset, x, y, tap_x, tap_y, line_y,
                                        );
                                        assert_eq!(
                                            rect.is_some_and(|r| r.contains(tap_x, tap_y)),
                                            expected,
                                            "{kind:?} top={top} t190={t190} isset={isset} \
                                             line={line_y} obj=({x},{y}) tap=({tap_x},{tap_y})"
                                        );
                                        compared += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(
            compared > 10_000_000,
            "the sweep must compare a dense grid, compared {compared} points"
        );
    }

    #[test]
    fn area_scales_half_extents_but_not_the_gate_or_the_band_constant() {
        let rect = |percent: u16, y: i32| {
            judge_rect(
                Kind::Tap,
                false,
                -1,
                0,
                192,
                y,
                1098,
                JudgeArea::from_percent(percent).expect("valid percent"),
            )
        };
        // Tap: half width 130, half height 97. 50 % rounds 48.5 to 49 and 150 % 145.5 to 146;
        // the 108 band constant and the 976 gate are not scaled.
        let band = |half_h: i32| (1098 - 108 - half_h, 1101);
        for (percent, half_w, half_h) in [(50, 65, 49), (100, 130, 97), (150, 195, 146)] {
            let (y0, y) = band(half_h);
            let expected = Rect {
                x0: 192 - half_w,
                x1: 192 + half_w,
                y0,
                y1: 2 * y - y0,
            };
            assert_eq!(rect(percent, 1101), Some(expected), "area {percent} %");
        }
        assert!(rect(150, MIN_BOTTOM_HIT_Y).is_some());
        assert_eq!(rect(150, MIN_BOTTOM_HIT_Y - 1), None);
        assert_eq!(rect(50, MIN_BOTTOM_HIT_Y - 1), None);

        // The chart width flag (120 / 180 px half widths) takes the same factor.
        let wide = |percent: u16, isset: u8| {
            judge_rect(
                Kind::Tap,
                true,
                -1,
                isset,
                500,
                500,
                1098,
                JudgeArea::from_percent(percent).expect("valid percent"),
            )
            .expect("top rect")
        };
        assert_eq!(wide(50, 1).x1 - wide(50, 1).x0, 2 * 60);
        assert_eq!(wide(150, 2).x1 - wide(150, 2).x0, 2 * 270);
        assert_eq!(wide(100, 1).x1 - wide(100, 1).x0, 2 * 120);
        // Long notes keep their longer half extents (144 / 108), scaled the same way.
        let long = judge_rect(
            Kind::Long,
            true,
            -1,
            0,
            500,
            500,
            1098,
            JudgeArea::from_percent(50).expect("valid percent"),
        )
        .expect("top rect");
        assert_eq!((long.x1 - long.x0, long.y1 - long.y0), (2 * 72, 2 * 54));
    }

    #[test]
    fn judge_area_rejects_out_of_range_percentages() {
        for percent in [
            JUDGE_AREA_MIN_PERCENT,
            JUDGE_AREA_DEFAULT_PERCENT,
            JUDGE_AREA_MAX_PERCENT,
        ] {
            assert_eq!(
                JudgeArea::from_percent(percent).expect("valid").percent(),
                percent
            );
        }
        for percent in [
            0,
            JUDGE_AREA_MIN_PERCENT - 1,
            JUDGE_AREA_MAX_PERCENT + 1,
            u16::MAX,
        ] {
            assert!(
                JudgeArea::from_percent(percent).is_err(),
                "{percent} % accepted"
            );
        }
        assert_eq!(JudgeArea::default().percent(), JUDGE_AREA_DEFAULT_PERCENT);
    }

    #[test]
    fn high_hi_speed_can_make_the_mirrored_band_empty() {
        // x2.0 is raw level 10: the upper judge line recedes to 204 - 894 = -690, so the mirrored
        // band's lower edge is -690 + 108 + half_h (< 0). An object at y = 300 is above the
        // mirrored gate (326) but has not entered the band: the interval is empty.
        for percent in [50, 100, 150] {
            let area = JudgeArea::from_percent(percent).expect("valid percent");
            assert_eq!(
                judge_rect(Kind::Tap, false, -1, 0, 384, 300, -690, area),
                None,
                "empty mirrored band at {percent} %"
            );
            for tap_y in [0, 100, 300, 500, 1026] {
                assert!(!point_in_rect_with_area(
                    Kind::Tap,
                    false,
                    -1,
                    0,
                    384,
                    300,
                    384,
                    tap_y,
                    -690,
                    area
                ));
            }
        }
        // Inside the band the rectangle exists again (y = -600 lies between -715 and -485).
        assert!(judge_rect(
            Kind::Tap,
            false,
            -1,
            0,
            384,
            -600,
            -690,
            JudgeArea::default()
        )
        .is_some());
        // The 326 mirrored gate itself is unscaled: at the arcade line the band is wide enough,
        // so only the gate can reject y = 327.
        assert!(
            judge_rect(Kind::Tap, false, -1, 0, 384, 326, 204, JudgeArea::default()).is_some(),
            "y = 326 is on the mirrored gate"
        );
        assert_eq!(
            judge_rect(Kind::Tap, false, -1, 0, 384, 327, 204, JudgeArea::default()),
            None
        );
    }

    fn centre(zone: &JudgeZone) -> (i32, i32) {
        (
            (zone.rect.x0 + zone.rect.x1) / 2,
            (zone.rect.y0 + zone.rect.y1) / 2,
        )
    }

    /// The zone standing on x = 384 of screen half `side`.
    fn lane_zone(zones: &[JudgeZone], side: usize) -> Rect {
        zones
            .iter()
            .find(|zone| zone.route_side == side && !zone.top && centre(zone).0 == 384)
            .expect("a lane zone on x = 384")
            .rect
    }

    #[test]
    fn judge_zones_stand_on_every_lane_and_ring_of_the_local_halves() {
        // Product extension: solo play has the lower half only. Side 1 mirrors the lane table
        // (slots 9..=15 read right to left); the TOP slots 25/26/27 are x = 128/640/384
        // before that mirror.
        use rbchart::Difficulty;
        let solo = |difficulty| {
            judge_zones(
                crate::geometry::Geo::arcade(),
                JudgeArea::default(),
                [false, true],
                difficulty,
            )
        };
        let ring_centres = |zones: &[JudgeZone]| {
            zones
                .iter()
                .filter(|zone| zone.top)
                .map(centre)
                .collect::<Vec<_>>()
        };
        let zones = solo(Difficulty::Hard);
        assert_eq!(
            zones
                .iter()
                .filter(|zone| !zone.top)
                .map(centre)
                .collect::<Vec<_>>(),
            [
                (672, 1098),
                (576, 1098),
                (480, 1098),
                (384, 1098),
                (288, 1098),
                (192, 1098),
                (96, 1098)
            ]
        );
        assert_eq!(ring_centres(&zones), [(640, 871), (128, 871), (384, 871)]);
        // An ordinary tap on its arrival point: 130 px either side, 108 + 97 above and below
        // the judgement line; a TOP tap is judged in its own box around the ring.
        assert_eq!(
            zones[0].rect,
            Rect {
                x0: 542,
                x1: 802,
                y0: 893,
                y1: 1303
            }
        );
        assert_eq!(
            zones[7].rect,
            Rect {
                x0: 510,
                x1: 770,
                y0: 774,
                y1: 968
            }
        );

        // The rings follow the difficulty (`0x10150260`): the two outer ones only up to
        // MEDIUM, the centre one from HARD on. The seven lane zones never change.
        for (difficulty, rings) in [
            (Difficulty::Basic, 2),
            (Difficulty::Medium, 2),
            (Difficulty::Hard, 3),
            (Difficulty::Special, 3),
            (Difficulty::WhiteHard, 3),
        ] {
            let zones = solo(difficulty);
            assert_eq!(zones.len(), 7 + rings, "{difficulty:?}");
            let mut centres = ring_centres(&zones);
            centres.sort_unstable();
            let mut expected = vec![(128, 871), (640, 871)];
            if rings == 3 {
                expected.push((384, 871));
            }
            expected.sort_unstable();
            assert_eq!(centres, expected, "{difficulty:?}");
        }
    }

    #[test]
    fn judge_zones_follow_the_area_scale_and_the_hi_speed_lines() {
        // Product extension: dual play has both halves, twenty zones in all.
        let both = |geo, area| judge_zones(geo, area, [true, true], rbchart::Difficulty::Hard);
        assert_eq!(
            both(crate::geometry::Geo::arcade(), JudgeArea::default()).len(),
            20
        );
        assert_eq!(
            judge_zones(
                crate::geometry::Geo::arcade(),
                JudgeArea::default(),
                [true, true],
                rbchart::Difficulty::Basic
            )
            .len(),
            18,
            "BASIC has no centre ring on either half"
        );

        // 50 %: half width 65, half height 49. The upper half is the lower one mirrored.
        let zones = both(
            crate::geometry::Geo::arcade(),
            JudgeArea::from_percent(50).expect("valid percent"),
        );
        assert_eq!(
            lane_zone(&zones, 1),
            Rect {
                x0: 319,
                x1: 449,
                y0: 941,
                y1: 1255
            }
        );
        assert_eq!(
            lane_zone(&zones, 0),
            Rect {
                x0: 319,
                x1: 449,
                y0: 47,
                y1: 361
            }
        );

        // 150 %: half width 195, half height 146.
        let zones = both(
            crate::geometry::Geo::arcade(),
            JudgeArea::from_percent(150).expect("valid percent"),
        );
        assert_eq!(
            lane_zone(&zones, 1),
            Rect {
                x0: 189,
                x1: 579,
                y0: 844,
                y1: 1352
            }
        );
        assert_eq!(
            lane_zone(&zones, 0),
            Rect {
                x0: 189,
                x1: 579,
                y0: -50,
                y1: 458
            }
        );

        // x2.0 (raw level 10): the upper judgement line recedes by 894 px and its ring by as
        // much; the lower half does not move.
        let zones = both(crate::geometry::Geo::new(2.0), JudgeArea::default());
        assert_eq!(zones.len(), 20, "a zone never empties at any HI-SPEED");
        assert_eq!(
            lane_zone(&zones, 0),
            Rect {
                x0: 254,
                x1: 514,
                y0: -895,
                y1: -485
            }
        );
        assert_eq!(
            lane_zone(&zones, 1),
            Rect {
                x0: 254,
                x1: 514,
                y0: 893,
                y1: 1303
            }
        );
        let upper_ring = zones
            .iter()
            .find(|zone| zone.route_side == 0 && zone.top && centre(zone).0 == 384)
            .expect("the upper centre ring");
        assert_eq!(centre(upper_ring), (384, 431 - 894));
    }

    fn outlines_at(
        percent: u16,
        local_halves: [bool; 2],
        difficulty: rbchart::Difficulty,
    ) -> Vec<JudgeOutline> {
        judge_outlines(
            crate::geometry::Geo::arcade(),
            JudgeArea::from_percent(percent).expect("valid percent"),
            local_halves,
            difficulty,
        )
    }

    /// The outline of `shape` standing on x = 384.
    fn centre_outline(outlines: &[JudgeOutline], shape: OutlineShape, top: bool) -> Rect {
        outlines
            .iter()
            .find(|outline| {
                outline.shape == shape
                    && outline.top == top
                    && (outline.rect.x0 + outline.rect.x1) / 2 == 384
            })
            .unwrap_or_else(|| panic!("no {shape:?} outline on x = 384 (top = {top})"))
            .rect
    }

    #[test]
    fn judge_outlines_cover_lanes_rings_and_the_slide_shapes() {
        // Product extension: a long note on every lane and ring of the zones, plus the five
        // slide shapes of the loader's lane remap. Side 1 mirrors the lane table, so lane 1
        // (slot 10) is on the right at x = 576 / 640 and lane 5 (slot 14) on the left.
        let outlines = outlines_at(100, [false, true], rbchart::Difficulty::Hard);
        assert_eq!(
            outlines
                .iter()
                .filter(|outline| outline.shape == OutlineShape::Long)
                .count(),
            7 + 3
        );
        assert!(outlines.iter().all(|outline| outline.route_side == 1));
        assert!(outlines
            .iter()
            .filter(|outline| outline.shape == OutlineShape::Slide)
            .all(|outline| !outline.top));
        // A long note on the line: 144 px either side, 108 + 108 above and below it. On a ring
        // it is judged in its own 144 x 108 box.
        assert_eq!(
            centre_outline(&outlines, OutlineShape::Long, false),
            Rect {
                x0: 240,
                x1: 528,
                y0: 882,
                y1: 1314
            }
        );
        assert_eq!(
            centre_outline(&outlines, OutlineShape::Long, true),
            Rect {
                x0: 240,
                x1: 528,
                y0: 763,
                y1: 979
            }
        );
        // Slides are as tall as a tap; the remap marker picks the width and shifts the arrival
        // point: narrow (half width 120) on x = 128 / 640, wide (180) on x = 192 / 576.
        let mut slides: Vec<_> = outlines
            .iter()
            .filter(|outline| outline.shape == OutlineShape::Slide)
            .map(|outline| {
                (
                    outline.rect.x0,
                    outline.rect.x1,
                    outline.rect.y0,
                    outline.rect.y1,
                )
            })
            .collect();
        slides.sort_unstable();
        assert_eq!(
            slides,
            [
                (8, 248, 893, 1303),
                (12, 372, 893, 1303),
                (264, 504, 893, 1303),
                (396, 756, 893, 1303),
                (520, 760, 893, 1303)
            ]
        );

        // BASIC has no centre ring, so no outline for a TOP long note there either.
        let outlines = outlines_at(100, [false, true], rbchart::Difficulty::Basic);
        assert_eq!(
            outlines.len(),
            7 + 2 + 5,
            "BASIC: seven lanes, two rings, five slides"
        );
        assert!(outlines
            .iter()
            .filter(|outline| outline.top)
            .all(|outline| (outline.rect.x0 + outline.rect.x1) / 2 != 384));
        assert_eq!(
            outlines_at(100, [true, true], rbchart::Difficulty::Hard).len(),
            2 * (7 + 3 + 5),
            "dual play has both halves"
        );
    }

    #[test]
    fn judge_outlines_follow_the_area_scale() {
        // The scale widens the half width and the half height of these rectangles like every
        // other one: a long note 144 / 108 px, the narrow centre slide 120 / 97 px.
        for (percent, long, slide) in [
            (
                50,
                Rect {
                    x0: 312,
                    x1: 456,
                    y0: 936,
                    y1: 1260,
                },
                Rect {
                    x0: 324,
                    x1: 444,
                    y0: 941,
                    y1: 1255,
                },
            ),
            (
                100,
                Rect {
                    x0: 240,
                    x1: 528,
                    y0: 882,
                    y1: 1314,
                },
                Rect {
                    x0: 264,
                    x1: 504,
                    y0: 893,
                    y1: 1303,
                },
            ),
            (
                150,
                Rect {
                    x0: 168,
                    x1: 600,
                    y0: 828,
                    y1: 1368,
                },
                Rect {
                    x0: 204,
                    x1: 564,
                    y0: 844,
                    y1: 1352,
                },
            ),
        ] {
            let outlines = outlines_at(percent, [false, true], rbchart::Difficulty::Hard);
            assert_eq!(
                centre_outline(&outlines, OutlineShape::Long, false),
                long,
                "{percent} %"
            );
            assert_eq!(
                centre_outline(&outlines, OutlineShape::Slide, false),
                slide,
                "{percent} %"
            );
        }
    }
}
