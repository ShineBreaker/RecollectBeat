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

/// `FUN_100a4b90`: vertical pixel of a slot (after the side flip).
pub fn yslot(slot: i32, side: usize) -> i32 {
    let y = if (9..=15).contains(&slot) {
        if side == 0 {
            LINE_2P
        } else {
            LINE_1P
        }
    } else if (0x19..=0x1b).contains(&slot) {
        if side == 0 {
            AUX_2P
        } else {
            AUX_1P
        }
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
        // ftol: truncation toward zero, as in the game.
        let mut off = (coeff * f64::from(LINE_1P - LINE_2P)) as i32;
        if side == 1 {
            off = -off;
        }
        (LINE_1P + LINE_2P) / 2 + off
    };
    y.clamp(BORDER_TOP, BORDER_BOTTOM)
}

/// Pixel point of a slot.
pub fn slot_point(slot: i32, side: usize, t190: i32) -> (i32, i32) {
    (xslot(slot, side, t190), yslot(slot, side))
}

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
    let y = if route_side == 1 {
        ENTRY_FROM_TOP
    } else {
        ENTRY_FROM_BOTTOM
    };
    (xslot(9 + lane, 0, t190), y)
}

/// Judgement line of a screen side.
pub fn judge_line(route_side: usize) -> i32 {
    if route_side == 1 {
        LINE_1P
    } else {
        LINE_2P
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
}
