//! Runtime table construction and chart-load phase helpers.
//!
//! The loader keeps all transformations from a validated community chart to the runtime table in
//! one module. The parent module owns the runtime data type and read-only accessors.

use rbchart::{Chart, Kind};

use super::{
    frames_from_millis, BpmPoint, Runtime, RuntimeNote, SliderPoint, SwitchMarker, TempoSegment,
};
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
    pub fn build(chart: &Chart, seed: u32, player_side: u8) -> Result<Runtime, String> {
        Runtime::build_with_speed(chart, seed, player_side, 1.0)
    }

    /// Build the runtime table on the original HI-SPEED geometry. `speed` is the displayed
    /// multiplier (`1.0..=3.0`, snapped to the arcade 0.1 grid); see
    /// [`crate::geometry::Geo`] for the raw level and the `e48/e4c/e50` offsets.
    ///
    /// `player_side = 2` is the dual-play sentinel (also foreign to the original): every object
    /// of both halves becomes `is_local`, so both judgement lines are touch-driven and the
    /// opponent policy never fires. Score and gauge merge into player 0 in this mode — a
    /// deliberate single-player approximation, since per-half scoring is a separate feature.
    pub fn build_with_speed(
        chart: &Chart,
        seed: u32,
        player_side: u8,
        speed: f32,
    ) -> Result<Runtime, String> {
        let problems = chart.validate();
        if !problems.is_empty() {
            return Err(problems.to_string());
        }
        if player_side > 2 {
            return Err(format!(
                "player_side {player_side} must be 0, 1 or 2 (dual)"
            ));
        }
        let geo = Geo::new(speed)?;
        let n = chart.notes.len();
        let mut notes: Vec<RuntimeNote> = Vec::with_capacity(n);

        // ---- parse: frames, +0x15c, +0x160, slide remap, +0x148 --------------------------------
        for (index, chart_note) in chart.notes.iter().enumerate() {
            let kind = Kind::from_code(chart_note.kind)
                .ok_or_else(|| format!("note {index}: unknown kind {}", chart_note.kind))?;
            let top = chart_note.is_top();
            let mut start_frames = frames_from_millis(i64::from(chart_note.starttime));
            start_frames = start_frames.max(-150);
            let fly_frames = frames_from_millis(i64::from(chart_note.flytime));
            let lol_frames = frames_from_millis(i64::from(chart_note.lolength));

            let effective_position = if !top && !rbchart::has_vertical_positions(chart.format_type)
            {
                -1
            } else {
                chart_note.position
            };
            let mut slot = if top {
                i32::from(effective_position) + 7
            } else {
                normalized_slot(effective_position)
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
                also_reflected: chart_note.numalsoreflectednotes,
                side: chart_note.side,
                kind,
                top,
                is_vertical: !top
                    && matches!(kind, Kind::Tap | Kind::Long)
                    && rbchart::has_vertical_positions(chart.format_type)
                    && chart_note.position >= 0
                    && (chart_note.isset & 2) == 0
                    && chart_note.source < 0,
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
                switch_markers: Vec::new(),
                slider_points: Vec::new(),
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

        // ---- type-2 slider inflection points --------------------------------------------------
        for i in 0..n {
            if notes[i].kind != Kind::Slider {
                continue;
            }
            let arrival = notes[i].arrival();
            let mut points: Vec<_> = so_by_note[i].iter().map(|&k| &chart.sopoints[k]).collect();
            points.sort_by_key(|p| p.id);
            let mut loaded = Vec::with_capacity(points.len());
            for p in points {
                let lane = p
                    .slider_lane()
                    .ok_or_else(|| format!("slider point {} lane out of range", p.id))?;
                let start_frames = frames_from_millis(i64::from(p.starttime)).max(-150);
                let fly_frames = frames_from_millis(i64::from(p.flytime));
                let arrival_frames =
                    frames_from_millis(i64::from(p.starttime) + i64::from(p.flytime));
                loaded.push(SliderPoint {
                    id: p.id,
                    lane,
                    slot: normalized_slot(i16::from(lane)) + 9,
                    start_frames,
                    fly_frames,
                    arrival_frames,
                    offset: arrival_frames - arrival,
                });
            }
            notes[i].slider_points = loaded;
        }
        for i in 0..n {
            let (kind, position) = (notes[i].kind, notes[i].object_position());
            let dur = match kind {
                Kind::Long => notes[i].lol_frames + conflict_tail_offset(position),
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
                            .ok_or_else(|| format!("note {i}: missing switch point"))?;
                        let last = &chart.sopoints[last];
                        frames_from_millis(i64::from(
                            (last.starttime + last.flytime)
                                - (chart.notes[i].starttime + chart.notes[i].flytime),
                        ))
                    };
                    base + conflict_tail_offset(position)
                }
                Kind::Slider => {
                    let last_offset = notes[i].slider_points.last().map_or(0, |p| p.offset).max(0);
                    last_offset + conflict_tail_offset(crate::ObjectPosition::Bottom)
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
                            delta + notes[cur].lol_frames + conflict_tail_offset(position)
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
        let mut conflicts: [[Vec<(i32, i32)>; 7]; 2] = Default::default();
        for note in &mut notes {
            let top_pos = match note.position {
                1 => 1,
                2 => 2,
                _ => 0,
            };
            let lane = if note.top {
                TOP_LANE184[top_pos]
            } else {
                note.lane160
            };
            if (0..10).contains(&lane) {
                note.lane184 = lane;
                note.mask[lane as usize] = true;
            }
            // Only bottom lanes 0..7 are candidates in a random object's initial mask.
            let blocked = if note.top && note.kind == Kind::Long {
                TOP_LONG_MASK[top_pos]
            } else {
                lane
            };
            if (0..7).contains(&blocked) {
                let start = note.arrival();
                conflicts[note.player_index()][blocked as usize].push((start, start + note.dur154));
            }
            if note.is_slider() {
                let side = note.player_index();
                for point in &note.slider_points {
                    let track = point.slot - 9;
                    if (0..7).contains(&track) {
                        let start = note.arrival() + point.offset;
                        let end = start + conflict_tail_offset(crate::ObjectPosition::Bottom);
                        conflicts[side][track as usize].push((start, end));
                    }
                }
            }
        }
        // For each lane, store the latest end among all intervals starting at or before
        // each entry. An overlap requires start < query_end and end > query_start.
        for lane in conflicts.iter_mut().flatten() {
            lane.sort_unstable_by_key(|&(start, _)| start);
            let mut latest = i32::MIN;
            for (_, end) in lane {
                latest = latest.max(*end);
                *end = latest;
            }
        }
        let has_markers = notes.iter().any(|note| matches!(note.lane160, -3 | -4));
        for i in 0..n {
            if notes[i].top || (notes[i].lane160 as u32) <= 9 || notes[i].is_chain_member() {
                continue;
            }
            let arrival = notes[i].arrival();
            let end = arrival + notes[i].dur154;
            let side = notes[i].player_index();
            for (mask, lane) in notes[i].mask.iter_mut().zip(&conflicts[side]) {
                let before_end = lane.partition_point(|&(start, _)| start < end);
                *mask = before_end == 0 || lane[before_end - 1].1 <= arrival;
            }
            // The marker walk depends on file order; custom charts can use either marker.
            if has_markers {
                let left = count_marker_objects(&notes, i, arrival, -3).min(7) as usize;
                let right = count_marker_objects(&notes, i, arrival, -4).min(7) as usize;
                notes[i].mask[..left].fill(false);
                notes[i].mask[7 - right..7].fill(false);
            }
        }

        // ---- switch long note point schedule ------------------------------------------------------------
        for i in 0..n {
            if notes[i].kind != Kind::SwitchLong {
                continue;
            }
            let arrival = notes[i].arrival();
            let mut points: Vec<_> = so_by_note[i].iter().map(|&k| &chart.sopoints[k]).collect();
            points.sort_by_key(|p| p.id);
            for p in points {
                let start = i64::from(p.starttime);
                let flight = i64::from(p.flytime);
                // / judge the combined absolute time.
                notes[i]
                    .switch_points
                    .push(frames_from_millis(start + flight) - arrival);
                // /886 truncate the two fields independently. The
                // renderer sums these loaded integers and allocates up to 16 segments.
                if notes[i].switch_markers.len() < 16 {
                    notes[i].switch_markers.push(SwitchMarker {
                        offset: frames_from_millis(start) + frames_from_millis(flight) - arrival,
                        flags: p.flags,
                    });
                }
            }
        }

        // ---- loop 1: +0x168 ---------------------------------------------------------------------------
        let mut maker = AreaMaker::new(seed, 7);
        for i in 0..n {
            if notes[i].is_chain_member() {
                let root = notes[i]
                    .chain_last_index()
                    .ok_or_else(|| format!("note {i}: chain member without a preceding note"))?;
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
                    maker.reserve(
                        p,
                        arrival,
                        notes[i].dur154,
                        notes[i].player_index(),
                        crate::LaneReservation::LaneOnly,
                    );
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
                            crate::LaneReservation::Adjacent,
                        );
                    }
                }
            }
            let lane = maker.select(
                notes[i].dur154,
                arrival,
                notes[i].player_index(),
                crate::ObjectPosition::Bottom,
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
        // The route tables use screen half 1 for the local player's objects (ledger /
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
                let entry = if let Some(source) = note.source_index() {
                    notes[source].target_point()?
                } else {
                    geo.entry_point(root_lane[i], note.route_side, note.t190)
                        .ok_or_else(|| format!("note {i}: invalid entry lane {}", root_lane[i]))?
                };
                Ok(entry)
            })
            .collect::<Result<_, String>>()?;
        for (note, entry) in notes.iter_mut().zip(entries) {
            note.entry = entry;
        }

        // ---- BPM timeline --------------------------------------------------------------------------------
        let (note_tempos, field_tempos) = load_tempos(chart);
        let (base_objects, reflec_limits) = result_counts(&notes, chart);

        Ok(Runtime {
            notes,
            base_objects,
            reflec_limits,
            seed,
            player_side,
            note_tempos,
            field_tempos,
            geo,
            chart_length_ms: chart.length,
        })
    }
}

// picks the last bit-5 head in file order on each chart half.
// counts heads and switch actions for the gauge tier, and only
// those through that cutoff for the result's Just Reflec denominator.
fn result_counts(notes: &[RuntimeNote], chart: &Chart) -> ([usize; 2], [u32; 2]) {
    let mut cutoff = [0; 2];
    for note in notes.iter().filter(|n| n.magic & 0x20 != 0) {
        cutoff[note.chart_side_index()] = note.arrival();
    }
    let mut base = [0; 2];
    let mut eligible = [0u32; 2];
    let heads = notes.iter().map(|n| (n.chart_side_index(), n.arrival()));
    let actions = chart.sopoints.iter().filter_map(|p| {
        let side = notes.get(usize::from(p.noteid))?.chart_side_index();
        let arrival =
            frames_from_millis(i64::from(p.starttime)) + frames_from_millis(i64::from(p.flytime));
        Some((side, arrival))
    });
    for (side, arrival) in heads.chain(actions) {
        base[side] += 1;
        eligible[side] += u32::from(arrival <= cutoff[side]);
    }
    let limits = std::array::from_fn(|side| crate::score::reflec_limit(eligible[side], base[side]));
    (base, limits)
}

fn load_tempos(chart: &Chart) -> (Vec<BpmPoint>, Vec<TempoSegment>) {
    let header = BpmPoint {
        frame: 0,
        bpm: chart.startbpm,
    };
    let mut previous = TempoSegment {
        point: header,
        beat: 0.0,
    };
    let mut field = vec![previous];
    let mut lookup = vec![header];
    let mut lookup_frame = 0;
    // At initialization the clock reads -150 and its stored beat is zero.
    // Each update increments the step before inspecting just the next record.
    let mut last_consumed = -150;
    let mut cursor_blocked = false;
    for event in chart
        .bpmchanges
        .iter()
        .filter(|event| event.is_bpm_change())
    {
        let frame = frames_from_millis(i64::from(event.time));
        // stops at the first future record, including the header.
        // Prefix maxima index that file-order scan even for an unsorted custom chart.
        lookup_frame = lookup_frame.max(frame);
        lookup.push(BpmPoint {
            frame: lookup_frame,
            bpm: event.event,
        });
        // tests equality. Once a record's step has passed the
        // cursor remains there, so subsequent changes never reach the field.
        cursor_blocked |= frame <= last_consumed;
        if !cursor_blocked {
            previous = TempoSegment {
                point: BpmPoint {
                    frame,
                    bpm: event.event,
                },
                beat: if frame == -149 {
                    0.0
                } else {
                    previous.beat_at(frame - 1)
                },
            };
            field.push(previous);
            last_consumed = frame;
        }
    }
    (lookup, field)
}

/// Convert the chart's signed bottom position to the parser slot while preserving the four
/// special route markers.
fn normalized_slot(position: i16) -> i32 {
    special_slot(i32::from(position)).unwrap_or_else(|| mapped_slot(i32::from(position)))
}

/// Tail offset included in the conflict window (`+0x154`) for the two route families.
pub(super) fn conflict_tail_offset(position: crate::ObjectPosition) -> i32 {
    if position == crate::ObjectPosition::Top {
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

/// The loader's `` walk for the -3/-4 position markers. This branch is dead in the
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
        assert_eq!(conflict_tail_offset(crate::ObjectPosition::Top), 7);
        assert_eq!(conflict_tail_offset(crate::ObjectPosition::Bottom), 9);
    }
}
