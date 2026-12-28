//! Loaded chart contracts shared by the runtime loader and simulation consumers.

use rbchart::Kind;

use super::hold_tick_count;
use crate::geometry::Geo;

/// One boundary as loaded by the switch renderer.
#[derive(Debug, Clone, Copy)]
pub struct SwitchMarker {
    /// Steps from the head, using the separately converted start and flight fields.
    pub offset: i32,
    /// Arcade flags word. Only bit 0 (draw a ring) and bit 1 (diagonal art) are consumed;
    /// does not read any higher bit.
    pub flags: u16,
}

/// One inflection point of a type-2 slider body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SliderPoint {
    /// Point identifier (`sopoints[].id`).
    pub id: u16,
    /// Raw bottom lane (`0..=6`).
    pub lane: u8,
    /// Normalized bottom lane plus 9 (`9..=15`).
    pub slot: i32,
    /// Appearance step (`starttime`), clamped to -150.
    pub start_frames: i32,
    /// Flight steps (`flytime`).
    pub fly_frames: i32,
    /// Arrival step (`frames_from_millis(starttime + flytime)`).
    pub arrival_frames: i32,
    /// Arrival step offset relative to the head's arrival.
    pub offset: i32,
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
    /// Additional sources of a reflected object (+0x114, Just Reflec eligibility).
    pub also_reflected: i32,
    /// Chart half, 0 or 1 (`+0x118`).
    pub side: u8,
    pub kind: Kind,
    pub top: bool,
    /// Format-13/14 Tap/Long note at a fixed bottom position without the vertical flag bit.
    pub is_vertical: bool,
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
    /// HI-SPEED geometry this object was loaded with (`geo` of the owning `Runtime`).
    pub geo: Geo,
    /// `magic & 0x10`: scheduled by the chart (has the waiting phase and can spawn reflections).
    pub is_source: bool,
    /// Switch long note points: offsets in steps from the head arrival, in point order.
    /// Empty for every other kind.
    pub switch_points: Vec<i32>,
    /// Display positions and artwork for the first 16 points, in point ID order.
    pub switch_markers: Vec<SwitchMarker>,
    /// Type-2 slider inflection points, ordered by point ID.
    pub slider_points: Vec<SliderPoint>,
}

impl RuntimeNote {
    pub fn object_position(&self) -> crate::ObjectPosition {
        if self.top {
            crate::ObjectPosition::Top
        } else {
            crate::ObjectPosition::Bottom
        }
    }

    /// Arrival step (start + flight).
    pub fn arrival(&self) -> i32 {
        self.start_frames + self.fly_frames
    }

    /// Target pixel point of this object.
    pub fn target_point(&self) -> Result<(i32, i32), String> {
        self.geo
            .slot_point(self.final_slot, self.route_side, self.t190)
            .ok_or_else(|| {
                format!(
                    "note {} has invalid target slot {}",
                    self.id, self.final_slot
                )
            })
    }

    /// The object is the local player's (its input rectangle uses the lower judgement line).
    pub fn is_local(&self) -> bool {
        self.f148 == 0
    }

    /// Player index used by judgement and score state: 0 for local, 1 for opponent.
    pub fn player_index(&self) -> usize {
        usize::from(!self.is_local())
    }

    /// Chart half used by per-side counts and score totals. This is independent of the local
    /// player's side and of the route screen half.
    pub fn chart_side_index(&self) -> usize {
        usize::from(self.side)
    }

    /// Source note index for a reflected object, or `None` for a chart-scheduled object.
    pub fn source_index(&self) -> Option<usize> {
        (self.source >= 0).then_some(self.source as usize)
    }

    /// Whether this object has a long-note body, including switch-long notes.
    pub fn is_long(&self) -> bool {
        self.kind.is_long()
    }

    /// Whether this object is a type-2 slider.
    pub fn is_slider(&self) -> bool {
        self.kind.is_slider()
    }

    /// Whether this object keeps a sustained body after the head is judged.
    pub fn has_sustained_body(&self) -> bool {
        self.kind.is_long() || self.kind.is_slider()
    }

    /// Whether this object uses the alternating switch-long body rules.
    pub fn is_switch_long(&self) -> bool {
        self.kind.is_switch_long()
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

    /// Preceding note index for a chained member, or `None` for chain roots and ordinary notes.
    pub fn chain_last_index(&self) -> Option<usize> {
        self.is_chain_member().then_some(self.chain_last as usize)
    }

    /// Following note index for a chained note, or `None` when the chain ends here.
    pub fn chain_next_index(&self) -> Option<usize> {
        (self.is_chained() && self.chain_next != -1).then_some(self.chain_next as usize)
    }

    /// Length of the playable body in logic steps, excluding the head.
    ///
    /// Ordinary long notes use their loaded hold length. Switch-long and slider notes use the final
    /// point offset because their point schedule defines the body end. Other note kinds
    /// have no body.
    pub fn body_frames(&self) -> i32 {
        match self.kind {
            Kind::Long => self.lol_frames,
            Kind::SwitchLong => self.switch_points.last().copied().unwrap_or(0).max(0),
            Kind::Slider => self.slider_points.last().map_or(0, |p| p.offset.max(0)),
            _ => 0,
        }
    }

    /// Whether a switch-long body segment requires contact at the elapsed offset.
    ///
    /// The segment starts held and toggles after each scheduled switch point. Other note kinds
    /// have no switch schedule and therefore use the held state.
    pub fn switch_segment_on(&self, elapsed: i32) -> bool {
        self.switch_points
            .iter()
            .filter(|point| **point <= elapsed)
            .count()
            % 2
            == 0
    }

    /// Screen x of a slider inflection lane on the judgement line.
    pub fn slider_point_x(&self, slot: i32) -> Result<i32, String> {
        self.geo
            .slot_point(slot, self.route_side, -1)
            .map(|point| point.0)
            .ok_or_else(|| format!("note {} has invalid slider slot {slot}", self.id))
    }

    /// Piecewise-linear slider body x at `elapsed` steps after the head arrival.
    pub fn slider_x_at(&self, elapsed: f32) -> Result<f32, String> {
        let mut prev_x = self.target_point()?.0 as f32;
        if elapsed <= 0.0 || self.slider_points.is_empty() {
            return Ok(prev_x);
        }
        let mut prev_offset = 0.0f32;
        for point in &self.slider_points {
            let end = point.offset.max(0) as f32;
            let x = self.slider_point_x(point.slot)? as f32;
            if elapsed <= end {
                if end <= prev_offset {
                    return Ok(x);
                }
                let t = (elapsed - prev_offset) / (end - prev_offset);
                return Ok(prev_x + (x - prev_x) * t);
            }
            prev_offset = end;
            prev_x = x;
        }
        Ok(prev_x)
    }

    /// Chart units at /. Each switch point bounds a fresh tick sequence.
    pub fn judgement_units(&self) -> i32 {
        match self.kind {
            Kind::Long => 2 + hold_tick_count(self.body_frames()),
            Kind::SwitchLong => {
                let mut start = 0;
                let mut units = 1;
                for &end in &self.switch_points {
                    units += 1 + hold_tick_count(end - start);
                    start = end;
                }
                units
            }
            Kind::Slider => {
                let mut start = 0;
                let mut units = 1;
                for point in &self.slider_points {
                    let end = point.offset.max(start);
                    units += 1 + hold_tick_count(end - start);
                    start = end;
                }
                units
            }
            _ => 1,
        }
    }

    /// End used to select the five finish-effect slots.
    /// For switches this query truncates the millisecond difference, as does
    /// the conflict window; the judgement scheduler truncates absolute times.
    pub fn finish_slot_frame(&self) -> i32 {
        let duration = if self.is_switch_long() {
            self.dur154 - super::loader::conflict_tail_offset(self.object_position())
        } else {
            self.body_frames()
        };
        self.arrival() + duration
    }
}

/// A BPM change on the step axis.
#[derive(Debug, Clone, Copy)]
pub struct BpmPoint {
    pub frame: i32,
    pub bpm: f64,
}
