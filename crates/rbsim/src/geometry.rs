//! Screen geometry and the slot -> pixel tables (`FUN_100a53c0`, `FUN_100a4b90`,
//! `FUN_100a4b70`), with the top-slot x values corrected to the measured ones (ledger K46).
//!
//! The game addresses two "sides" in these tables: 0 is the upper half of the screen, 1 the
//! lower half. For every object that is not the local player's, `route_side` is 0; the local
//! player's objects use side 1 and arrive on the lower judgement line. This is *not* the chart's
//! `side` field: which chart half is local depends on the play request (`player_side`).

/// Logical screen size of the play area.
pub const SCREEN_W: i32 = 768;
pub const SCREEN_H: i32 = 1360;
/// Top and bottom border lines.
pub const BORDER_TOP: i32 = 80;
pub const BORDER_BOTTOM: i32 = 1222;
/// Judgement lines.
pub const LINE_2P: i32 = 204;
pub const LINE_1P: i32 = 1098;
/// Auxiliary lines (the top objects arrive here).
pub const AUX_2P: i32 = 431;
pub const AUX_1P: i32 = 871;
/// Inset of a spawn point from the border / the opposing line.
pub const BORDER_INSET: i32 = 36;
pub const ENTRY_INSET: i32 = 72;
/// Where a bottom object spawns when it comes from the upper line and vice versa:
/// the opposing judgement line shifted 72 px into the field.
pub const ENTRY_FROM_TOP: i32 = LINE_2P + ENTRY_INSET; // 276, local objects enter here
pub const ENTRY_FROM_BOTTOM: i32 = LINE_1P - ENTRY_INSET; // 1026, opponent objects enter here
/// Distance from a bottom object's entry line to its judgement line at arcade speed.
pub const RUNWAY_LENGTH: i32 = LINE_1P - LINE_2P - ENTRY_INSET;

/// `FUN_100a4b70`: -64 iff the slide remap marker is 1.
fn b70(t190: i32) -> i32 {
    if t190 == 1 {
        -64
    } else {
        0
    }
}

/// `FUN_100a53c0`: horizontal pixel of a slot (before the side mirror).
///
/// Slots 25/26/27 are the top object lanes. The disassembly of this function contains 128/72/640,
/// but the measured positions of 56 top objects of a real song are 128/640/384 for slots
/// 25/26/27 (ledger K46), so the measured table is used.
pub fn xslot(slot: i32, side: usize, t190: i32) -> i32 {
    let x = match slot {
        s if s < 9 => BORDER_INSET,
        s if (0x10..0x19).contains(&s) => SCREEN_W - BORDER_INSET,
        9 | 0x1c => 0x60 + b70(t190),
        10 | 0x1d => 0xc0 + b70(t190),
        11 | 0x1e => 0x120 + b70(t190),
        12 | 0x1f => 0x180,
        13 | 0x20 => 0x1e0 - b70(t190),
        14 | 0x21 => 0x240 - b70(t190),
        15 | 0x22 => 0x2a0 - b70(t190),
        0x19 => 128,
        0x1a => 640,
        0x1b => 384,
        _ => panic!("slot {slot} has no pixel position"),
    };
    let x = if side == 1 { SCREEN_W - x } else { x };
    x.clamp(0, SCREEN_W)
}

/// Vertical coefficients of the interpolated slots 0..=8 / 16..=24.
const Y_COEF: [f64; 9] = [0.38, 0.3, 0.2, 0.1, 0.0, -0.1, -0.2, -0.3, -0.38];

/// The original HI-SPEED option is an integer level `s` in `0..=20`: the UI shows
/// `x(1.0 + 0.1*s)`, i.e. `x1.0..x3.0`. `FUN_100a4a60` converts it into the pixel offsets
/// `e48/e4c/e50`; `0x10297120` is the f32 0.1 promoted to double, so the multiplications use
/// that slightly larger value rather than an exact decimal 0.1.
pub const HI_SPEED_MIN_LEVEL: i32 = 0;
pub const HI_SPEED_MAX_LEVEL: i32 = 20;
const TENTH: f64 = 0.1_f32 as f64;

/// `FUN_100a2da0`: pixel x -> bottom lane slot 9..=15. `mirror` is true for side 1.
pub fn lane_slot_from_x(x: i32, mirror: bool) -> i32 {
    let x = if mirror { SCREEN_W - x } else { x };
    for k in 0..7 {
        if (x as f64) < (k as f64 + 1.5) * 96.0 {
            return 9 + k;
        }
    }
    9
}

/// HI-SPEED geometry from the original option model.
///
/// `level` is the raw option value `s` in `0..=20`; the UI displays `x(1.0 + 0.1*s)`. The
/// original `FUN_100a4a60` turns it into three integers:
///
/// * `e48 = trunc(124 * (s * 0.1))` — how far the lower border moves down;
/// * `e4c = trunc(894 * (s * 0.1))` — how far the upper half's lines move up;
/// * `e50 = min(14*s, 140)` — the entry-guide inset (not part of the note lines).
///
/// The semantic y slots (`FUN_100a4b90`, verified in the running process) are:
///
/// | slot | meaning | y |
/// |---|---|---|
/// | 0 | lower border | `1222 + e48` |
/// | 1 | upper border | `80 - e4c` |
/// | 2 | lower entry | `1026` |
/// | 3 | upper entry | `276 - e4c` |
/// | 4 | local judgement line | `1098` |
/// | 5 | opponent judgement line | `204 - e4c` |
/// | 6 | local auxiliary line | `871` |
/// | 7 | opponent auxiliary line | `431 - e4c` |
///
/// The interpolated slots use the original float order: `d = 1098 - (204 - e4c)` converted to
/// f32, multiplied by a double coefficient, stored back as f32, truncated and added to the
/// integer midpoint `(1098 + (204 - e4c)) / 2`. At `s = 0` this is bit-identical to the arcade
/// table (`K46`); at higher levels it is the arcade's own geometry, not a linear extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geo {
    level: i32,
}

impl Geo {
    /// Geometry for a displayed HI-SPEED factor in `1.0..=3.0`. The factor is snapped to the
    /// arcade's 0.1 grid; panics outside the range, like the slot tables panic on unknown slots.
    pub fn new(speed: f32) -> Geo {
        assert!(
            speed.is_finite() && (1.0..=3.0).contains(&speed),
            "hi-speed {speed} is not in 1.0..=3.0"
        );
        let level = ((f64::from(speed) - 1.0) * 10.0).round();
        assert!(
            (level - (f64::from(speed) - 1.0) * 10.0).abs() < 1e-4,
            "hi-speed {speed} is not on the arcade 0.1 grid"
        );
        Geo {
            level: level as i32,
        }
    }

    /// Geometry from the original raw option value `s` in `0..=20`.
    pub fn from_level(level: i32) -> Geo {
        assert!(
            (HI_SPEED_MIN_LEVEL..=HI_SPEED_MAX_LEVEL).contains(&level),
            "hi-speed level {level} is not in 0..=20"
        );
        Geo { level }
    }

    /// The arcade geometry (`s = 0`, displayed as x1.0).
    pub fn arcade() -> Geo {
        Geo { level: 0 }
    }

    pub fn level(&self) -> i32 {
        self.level
    }

    /// Displayed multiplier: `1.0 + 0.1*s`.
    pub fn speed(&self) -> f32 {
        1.0 + 0.1 * self.level as f32
    }

    /// `e48`: lower-border offset, `trunc(124 * (s * 0.1))`.
    pub fn e48(&self) -> i32 {
        (124.0 * (f64::from(self.level) * TENTH)) as i32
    }

    /// `e4c`: upper-half recession, `trunc(894 * (s * 0.1))`.
    pub fn e4c(&self) -> i32 {
        (894.0 * (f64::from(self.level) * TENTH)) as i32
    }

    /// `e50`: entry-guide inset, `min(14*s, 140)`.
    pub fn e50(&self) -> i32 {
        (self.level * 140 / 10).min(140)
    }

    /// Distance from a bottom object's entry line to its judgement line.
    pub fn runway_length(&self) -> f64 {
        f64::from(RUNWAY_LENGTH + self.e4c())
    }

    /// Judgement line of a screen side. The local line keeps its arcade pixel; the opposing
    /// line recedes by `e4c`.
    pub fn judge_line(&self, route_side: usize) -> i32 {
        if route_side == 1 {
            LINE_1P
        } else {
            LINE_2P - self.e4c()
        }
    }

    /// Auxiliary line of a screen side (the line the top objects arrive on).
    pub fn aux_line(&self, route_side: usize) -> i32 {
        if route_side == 1 {
            AUX_1P
        } else {
            AUX_2P - self.e4c()
        }
    }

    /// Entry line of a screen side: the semantic entry slots 2/3.
    pub fn entry_line(&self, route_side: usize) -> i32 {
        if route_side == 1 {
            LINE_2P - self.e4c() + ENTRY_INSET
        } else {
            LINE_1P - ENTRY_INSET
        }
    }

    /// The border the border-slot objects use, including the original border offsets.
    pub fn border_line(&self, route_side: usize) -> i32 {
        if route_side == 0 {
            BORDER_BOTTOM + self.e48()
        } else {
            BORDER_TOP - self.e4c()
        }
    }

    /// The y beyond which an unhit object of a screen side has passed far enough to be missed.
    /// The original test is `y + 36 > border + 18` (ledger K52), so the pass line follows the
    /// moving border: `1204 + e48` below and `98 - e4c` above.
    pub fn pass_line(&self, route_side: usize) -> i32 {
        if route_side == 1 {
            BORDER_BOTTOM + self.e48() - 18
        } else {
            BORDER_TOP - self.e4c() + 18
        }
    }

    /// Whether an unhit object of a screen side has passed far enough to be missed.
    pub fn passed(&self, route_side: usize, y: i32) -> bool {
        if route_side == 1 {
            y > self.pass_line(1)
        } else {
            y < self.pass_line(0)
        }
    }

    /// Vertical pixel of a slot (after the side flip).
    pub fn yslot(&self, slot: i32, side: usize) -> i32 {
        if (9..=15).contains(&slot) {
            self.judge_line(side)
        } else if (0x19..=0x1b).contains(&slot) {
            self.aux_line(side)
        } else if (0x1c..=0x22).contains(&slot) {
            self.border_line(side)
        } else {
            let idx = if slot < 9 { slot } else { slot - 0x10 };
            let coeff = Y_COEF
                .get(idx as usize)
                .unwrap_or_else(|| panic!("slot {slot} has no vertical position"));
            // FUN_100a53c0: d is converted to f32, multiplied by a double coefficient, stored
            // back as f32, then truncated; the midpoint is an integer average of the two
            // judgement lines.
            let low = self.judge_line(1);
            let high = self.judge_line(0);
            let d = (low - high) as f32;
            let off = (coeff * f64::from(d)) as f32 as i32;
            let base = (low + high) / 2;
            if side == 0 {
                base + off
            } else {
                base - off
            }
        }
    }

    /// Pixel point of a slot.
    pub fn slot_point(&self, slot: i32, side: usize, t190: i32) -> (i32, i32) {
        (xslot(slot, side, t190), self.yslot(slot, side))
    }

    /// Where a source object enters the field: the pixel of its entry lane on the opposing
    /// judgement line, inset 72 px. At speed 1 this is the arcade entry point for every object.
    /// Because the opposing line recedes with the factor, the local objects' entry line drops
    /// by the shift, stretching the runway to `822 * k` px in the same unchanged flight time —
    /// that recede *is* the speed-up mechanism of the model.
    ///
    /// The horizontal position is the entry lane's `xslot` in the *unmirrored* frame (screen
    /// half 0), including the slide remap correction: an entry lane 1 with a slide marker of 1
    /// gives x = 128 instead of 192. Verified against every source object of the two captures:
    /// 226/226 in the 60 Hz run and 476/476 in the uncapped run.
    pub fn entry_point(&self, lane: i32, route_side: usize, t190: i32) -> (i32, i32) {
        (xslot(9 + lane, 0, t190), self.entry_line(route_side))
    }
}

/// The four inner border lines the exit point is computed against.
pub const X_LEFT: i32 = BORDER_INSET;
pub const X_RIGHT: i32 = SCREEN_W - BORDER_INSET;
pub const Y_TOP: i32 = BORDER_TOP + BORDER_INSET; // 116
pub const Y_BOTTOM: i32 = BORDER_BOTTOM - BORDER_INSET; // 1186

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_lanes_use_the_slide_correction_unmirrored() {
        let geo = Geo::arcade();
        assert_eq!(geo.entry_point(1, 1, -1), (192, ENTRY_FROM_TOP));
        assert_eq!(geo.entry_point(5, 0, -1), (576, ENTRY_FROM_BOTTOM));
        assert_eq!(geo.entry_point(1, 1, 1), (128, ENTRY_FROM_TOP));
        assert_eq!(geo.entry_point(5, 1, 1), (640, ENTRY_FROM_TOP));
        assert_eq!(geo.entry_point(3, 0, 1), (384, ENTRY_FROM_BOTTOM));
    }

    #[test]
    fn bottom_lanes_are_96_apart_and_mirrored() {
        let geo = Geo::arcade();
        assert_eq!(xslot(9, 0, -1), 96);
        assert_eq!(xslot(15, 0, -1), 672);
        assert_eq!(xslot(9, 1, -1), 672);
        assert_eq!(xslot(15, 1, -1), 96);
        assert_eq!(geo.yslot(9, 0), LINE_2P);
        assert_eq!(geo.yslot(9, 1), LINE_1P);
    }

    #[test]
    fn top_slots_use_the_measured_x() {
        let geo = Geo::arcade();
        assert_eq!(xslot(25, 0, -1), 128);
        assert_eq!(xslot(26, 0, -1), 640);
        assert_eq!(xslot(27, 0, -1), 384);
        assert_eq!(xslot(27, 1, -1), 384);
        assert_eq!(geo.yslot(25, 1), AUX_1P);
    }

    #[test]
    fn slide_remap_shifts_outer_lanes() {
        assert_eq!(xslot(9, 0, 1), 96 - 64);
        assert_eq!(xslot(13, 0, 1), 480 + 64);
        assert_eq!(xslot(11, 0, 0), 288);
    }

    #[test]
    fn arcade_geo_matches_the_original_constants() {
        let geo = Geo::arcade();
        assert_eq!(geo.level(), 0);
        assert_eq!(geo.speed(), 1.0);
        assert_eq!((geo.e48(), geo.e4c(), geo.e50()), (0, 0, 0));
        assert_eq!(RUNWAY_LENGTH, 822);
        assert_eq!(geo.runway_length(), f64::from(RUNWAY_LENGTH));
        assert_eq!(geo.judge_line(0), LINE_2P);
        assert_eq!(geo.judge_line(1), LINE_1P);
        assert_eq!(geo.yslot(9, 0), LINE_2P);
        assert_eq!(geo.yslot(9, 1), LINE_1P);
        assert_eq!(geo.yslot(25, 1), AUX_1P);
        assert_eq!(geo.yslot(25, 0), AUX_2P);
        assert_eq!(geo.entry_point(1, 1, -1), (192, ENTRY_FROM_TOP));
        assert_eq!(geo.entry_point(5, 0, -1), (576, ENTRY_FROM_BOTTOM));
        // Interpolated sway slots keep the original truncated offsets at speed 1.
        assert_eq!(geo.yslot(3, 0), 651 + (0.1 * 894.0) as i32);
        assert_eq!(geo.yslot(3, 1), 651 - (0.1 * 894.0) as i32);
        assert_eq!(geo.yslot(0x1c, 0), BORDER_BOTTOM);
        assert_eq!(geo.yslot(0x1c, 1), BORDER_TOP);
        assert_eq!(geo.border_line(0), BORDER_BOTTOM);
        assert_eq!(geo.border_line(1), BORDER_TOP);
    }

    #[test]
    fn hi_speed_level_two_matches_the_original_offsets() {
        // The UI value is x1.2; the raw option level is 2. These offsets come from
        // FUN_100a4a60 with the f32 0.1 constant promoted to double.
        let geo = Geo::from_level(2);
        assert_eq!(geo.speed(), 1.2);
        assert_eq!((geo.e48(), geo.e4c(), geo.e50()), (24, 178, 28));
        assert_eq!(geo.runway_length(), f64::from(822 + 178));
        assert_eq!(geo.judge_line(1), LINE_1P);
        assert_eq!(geo.judge_line(0), LINE_2P - 178);
        assert_eq!(geo.yslot(9, 1), LINE_1P);
        assert_eq!(geo.yslot(25, 1), AUX_1P);
        assert_eq!(geo.aux_line(0), AUX_2P - 178);
        assert_eq!(geo.yslot(9, 0), LINE_2P - 178);
        assert_eq!(geo.yslot(25, 0), AUX_2P - 178);
        assert_eq!(geo.judge_line(0) - geo.aux_line(0), -(AUX_2P - LINE_2P));
        // Entry slots 2/3: the lower entry stays at 1026, the upper entry recedes with e4c.
        assert_eq!(geo.entry_point(1, 1, -1), (192, 276 - 178));
        assert_eq!(geo.entry_point(5, 0, -1), (576, 1026));
        assert_eq!(geo.entry_line(1), 276 - 178);
        assert_eq!(geo.entry_line(0), 1026);
        assert_eq!(LINE_1P - geo.entry_line(1), 822 + 178);
        assert_eq!(geo.entry_line(0) - geo.judge_line(0), 822 + 178);
        // Interpolated slots: d = 1098 - (204 - 178) = 1072, midpoint = 562.
        // slot 3 uses 0.1: trunc(0.1 * 1072) = 107.
        assert_eq!(geo.yslot(3, 0), 562 + 107);
        assert_eq!(geo.yslot(3, 1), 562 - 107);
        // slot 0 uses 0.38: trunc(0.38 * 1072) = 407.
        assert_eq!(geo.yslot(0, 0), 562 + 407);
        assert_eq!(geo.yslot(0, 1), 562 - 407);
        // The borders move with e48/e4c, and the pass line follows the border.
        assert_eq!(geo.yslot(0x1c, 0), BORDER_BOTTOM + 24);
        assert_eq!(geo.yslot(0x1c, 1), BORDER_TOP - 178);
        assert_eq!(geo.border_line(0), BORDER_BOTTOM + 24);
        assert_eq!(geo.border_line(1), BORDER_TOP - 178);
        assert_eq!(geo.pass_line(1), BORDER_BOTTOM + 24 - 18);
        assert_eq!(geo.pass_line(0), BORDER_TOP - 178 + 18);
        assert!(geo.passed(1, BORDER_BOTTOM + 24 - 17));
        assert!(!geo.passed(1, BORDER_BOTTOM + 24 - 18));
        assert!(geo.passed(0, BORDER_TOP - 178 + 17));
        // The x geometry never moves.
        assert_eq!(geo.slot_point(9, 0, -1).0, xslot(9, 0, -1));
    }

    #[test]
    fn hi_speed_display_values_snap_to_the_arcade_grid() {
        assert_eq!(Geo::new(1.0).level(), 0);
        assert_eq!(Geo::new(1.2).level(), 2);
        assert_eq!(Geo::new(3.0).level(), 20);
        assert_eq!(Geo::new(2.0).e4c(), 894);
        assert_eq!(Geo::from_level(20).e48(), 248);
        assert_eq!(Geo::from_level(20).e4c(), 1788);
        assert_eq!(Geo::from_level(20).e50(), 140);
    }

    #[test]
    fn hi_speed_is_bit_identical_at_level_zero() {
        let geo = Geo::arcade();
        assert_eq!(geo.entry_point(1, 1, -1), (192, ENTRY_FROM_TOP));
        assert_eq!(geo.entry_point(5, 0, -1), (576, ENTRY_FROM_BOTTOM));
        assert_eq!(geo.pass_line(1), 1204);
        assert_eq!(geo.pass_line(0), 98);
        assert_eq!(geo.judge_line(0), LINE_2P);
        assert_eq!(geo.aux_line(0), AUX_2P);
    }

    #[test]
    #[should_panic(expected = "hi-speed")]
    fn hi_speed_rejects_values_outside_the_range() {
        let _ = Geo::new(0.5);
    }

    #[test]
    #[should_panic(expected = "hi-speed")]
    fn hi_speed_rejects_above_the_arcade_maximum() {
        let _ = Geo::new(3.1);
    }
}
