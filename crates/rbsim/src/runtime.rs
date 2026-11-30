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

use rbchart::{Chart, Kind};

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

/// Convert chart milliseconds to logic steps the way the loader does.
fn ms_to_frames(ms: i32) -> i32 {
    // cvttsd2si: truncation toward zero.
    (f64::from(ms) * 60.0 / 1000.0) as i32
}

/// One note as the game stores it after chart load (`CNoteData`, 0x194 bytes in the game).
///
/// Field names in the comments are the game's offsets; the values are what the simulation
/// consumes. `final_slot` is `+0x168`, the lane (`9..=15`) or top slot (`25..=27`).
#[derive(Debug, Clone)]
pub struct RuntimeNote {
    /// Index into the chart's note array.
    pub index: usize,
    pub id: u16,
    /// `source` field: -1 for a chart source object, otherwise the source note's index.
    pub source: i32,
    /// Targets of this object's reflection list.
    pub reflect_notes: Vec<u16>,
    /// Chart half, 0 or 1 (`+0x118`).
    pub side: u8,
    pub kind: Kind,
    pub top: bool,
    pub lolength_ms: u16,
    /// Raw chart position (`+0x126`); -1 means "pick a lane at load".
    pub position: i16,
    pub isset: u8,
    pub magic: u8,
    pub chain_last: i32,
    pub chain_next: i32,
    pub chain_id: i32,
    pub chain_delta: i32,

    /// Start time in steps (`+0x13c`), clamped to -150.
    pub start_frames: i32,
    /// Flight time in steps (`+0x140`).
    pub fly_frames: i32,
    /// Hold length in steps (`+0x158`).
    pub lol_frames: i32,
    /// Parser lane/slot value (`+0x160`).
    pub lane160: i32,
    /// `+0x148`: 1 when the object belongs to the non-local player.
    pub f148: u8,
    /// Slide remap marker (`+0x190`): -1 plain, 0 or 1 slide variants.
    pub t190: i32,
    /// Conflict window length (`+0x154`).
    pub dur154: i32,
    /// Lane availability mask (`+0x178`), 10 entries.
    pub mask: [bool; 10],
    /// Lane used for conflict masking (`+0x184`), -1 none.
    pub lane184: i32,
    /// Final lane (`9..=15`) or top slot (`25..=27`) (`+0x168`).
    pub final_slot: i32,
    /// Reflection bit (`+0x16c`): 0/1 for reflection targets, -1 otherwise.
    pub rnd16c: i32,
    /// Entry lane (`+0x170`): 0..=6 for chart source objects, -1 otherwise.
    pub rndpos170: i32,
    /// Where the object enters the field.
    pub entry: (i32, i32),
    /// Screen half used by the route tables: 1 for the local player, 0 for the other side.
    pub route_side: usize,
    /// HI-SPEED geometry this object was loaded with (`geo()` of the owning `Runtime`).
    pub geo: Geo,
    /// `magic & 0x10`: scheduled by the chart (has the waiting phase and can spawn reflections).
    pub is_source: bool,
    /// Switch long note points: offsets in steps from the head arrival, in point order.
    /// Empty for every other kind.
    pub switch_points: Vec<i32>,
}

impl RuntimeNote {
    /// Arrival step (start + flight).
    pub fn arrival(&self) -> i32 {
        self.start_frames + self.fly_frames
    }

    /// Target pixel point of this object.
    pub fn target_point(&self) -> (i32, i32) {
        self.geo
            .slot_point(self.final_slot, self.route_side, self.t190)
    }

    /// The object is the local player's (its input rectangle uses the lower judgement line).
    pub fn is_local(&self) -> bool {
        self.f148 == 0
    }

    /// Player index used by judgement and score state: 0 for local, 1 for opponent.
    pub fn player_index(&self) -> usize {
        usize::from(!self.is_local())
    }

    /// Source note index for a reflected object, or `None` for a chart-scheduled object.
    pub fn source_index(&self) -> Option<usize> {
        (self.source >= 0).then_some(self.source as usize)
    }

    /// Whether this object carries the chart's chain extension fields.
    pub fn is_chained(&self) -> bool {
        self.magic & 0x08 != 0
    }

    /// Whether this object is the root of a chain.
    pub fn is_chain_root(&self) -> bool {
        self.is_chained() && self.chain_last == -1
    }

    /// Whether this object inherits its lane from a preceding chain object.
    pub fn is_chain_member(&self) -> bool {
        self.is_chained() && self.chain_last != -1
    }

    /// Number of judgement units this object contributes, excluding the tail event. Long notes
    /// include their periodic hold ticks. Switch-long notes include their periodic ticks and SO
    /// points (ledger K49/K51).
    pub fn judgement_units(&self) -> i32 {
        match self.kind {
            Kind::Long => {
                1 + if self.lol_frames >= 30 {
                    1 + (self.lol_frames - 30) / 10
                } else {
                    0
                }
            }
            Kind::SwitchLong => {
                let last = self.switch_points.last().copied().unwrap_or(0).max(0);
                let ticks = if last >= 30 { 1 + (last - 30) / 10 } else { 0 };
                1 + ticks + self.switch_points.len() as i32
            }
            _ => 1,
        }
    }
}

/// A BPM change on the step axis.
#[derive(Debug, Clone, Copy)]
pub struct BpmPoint {
    pub frame: i32,
    pub bpm: f64,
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
    pub fn build_with_speed(chart: &Chart, seed: u32, player_side: u8, speed: f32) -> Runtime {
        assert!(player_side <= 1, "player_side must be 0 or 1");
        let geo = Geo::new(speed);
        let n = chart.notes.len();
        let mut notes: Vec<RuntimeNote> = Vec::with_capacity(n);

        // ---- parse: frames, +0x15c, +0x160, slide remap, +0x148 --------------------------------
        for (index, chart_note) in chart.notes.iter().enumerate() {
            let kind = Kind::from_code(chart_note.kind)
                .unwrap_or_else(|| panic!("note {index}: unknown kind {}", chart_note.kind));
            let top = chart_note.istop == 1;
            let mut start_frames = ms_to_frames(chart_note.starttime);
            start_frames = start_frames.max(-150);
            let fly_frames = ms_to_frames(chart_note.flytime);
            let lol_frames = ms_to_frames(i32::from(chart_note.lolength));

            let mut slot = if top {
                i32::from(chart_note.position) + 7
            } else {
                match chart_note.position {
                    -2 | -1 => -2,
                    -3 => -4,
                    -4 => -3,
                    p => {
                        let mut u = p as i32 & 0xFFFF;
                        if u > 9 {
                            u = 0;
                        }
                        SLOT_MAP[u as usize]
                    }
                }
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
                f148: u8::from(chart_note.side != player_side),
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
                is_source: chart_note.magicnumber & 0x10 != 0,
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
                Kind::Long => notes[i].lol_frames + if top { 7 } else { 9 },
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
                        ms_to_frames(
                            (last.starttime + last.flytime)
                                - (chart.notes[i].starttime + chart.notes[i].flytime),
                        )
                    };
                    base + if top { 7 } else { 9 }
                }
                _ => {
                    if !notes[i].is_chained() {
                        7
                    } else if notes[i].is_chain_root() {
                        // Chain root: follow chain_next to the visual tail.
                        let mut cur = i;
                        let mut seen = 0;
                        while notes[cur].chain_next != -1 && seen < 64 {
                            cur = notes[cur].chain_next as usize;
                            seen += 1;
                        }
                        let delta = (notes[cur].fly_frames - notes[i].fly_frames)
                            + notes[cur].start_frames
                            - notes[i].start_frames;
                        if notes[cur].kind == Kind::Long {
                            delta + notes[cur].lol_frames + if top { 7 } else { 9 }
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
                        ms_to_frames((p.starttime + p.flytime) - note_arrival_ms),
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
                let root = notes[i].chain_last as usize;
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
            let kind_code = notes[i].kind.code();
            // The kind disjuncts of the decompiled guard are redundant: `kind != 3` is already
            // covered by the earlier `kind == 3` branch and the type-4 clause repeats the outer
            // guards, so the chain folds to the three simple terms below (same truth table).
            let cond = notes[i].top || kind_code == 3 || u < 10 && !isset_b1;
            if cond {
                let iv = match u {
                    0xFFFF_FFFE | 0xFFFF_FFFF => -2,
                    0xFFFF_FFFD => -4,
                    0xFFFF_FFFC => -3,
                    _ => {
                        let mut uu = if slot <= 9 { slot } else { 0 };
                        if !(0..=9).contains(&uu) {
                            uu = 0;
                        }
                        SLOT_MAP[uu as usize]
                    }
                };
                let mut iv2 = if !(0..10).contains(&iv) { 0 } else { iv };
                if iv2 < 0 {
                    iv2 = 0;
                }
                lane = RNDPOS_BASE[iv2 as usize];
                if notes[i].player_index() == 1 {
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
        for note in notes.iter_mut() {
            note.route_side = usize::from(note.is_local());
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
                while notes[j].is_chain_member() && seen < 64 {
                    j = notes[j].chain_last as usize;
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
            if change.kind == 3 {
                bpm.push(BpmPoint {
                    frame: ms_to_frames(change.time),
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

    /// Base object count of one screen side, which selects the gauge increment tier
    /// (ledger K64: the tier is chosen by the base object count of the side).
    pub fn base_object_count(&self, player_side: u8) -> usize {
        self.notes.iter().filter(|n| n.side == player_side).count()
    }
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
