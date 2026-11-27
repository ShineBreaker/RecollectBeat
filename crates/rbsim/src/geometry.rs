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

/// Where a source object enters the field: the pixel of its entry lane on the opposing line,
/// inset 72 px.
///
/// The horizontal position is the entry lane's `xslot` in the *unmirrored* frame (screen half 0),
/// including the slide remap correction: an entry lane 1 with a slide marker of 1 gives x = 128
/// instead of 192. Verified against every source object of the two captures: 226/226 in the 60 Hz
/// run and 476/476 in the uncapped run (the latter contains chains, random lanes, slides and top
/// objects).
pub fn entry_point(lane: i32, route_side: usize, t190: i32) -> (i32, i32) {
    Geo::arcade().entry_point(lane, route_side, t190)
}

/// Judgement line of a screen side.
pub fn judge_line(route_side: usize) -> i32 {
    Geo::arcade().judge_line(route_side)
}

/// Vertical pixel of a slot on the arcade geometry (`speed = 1`).
pub fn yslot(slot: i32, side: usize) -> i32 {
    Geo::arcade().yslot(slot, side)
}

/// Pixel point of a slot on the arcade geometry.
pub fn slot_point(slot: i32, side: usize, t190: i32) -> (i32, i32) {
    Geo::arcade().slot_point(slot, side, t190)
}

/// HI-SPEED geometry: the flight *distance* scaled by the speed factor `k` while the local
/// half's line system keeps its arcade pixels.
///
/// This is a viewer/product extension, not an arcade behaviour: speed = 1 is the only geometry
/// the original game uses and the only one the capture verification covers. The model, following
/// the original game's behaviour of pushing the opponent's judgement line back as the flight
/// speed rises:
///
/// * The local half never moves — the lower judgement line, its auxiliary line, the borders and
///   the border slots keep their arcade pixels at every factor, so the line spacing the player
///   reads while playing is constant. The horizontal geometry (lane width, sway x, side walls)
///   plus the judgement rectangle sizes are fixed likewise.
/// * The opponent half recedes as one rigid assembly by `shift = round(822 * (k - 1))` px
///   (already fully off-screen at k = 2): judgement line, auxiliary line and target slots move
///   together, so the spacing *within* each half is constant at every factor.
/// * Objects still enter 72 px inside the opposing judgement line, so the local objects' runway
///   becomes exactly `822 * k` px while the flight time in steps is unchanged — visual speed k×.
///   Opponent objects keep their fixed arcade entry line and gain the same runway because their
///   target line receded. Top objects share their side's entry line and therefore gain a longer
///   runway than their own speed ratio at speed 1: they fly somewhat faster than k× their
///   arcade speed (the same is true of border-slot objects). That asymmetry is a documented
///   consequence of the model, not an arcade fact.
/// * The interpolated sway slots are progress markers on the way to the judgement line, so they
///   scale with the runway: a sway point at `d` px from the line at speed 1 sits at `d * k` px.
/// * The MISS pass lines move with their judgement line and their 106 px margin scales by k,
///   so a miss happens on the same step after the arrival at every factor.
/// * A reflected object enters where its source object was hit — a fixed in-field point — so
///   its runway cannot stretch; it keeps its speed-1 flight distance. That is a known
///   limitation of the model, not an arcade fact (the original game has no hi-speed).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geo {
    speed: f64,
}

impl Geo {
    /// Geometry for a HI-SPEED factor in `1.0..=4.0`. Panics on any other value, like the slot
    /// tables panic on an unknown slot.
    pub fn new(speed: f32) -> Geo {
        let speed = f64::from(speed);
        assert!(
            speed.is_finite() && (1.0..=4.0).contains(&speed),
            "hi-speed {speed} is not in 1.0..=4.0"
        );
        Geo { speed }
    }

    /// The arcade geometry (`speed = 1`), the only one the original game uses.
    pub fn arcade() -> Geo {
        Geo::new(1.0)
    }

    pub fn speed(&self) -> f32 {
        self.speed as f32
    }

    /// The rigid recede of the opponent half: `round(822 * (k - 1))` px upwards.
    fn shift(&self) -> i32 {
        (f64::from(LINE_1P - LINE_2P - ENTRY_INSET) * (self.speed - 1.0)).round() as i32
    }

    /// Judgement line of a screen side. The local line keeps its arcade pixel at every speed;
    /// the opposing line recedes with the factor.
    pub fn judge_line(&self, route_side: usize) -> i32 {
        if route_side == 1 {
            LINE_1P
        } else {
            LINE_2P - self.shift()
        }
    }

    /// Auxiliary line of a screen side (the line the top objects arrive on). Moves with its
    /// judgement line.
    pub fn aux_line(&self, route_side: usize) -> i32 {
        if route_side == 1 {
            AUX_1P
        } else {
            AUX_2P - self.shift()
        }
    }

    /// Entry line of a screen side: 72 px inside the opposing judgement line. The local objects
    /// therefore enter `72 + shift` px above their speed-1 entry line, which is exactly what
    /// stretches their runway to `822 * k` px; the opponent objects keep the arcade entry line
    /// and gain the same runway because their target line receded.
    pub fn entry_line(&self, route_side: usize) -> i32 {
        if route_side == 1 {
            self.judge_line(0) + ENTRY_INSET
        } else {
            self.judge_line(1) - ENTRY_INSET
        }
    }

    /// The y beyond which an unhit object of a screen side has passed its judgement line far
    /// enough to be missed. The arcade margin is 106 px past the line (`y + 36 > border + 18`,
    /// ledger K52); the margin scales by k so a miss happens on the same step after the arrival
    /// at every factor.
    pub fn pass_line(&self, route_side: usize) -> i32 {
        let margin = (106.0 * self.speed).round() as i32;
        if route_side == 1 {
            LINE_1P + margin
        } else {
            self.judge_line(0) - margin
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
    ///
    /// Lane, top and border slots are target slots: they sit on the fixed local lines for side 1
    /// and on the receding opponent lines for side 0, except the border slots `0x1c..=0x22`,
    /// which are pinned to the (fixed) physical borders. The interpolated slots are *not*
    /// clamped to the borders: at speed > 1 their scaled positions legitimately leave the
    /// screen, which is exactly what the faster flight needs. (At speed 1 the interpolation
    /// never exceeds [311, 991] anyway, so dropping the clamp is bit-identical for the arcade
    /// geometry.)
    pub fn yslot(&self, slot: i32, side: usize) -> i32 {
        if (9..=15).contains(&slot) {
            self.judge_line(side)
        } else if (0x19..=0x1b).contains(&slot) {
            self.aux_line(side)
        } else if (0x1c..=0x22).contains(&slot) {
            if side == 0 {
                BORDER_BOTTOM
            } else {
                BORDER_TOP
            }
        } else {
            let idx = if slot < 9 { slot } else { slot - 0x10 };
            let coeff = Y_COEF
                .get(idx as usize)
                .unwrap_or_else(|| panic!("slot {slot} has no vertical position"));
            // ftol: truncation toward zero, as in the game. The multiply order keeps the
            // speed = 1 case bit-identical to the original `651 + coeff * 894` chain: first the
            // arcade's truncated offset, then the scaling of the distance from the side's own
            // judgement line (`447 + off` is that distance at speed 1, since the interpolation
            // is centred on 651 = (LINE_1P + LINE_2P) / 2).
            let off = (coeff * f64::from(LINE_1P - LINE_2P)) as i32;
            let base = (LINE_1P - LINE_2P) / 2 + off;
            let scaled = (f64::from(base) * self.speed).round() as i32;
            if side == 0 {
                self.judge_line(0) + scaled
            } else {
                LINE_1P - scaled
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
        assert_eq!(entry_point(1, 1, -1), (192, ENTRY_FROM_TOP));
        assert_eq!(entry_point(5, 0, -1), (576, ENTRY_FROM_BOTTOM));
        assert_eq!(entry_point(1, 1, 1), (128, ENTRY_FROM_TOP));
        assert_eq!(entry_point(5, 1, 1), (640, ENTRY_FROM_TOP));
        assert_eq!(entry_point(3, 0, 1), (384, ENTRY_FROM_BOTTOM));
    }

    #[test]
    fn bottom_lanes_are_96_apart_and_mirrored() {
        assert_eq!(xslot(9, 0, -1), 96);
        assert_eq!(xslot(15, 0, -1), 672);
        assert_eq!(xslot(9, 1, -1), 672);
        assert_eq!(xslot(15, 1, -1), 96);
        assert_eq!(yslot(9, 0), LINE_2P);
        assert_eq!(yslot(9, 1), LINE_1P);
    }

    #[test]
    fn top_slots_use_the_measured_x() {
        assert_eq!(xslot(25, 0, -1), 128);
        assert_eq!(xslot(26, 0, -1), 640);
        assert_eq!(xslot(27, 0, -1), 384);
        assert_eq!(xslot(27, 1, -1), 384);
        assert_eq!(yslot(25, 1), AUX_1P);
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
    }

    #[test]
    fn hi_speed_recedes_the_opponent_half_and_scales_the_runway() {
        let geo = Geo::new(2.0);
        // The local half never moves: judgement line, auxiliary line and the border slots keep
        // their arcade pixels, so the spacing the player reads is constant.
        assert_eq!(geo.judge_line(1), LINE_1P);
        assert_eq!(geo.yslot(9, 1), LINE_1P);
        assert_eq!(geo.yslot(25, 1), AUX_1P);
        assert_eq!(geo.yslot(0x1c, 1), BORDER_TOP);
        assert_eq!(geo.yslot(0x1c, 0), BORDER_BOTTOM);
        // The opponent half recedes rigidly by 822 * (k - 1) = 822: judgement and auxiliary
        // lines move together, keeping their within-half spacing at the arcade 227.
        assert_eq!(geo.judge_line(0), 204 - 822);
        assert_eq!(geo.aux_line(0), 431 - 822);
        assert_eq!(geo.yslot(9, 0), 204 - 822);
        assert_eq!(geo.yslot(25, 0), 431 - 822);
        assert_eq!(geo.judge_line(0) - geo.aux_line(0), -(AUX_2P - LINE_2P));
        // The entry line is the opposing judgement line inset 72 px, so the local entry drops
        // with the recede: -618 + 72 = -546. The opponent entry stays on the fixed local line.
        assert_eq!(geo.entry_point(1, 1, -1), (192, -546));
        assert_eq!(geo.entry_point(5, 0, -1), (576, 1026));
        assert_eq!(geo.entry_line(1), -546);
        assert_eq!(geo.entry_line(0), 1026);
        // Every bottom runway is k times the arcade 822: local 1098 - (-546) = 1644, opponent
        // -618 - 1026 in magnitude is the same 1644.
        assert_eq!(LINE_1P - geo.entry_line(1), 2 * 822);
        assert_eq!(geo.entry_line(0) - geo.judge_line(0), 2 * 822);
        // Interpolated sway slots are progress markers and scale their distance from the own
        // judgement line: y1(3,0) = 740 is 536 above LINE_2P, so k = 2 puts it 1072 away from
        // the receded opponent line.
        assert_eq!(geo.yslot(3, 0), (204 - 822) + 2 * 536);
        assert_eq!(geo.yslot(3, 1), LINE_1P - 2 * 536);
        // The pass line keeps its 106 px margin scaled by k past the judgement line.
        assert_eq!(geo.pass_line(1), LINE_1P + 212);
        assert_eq!(geo.pass_line(0), (204 - 822) - 212);
        assert!(geo.passed(1, LINE_1P + 213));
        assert!(!geo.passed(1, LINE_1P + 212));
        assert!(geo.passed(0, (204 - 822) - 213));
        // The x geometry never moves.
        assert_eq!(geo.slot_point(9, 0, -1).0, xslot(9, 0, -1));
    }

    #[test]
    fn hi_speed_is_bit_identical_at_speed_1() {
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
}
