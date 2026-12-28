//! Judgement rules: timing windows, object grades, the touch rectangle and the timing bucket.
//!
//! Windows (ledger, read from the live process as `[9,9,5,3,-2,-5,-9,-9]` at
//! ``): a hit with `c0 = arrival - frame` is
//!
//! * JUST for -2 <= c0 <= 3,
//! * GREAT for -5 <= c0 <= 5,
//! * GOOD for any other `c0` inside the object's rectangle (the window is *not* the hit
//!   boundary; pressing far too early or late still counts GOOD while the object is in the
//!   rectangle, unless the GOOD-suppression switch is on, which it was not in the verified run),
//! * MISS only when the object is no longer hittable (it passed the line) or was never pressed.
//!
//!   Switch long notes use the B windows for their later points (JUST -3..=4).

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// Grade of a spatial hit at `c0` (``): the window only selects JUST/GREAT; anything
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

/// Timing bucket index (``): MISS goes to bucket 0, everything else to
/// `clamp(c0, -3, 3) + 4`.
pub fn bucket_for(grade: Grade, c0: i32) -> usize {
    if grade == Grade::Miss {
        0
    } else {
        (c0.clamp(-3, 3) + 4) as usize
    }
}

/// Half width of the touch rectangle (``).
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
            if kind.is_long() || kind.is_slider() {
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
    if kind.is_long() || kind.is_slider() {
        108
    } else {
        97
    }
}

/// Half extent of the compact footprint that detects a finger still on a switch release point
/// or holding through an OFF phase.
///
/// Product extension: release and OFF-phase contact checks use the largest selectable rendered
/// note (72 px sprite at the 1.10 maximum object scale, rounded up to 80 px) instead of the
/// lenient switch touch rectangle. The ON phase keeps the full rectangle so maintaining a lit
/// switch stays forgiving, and press points keep it so acquiring a switch stays forgiving,
/// while an adjacent note press no longer counts as a finger still holding the switch. A finger
/// held on the switch's own action point remains inside this footprint and still misses the
/// release.
pub const SWITCH_RELEASE_HALF_EXTENT: i32 = 40;

/// Whether a touch lies on the compact switch release point at `(x, y)`.
pub fn point_in_switch_release(x: i32, y: i32, tap_x: i32, tap_y: i32) -> bool {
    (x - tap_x).abs() <= SWITCH_RELEASE_HALF_EXTENT
        && (y - tap_y).abs() <= SWITCH_RELEASE_HALF_EXTENT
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
#[allow(
    clippy::too_many_arguments,
    reason = "Judgement bounds expose the independent geometry inputs used by the model"
)]
pub fn judge_rect(
    kind: Kind,
    position: crate::ObjectPosition,
    t190: i32,
    isset: u8,
    x: i32,
    y: i32,
    line_y: i32,
    area: JudgeArea,
) -> Option<Rect> {
    let top = position == crate::ObjectPosition::Top;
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
/// The rings follow the difficulty the way the drawn rings do (``: the two outer ones,
/// plus the centre one above difficulty index 1, ledger ): BASIC and MEDIUM get two TOP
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
            let Some((x, y)) = geo.slot_point(slot, side, -1) else {
                continue;
            };
            let position = if top {
                crate::ObjectPosition::Top
            } else {
                crate::ObjectPosition::Bottom
            };
            if let Some(rect) = judge_rect(Kind::Tap, position, -1, 0, x, y, y, area) {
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
/// the outline is the head's rectangle from that step on and the body's for the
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
            let Some((x, y)) = geo.slot_point(slot, side, -1) else {
                continue;
            };
            let position = if top {
                crate::ObjectPosition::Top
            } else {
                crate::ObjectPosition::Bottom
            };
            if let Some(rect) = judge_rect(Kind::Long, position, -1, 0, x, y, y, area) {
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
            let Some((x, y)) = geo.slot_point(9 + lane, side, marker) else {
                continue;
            };
            if let Some(rect) = judge_rect(
                Kind::Slide,
                crate::ObjectPosition::Bottom,
                marker,
                0,
                x,
                y,
                y,
                area,
            ) {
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
#[allow(
    clippy::too_many_arguments,
    reason = "The compatibility predicate keeps the model's explicit coordinate inputs"
)]
pub fn point_in_rect(
    kind: Kind,
    position: crate::ObjectPosition,
    t190: i32,
    x: i32,
    y: i32,
    tap_x: i32,
    tap_y: i32,
    line_y: i32,
) -> bool {
    point_in_rect_with_width(kind, position, t190, 0, x, y, tap_x, tap_y, line_y)
}

/// Is the point inside the object's judgement rectangle, including the chart width flag?
///
/// Uses the arcade rectangle (`JudgeArea::default`). Callers that carry a player setting use
/// [`point_in_rect_with_area`].
#[allow(
    clippy::too_many_arguments,
    reason = "The compatibility predicate keeps the model's explicit coordinate inputs"
)]
pub fn point_in_rect_with_width(
    kind: Kind,
    position: crate::ObjectPosition,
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
        position,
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
#[allow(
    clippy::too_many_arguments,
    reason = "The judgement predicate uses the model's independent geometry inputs"
)]
pub fn point_in_rect_with_area(
    kind: Kind,
    position: crate::ObjectPosition,
    t190: i32,
    isset: u8,
    x: i32,
    y: i32,
    tap_x: i32,
    tap_y: i32,
    line_y: i32,
    area: JudgeArea,
) -> bool {
    judge_rect(kind, position, t190, isset, x, y, line_y, area)
        .is_some_and(|rect| rect.contains(tap_x, tap_y))
}

// The pass-line rules (`y + 36 > bottom border + 18`, ledger : still alive at y = 1200,
// recorded as MISS at y = 1207; mirrored at the top for the upper half) live on the geometry
// as `Geo::pass_line`/`Geo::passed`, where the HI-SPEED model can scale the 106 px margin.

#[cfg(test)]
#[path = "judge/tests.rs"]
mod tests;
