//! Runtime table construction and chart-load phase helpers.
//!
//! The loader keeps all transformations from a validated community chart to the runtime table in
//! one module. The parent module owns the runtime data type and read-only accessors.

use rbchart::{Chart, Kind};

use super::{frames_from_millis, BpmPoint, Runtime, RuntimeNote};
use crate::geometry::Geo;
use crate::rng::{AreaMaker, Rng};

/// `+0x160` parser table (10 entries; the shipped bottom positions are 0..=6).
const SLOT_MAP: [i32; 10] = [6, 5, 4, 3, 2, 1, 0, 9, 8, 7];
/// Top `+0x15c` -> `+0x184` lane table.
const TOP_LANE184: [i32; 8] = [7, 8, 9, 5, 3, 1, 0, 5];
/// Top long note extra mask clear table.
const TOP_LONG_MASK: [i32; 8] = [0, 3, 6, 7, 8, 9, 5, 3];
/// Explicit slot -> base value of `+0x170`.
const RNDPOS_BASE: [i32; 10] = [0, 1, 2, 3, 4, 5, 6, 3, 3, 3];
/// `+0x148 == 1` mirror of `+0x170`.
const RNDPOS_MIRROR: [i32; 7] = [6, 5, 4, 3, 2, 1, 0];

impl Runtime {
    /// Build the runtime table from a validated chart on the arcade geometry (`speed = 1`).
    ///
    /// `player_side` is the chart half played by the local player (`request.player_side` in the
    /// game). In the arcade data both values occur: the verified 60 Hz run used 0, the verified
    /// uncapped run used 1. `seed` is the loader's 32-bit seed (`sheet+0xa4`).
    pub fn build(chart: &Chart, seed: u32, player_side: u8) -> Runtime {
        Runtime::build_with_speed(chart, seed, player_side, 1.0)
    }

    /// Build the runtime table on a HI-SPEED geometry. `speed` scales the flight *distance*
    /// while every in-field line stays on its arcade pixel (see [`crate::geometry::Geo`]); the
    /// flight time in steps is unchanged. The original game has no such feature: speed = 1 is
    /// the only geometry the capture verification covers.
    ///
    /// `player_side = 2` is the dual-play sentinel (also foreign to the original): every object
    /// of both halves becomes `is_local`, so both judgement lines are touch-driven and the
    /// opponent policy never fires. Score and gauge merge into player 0 in this mode — a
    /// deliberate single-player approximation, since per-half scoring is a separate feature.
    pub fn build_with_speed(chart: &Chart, seed: u32, player_side: u8, speed: f32) -> Runtime {
        assert!(player_side <= 2, "player_side must be 0, 1 or 2 (dual)");
        let geo = Geo::new(speed);
        let n = chart.notes.len();
        let mut notes: Vec<RuntimeNote> = Vec::with_capacity(n);

        // ---- parse: frames, +0x15c, +0x160, slide remap, +0x148 --------------------------------
        for (index, chart_note) in chart.notes.iter().enumerate() {
            let kind = Kind::from_code(chart_note.kind)
                .unwrap_or_else(|| panic!("note {index}: unknown kind {}", chart_note.kind));
            let top = chart_note.is_top();
            let mut start_frames = frames_from_millis(i64::from(chart_note.starttime));
            start_frames = start_frames.max(-150);
            let fly_frames = frames_from_millis(i64::from(chart_note.flytime));
            let lol_frames = frames_from_millis(i64::from(chart_note.lolength));

            let mut slot = if top {
                i32::from(chart_note.position) + 7
            } else {
                normalized_slot(chart_note.position)
            };
            let mut t190 = -1;
            if kind == Kind::Slide {
                let (mapped, marker) = match slot {
                    0 => (1, 0),
                    1 | 2 => (1, 1),
                    3 => (3, 1),
                    4 | 5 => (5, 1),
                    6 => (5, 0),
                    _ => (3, 1),
                };
                slot = mapped;
                t190 = marker;
            }

            notes.push(RuntimeNote {
                index,
                id: chart_note.id,
                source: chart_note.source,
                reflect_notes: chart_note.reflectnotes.clone(),
                side: chart_note.side,
                kind,
                top,
                lolength_ms: chart_note.lolength,
                position: chart_note.position,
                isset: chart_note.isset,
                magic: chart_note.magicnumber,
                chain_last: chart_note.chainlastid,
                chain_next: chart_note.chainnextid,
                chain_id: chart_note.chainid,
                chain_delta: chart_note.chaindeltatime,
                start_frames,
                fly_frames,
                lol_frames,
                lane160: slot,
                // Dual play (player_side 2): both halves judge by touch, so nothing is foreign.
                f148: u8::from(player_side != 2 && chart_note.side != player_side),
                t190,
                dur154: 0,
                mask: [false; 10],
                lane184: -1,
                final_slot: -1,
                rnd16c: -1,
                rndpos170: -1,
                entry: (0, 0),
                route_side: 0,
                geo,
                is_source: chart_note.is_source(),
                switch_points: Vec::new(),
            });
        }

        // ---- +0x154 conflict window ------------------------------------------------------------------
        let mut so_by_note: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, p) in chart.sopoints.iter().enumerate() {
            let note = p.noteid as usize;
            if note < n {
                so_by_note[note].push(i);
            }
        }
        for i in 0..n {
            let (kind, top) = (notes[i].kind, notes[i].top);
            let dur = match kind {
                Kind::Long => notes[i].lol_frames + conflict_tail_offset(top),
                Kind::SwitchLong => {
                    let points = &so_by_note[i];
                    let base = if points.is_empty() {
                        0
                    } else {
                        // Last point by point id, like the loader's "last SO point".
                        let last = points
                            .iter()
                            .copied()
                            .max_by_key(|&k| chart.sopoints[k].id)
                            .expect("non-empty");
                        let last = &chart.sopoints[last];
                        frames_from_millis(i64::from(
                            (last.starttime + last.flytime)
                                - (chart.notes[i].starttime + chart.notes[i].flytime),
                        ))
                    };
                    base + conflict_tail_offset(top)
                }
                _ => {
                    if !notes[i].is_chained() {
                        7
                    } else if notes[i].is_chain_root() {
                        // Chain root: follow chain_next to the visual tail.
                        let mut cur = i;
                        let mut seen = 0;
                        while seen < 64 {
                            let Some(next) = notes[cur].chain_next_index() else {
                                break;
                            };
                            cur = next;
                            seen += 1;
                        }
                        let delta = (notes[cur].fly_frames - notes[i].fly_frames)
                            + notes[cur].start_frames
                            - notes[i].start_frames;
                        if notes[cur].kind == Kind::Long {
                            delta + notes[cur].lol_frames + conflict_tail_offset(top)
                        } else {
                            delta + 7
                        }
                    } else {
                        0
                    }
                }
            };
            notes[i].dur154 = dur;
        }

        // ---- +0x184 and the lane masks ---------------------------------------------------------------
        for note in notes.iter_mut() {
            if note.top {
                let mut p = note.position as i32;
                if !(0..=2).contains(&p) {
                    p = 0;
                }
                let v = TOP_LANE184[p as usize];
                note.lane184 = v;
                note.mask[if v > 9 { 0 } else { v as usize }] = true;
            } else {
                let v = note.lane160 as u32;
                if v < 10 {
                    note.lane184 = v as i32;
                    note.mask[v as usize] = true;
                }
            }
        }
        // Second pass: bottom random-lane objects clear lanes of same-side, time-overlapping
        // objects.
        for i in 0..n {
            if notes[i].top {
                continue;
            }
            if (notes[i].lane160 as u32) <= 9 {
                continue;
            }
            if notes[i].is_chain_member() {
                continue;
            }
            let arrival = notes[i].arrival();
            let end = arrival + notes[i].dur154;
            let side = notes[i].player_index();
            notes[i].mask = [
                true, true, true, true, true, true, true, false, false, false,
            ];
            for o in 0..n {
                if o == i || notes[o].player_index() != side {
                    continue;
                }
                let oa = notes[o].arrival();
                let oe = oa + notes[o].dur154;
                if !(arrival < oe && oa < end) {
                    continue;
                }
                let v = notes[o].lane184;
                if v != -1 {
                    notes[i].mask[if v > 9 { 0 } else { v as usize }] = false;
                }
                if notes[o].kind == Kind::Long && notes[o].top {
                    let mut p = notes[o].position as i32;
                    if !(0..=2).contains(&p) {
                        p = 0;
                    }
                    let v2 = TOP_LONG_MASK[p as usize];
                    notes[i].mask[if v2 > 9 { 0 } else { v2 as usize }] = false;
                }
            }
            // The -3/-4 marker branch is dead in the shipped data (the parser never produces
            // those slots), but the loader still runs it: count same-side objects whose arrival
            // differs and whose slot equals the marker, then clear the outer lanes.
            let c3 = count_marker_objects(&notes, i, arrival, -3);
            let c4 = count_marker_objects(&notes, i, arrival, -4);
            for masked in notes[i].mask.iter_mut().take(c3.min(7) as usize) {
                *masked = false;
            }
            for k in 0..(c4.min(7) as usize) {
                let j = 6 - k as i32;
                if (0..10).contains(&j) {
                    notes[i].mask[j as usize] = false;
                }
            }
        }

        // ---- switch long note point schedule ------------------------------------------------------------
        for i in 0..n {
            if notes[i].kind != Kind::SwitchLong {
                continue;
            }
            let note_arrival_ms = chart.notes[i].starttime + chart.notes[i].flytime;
            let mut points: Vec<(u16, i32)> = so_by_note[i]
                .iter()
                .map(|&k| {
                    let p = &chart.sopoints[k];
                    (
                        p.id,
                        frames_from_millis(i64::from((p.starttime + p.flytime) - note_arrival_ms)),
                    )
                })
                .collect();
            points.sort_by_key(|p| p.0);
            notes[i].switch_points = points.into_iter().map(|p| p.1).collect();
        }

        // ---- loop 1: +0x168 ---------------------------------------------------------------------------
        let mut maker = AreaMaker::new(seed, 7);
        for i in 0..n {
            if notes[i].is_chain_member() {
                let root = notes[i]
                    .chain_last_index()
                    .expect("chain member without a preceding note");
                notes[i].final_slot = notes[root].final_slot;
                continue;
            }
            if notes[i].top {
                let p = notes[i].position as i32;
                notes[i].final_slot = match p {
                    0 => 25,
                    1 => 27,
                    2 => 26,
                    _ => 27,
                };
                if (0..=2).contains(&p) {
                    let arrival = notes[i].arrival();
                    maker.reserve(p, arrival, notes[i].dur154, notes[i].player_index(), false);
                }
                continue;
            }
            let arrival = notes[i].arrival();
            if notes[i].magic & 0x40 != 0 {
                let mut marks = [false; 3];
                let mut first = -1i32;
                let lim = arrival + notes[i].lol_frames;
                for o in &notes[i..] {
                    if o.player_index() != notes[i].player_index() {
                        continue;
                    }
                    let oa = o.arrival();
                    if arrival <= oa && oa <= lim && o.top {
                        let p = o.position as i32;
                        if (0..=2).contains(&p) {
                            if first == -1 {
                                first = p;
                            }
                            marks[p as usize] = true;
                        }
                    }
                }
                let all3 = marks.iter().all(|&m| m);
                for (p, &marked) in marks.iter().enumerate() {
                    if marked && (!all3 || first != p as i32) {
                        maker.reserve(
                            p as i32,
                            arrival,
                            notes[i].dur154,
                            notes[i].player_index(),
                            true,
                        );
                    }
                }
            }
            let lane = maker.select(
                notes[i].dur154,
                arrival,
                notes[i].player_index(),
                false,
                &notes[i].mask,
            );
            notes[i].final_slot = if lane >= 0 { lane + 9 } else { 8 };
        }

        // ---- loop 2: +0x16c / +0x170 --------------------------------------------------------------------
        let mut rng = Rng::new(seed);
        for i in 0..n {
            let a = rng.next_u32();
            let bit = (a & 1) as i32;
            let targets = notes[i].reflect_notes.clone();
            for r in targets {
                if let Some(target) = notes.get_mut(r as usize) {
                    target.rnd16c = bit;
                }
            }
            if notes[i].source_index().is_some() {
                continue;
            }
            let b = rng.next_u32();
            let mut lane = ((b & 0x7FFF_FFFF) % 7) as i32;
            let slot = notes[i].lane160;
            let u = slot as u32;
            let isset_b1 = (notes[i].isset >> 1) & 1 != 0;
            // The kind disjuncts of the decompiled guard are redundant: `kind != 3` is already
            // covered by the earlier `kind == 3` branch and the type-4 clause repeats the outer
            // guards, so the chain folds to the three simple terms below (same truth table).
            let cond = notes[i].top || notes[i].kind == Kind::Slide || u < 10 && !isset_b1;
            if cond {
                let iv = special_slot(slot).unwrap_or_else(|| mapped_slot(slot));
                let mut iv2 = if !(0..10).contains(&iv) { 0 } else { iv };
                if iv2 < 0 {
                    iv2 = 0;
                }
                lane = RNDPOS_BASE[iv2 as usize];
                if !notes[i].is_local() {
                    if lane >= 7 {
                        lane = 0;
                    }
                    lane = RNDPOS_MIRROR[lane as usize];
                }
            }
            notes[i].rndpos170 = lane;
        }

        // ---- entry points and screen half ----------------------------------------------------------------
        // The route tables use screen half 1 for the local player's objects (ledger K46/K37
        // measured: the local objects arrive on the lower line regardless of the chart half).
        // Dual play routes by the chart half instead: every object is local, so routing by
        // locality would stack both halves on the lower line. Chart side 0 plays on the upper
        // screen half (the screen shows exactly what the opponent's side shows in a solo run,
        // which is measured behaviour) and chart side 1 on the lower half; both judgement
        // lines are touch-driven. Which chart half sits at the bottom is a design choice —
        // the chart format has no 1P/2P assignment beyond the two verified runs using
        // player_side 0 and 1 — but the default solo request plays side 1, so that half keeps
        // the familiar bottom arrangement.
        for note in notes.iter_mut() {
            note.route_side = if player_side == 2 {
                usize::from(note.side)
            } else {
                usize::from(note.is_local())
            };
        }
        // Entry lanes: a source object enters at its own random lane, a chain member at its
        // chain root's lane (measured on the uncapped run: following `chainlast` backwards gives
        // 476/476 entries). Reflected objects enter where their source object's target point is,
        // so the source records must already have their final slots (they are computed in file
        // order and a source always precedes its reflection in the shipped data).
        let root_lane: Vec<i32> = (0..n)
            .map(|i| {
                let mut j = i;
                let mut seen = 0;
                while seen < 64 {
                    let Some(previous) = notes[j].chain_last_index() else {
                        break;
                    };
                    j = previous;
                    seen += 1;
                }
                notes[j].rndpos170
            })
            .collect();
        let entries: Vec<(i32, i32)> = notes
            .iter()
            .enumerate()
            .map(|(i, note)| {
                if let Some(source) = note.source_index() {
                    notes[source].target_point()
                } else {
                    geo.entry_point(root_lane[i], note.route_side, note.t190)
                }
            })
            .collect();
        for (note, entry) in notes.iter_mut().zip(entries) {
            note.entry = entry;
        }

        // ---- BPM timeline --------------------------------------------------------------------------------
        let mut bpm = vec![BpmPoint {
            frame: i32::MIN,
            bpm: chart.startbpm,
        }];
        for change in &chart.bpmchanges {
            if change.is_bpm_change() {
                bpm.push(BpmPoint {
                    frame: frames_from_millis(i64::from(change.time)),
                    bpm: change.event,
                });
            }
        }
        bpm.sort_by_key(|p| p.frame);

        Runtime {
            notes,
            seed,
            player_side,
            bpm,
            geo,
        }
    }
}

/// Convert the chart's signed bottom position to the parser slot while preserving the four
/// special route markers.
fn normalized_slot(position: i16) -> i32 {
    special_slot(i32::from(position)).unwrap_or_else(|| mapped_slot(i32::from(position)))
}

/// Tail offset included in the conflict window (`+0x154`) for the two route families.
fn conflict_tail_offset(top: bool) -> i32 {
    if top {
        7
    } else {
        9
    }
}

/// Recognise the signed position markers after the arcade record has been widened to `i32`.
fn special_slot(value: i32) -> Option<i32> {
    match value as u32 {
        0xFFFF_FFFE | 0xFFFF_FFFF => Some(-2),
        0xFFFF_FFFD => Some(-4),
        0xFFFF_FFFC => Some(-3),
        _ => None,
    }
}

/// Apply the parser table with the same unsigned 16-bit fallback used by the arcade loader.
fn mapped_slot(value: i32) -> i32 {
    let mut index = value & 0xFFFF;
    if index > 9 {
        index = 0;
    }
    SLOT_MAP[index as usize]
}

/// The loader's `FUN_10149b20` walk for the -3/-4 position markers. This branch is dead in the
/// shipped data, but it is reproduced for completeness. Returns how many matching objects were
/// found (capped at 64 steps, like the loader's loop).
fn count_marker_objects(
    notes: &[RuntimeNote],
    start: usize,
    exclude_arrival: i32,
    mark: i32,
) -> i32 {
    let mut count = 0;
    let mut prev = -1i32;
    let mut cur = start;
    let mut steps = 0;
    while steps < 64 {
        steps += 1;
        let mut found = None;
        for (k, o) in notes.iter().enumerate().skip(cur) {
            if o.player_index() != notes[start].player_index() {
                continue;
            }
            if o.is_chain_member() {
                continue;
            }
            let oa = o.arrival();
            if oa == exclude_arrival {
                continue;
            }
            if prev != -1 && prev < oa {
                break;
            }
            if o.lane160 as u32 == mark as u32 {
                found = Some(k);
                break;
            }
            // Mirrors the loader's odd use of a mixed-value loop guard.
            prev = exclude_arrival;
        }
        match found {
            Some(k) => {
                count += 1;
                let o = &notes[k];
                let next = (o.id as u32 & 0xFFFF) | ((o.source as u32 & 0xFFFF) << 16);
                if next as usize >= notes.len() {
                    break;
                }
                cur = next as usize;
            }
            None => break,
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::{conflict_tail_offset, mapped_slot, normalized_slot, special_slot};

    #[test]
    fn slot_markers_and_table_fallbacks_are_canonical() {
        assert_eq!(special_slot(-1), Some(-2));
        assert_eq!(special_slot(-2), Some(-2));
        assert_eq!(special_slot(-3), Some(-4));
        assert_eq!(special_slot(-4), Some(-3));
        assert_eq!(special_slot(0), None);

        assert_eq!(normalized_slot(-1), -2);
        assert_eq!(normalized_slot(-3), -4);
        assert_eq!(normalized_slot(0), 6);
        assert_eq!(normalized_slot(6), 0);
        assert_eq!(normalized_slot(99), 6);

        assert_eq!(mapped_slot(-2), 6);
        assert_eq!(mapped_slot(0), 6);
        assert_eq!(mapped_slot(6), 0);
        assert_eq!(mapped_slot(99), 6);
    }

    #[test]
    fn conflict_tail_offset_is_canonical() {
        assert_eq!(conflict_tail_offset(true), 7);
        assert_eq!(conflict_tail_offset(false), 9);
    }
}
