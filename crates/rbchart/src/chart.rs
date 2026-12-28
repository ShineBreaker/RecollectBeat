//! The community chart JSON: serde types and a strict loader.
//!
//! Field semantics: times are milliseconds relative to song start, `side` 0/1 is the chart half, `type` is the object
//! kind, `magicnumber` a bit flag (0x08 chained extension, 0x10 source object, 0x20 reflection list
//! non-empty, 0x04 both sides, 0x02 top+long+sim, 0x01 sim).

use serde::{Deserialize, Serialize};

use crate::model::NoteView;

/// A whole chart. Counts are kept because the format carries them and the game checks them; the
/// validator enforces that they agree with the arrays.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Chart {
    pub header: u32,
    #[serde(rename = "type")]
    pub format_type: u32,
    pub startbpm: f64,
    /// Song length in milliseconds.
    pub length: u32,
    pub numnotes: u32,
    pub numbpmchanges: u32,
    pub numgeneratednotes: u32,
    pub numsopoints: u32,
    pub notes: Vec<Note>,
    pub bpmchanges: Vec<BpmChange>,
    pub sopoints: Vec<SoPoint>,
}

/// One object. `position` is -1 for random-lane bottom objects (in v11 bottom `position` is always
/// 0 and treated as unspecified); for `Kind::Slider` it is the starting bottom
/// lane `0..=6`. `source` is -1 (or absent in some old charts) for source objects; the chain fields
/// only carry data when `magicnumber & 0x08`. `kind` is the object `type`: 0 Tap, 1 Long,
/// 2 Slider (`Kind::Slider`), 3 Slide / BigBang (`Kind::Slide`), 4 SwitchLong (`Kind::SwitchLong`).
///
/// Field order below is the order the community files use.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Note {
    /// Time the object appears, ms.
    pub starttime: i32,
    /// Flight time, ms. `starttime + flytime` is the arrival time.
    pub flytime: i32,
    pub id: u16,
    #[serde(default = "minus_one")]
    pub source: i32,
    pub numreflectnotes: u16,
    #[serde(default)]
    pub reflectnotes: Vec<u16>,
    #[serde(default)]
    pub numalsoreflectednotes: i32,
    pub side: u8,
    #[serde(default)]
    pub istop: u8,
    #[serde(rename = "type")]
    pub kind: u8,
    #[serde(default)]
    pub lolength: u16,
    #[serde(default = "minus_one_i16")]
    pub position: i16,
    #[serde(default)]
    pub isset: u8,
    pub magicnumber: u8,
    /// Undocumented byte at offset 36 of the arcade record (the only non-zero byte of the 11 that
    /// follow `magicnumber`). The game of data version 2019121100 does not store it verbatim in its
    /// note record and its meaning is not decoded yet, so it is carried through under its offset and
    /// left out when zero, which keeps community files (that have no such key) readable and our
    /// output identical to theirs for the notes where it is zero.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub param36: u8,
    #[serde(default = "minus_one")]
    pub chainlastid: i32,
    #[serde(default = "minus_one")]
    pub chainnextid: i32,
    #[serde(default)]
    pub chainid: i32,
    #[serde(default)]
    pub chaindeltatime: i32,
}

impl Note {
    /// Whether this object uses the upper three-lane route.
    pub const fn is_top(&self) -> bool {
        self.istop == 1
    }

    /// Whether the chart schedules this object directly.
    pub const fn is_source(&self) -> bool {
        self.magicnumber & 0x10 != 0
    }

    /// Whether this object carries the chain extension fields.
    pub const fn is_chained(&self) -> bool {
        self.magicnumber & 0x08 != 0
    }

    /// Source note index for a reflected object, or `None` for a source object.
    pub fn source_index(&self) -> Option<usize> {
        (self.source >= 0).then_some(self.source as usize)
    }

    /// Following note index for a chained object, or `None` when the chain ends here.
    pub fn chain_next_index(&self) -> Option<usize> {
        (self.is_chained() && self.chainnextid >= 0).then_some(self.chainnextid as usize)
    }

    /// Preceding note index for a chained member, or `None` for chain roots and ordinary notes.
    pub fn chain_last_index(&self) -> Option<usize> {
        (self.is_chained() && self.chainlastid >= 0).then_some(self.chainlastid as usize)
    }
}

fn minus_one() -> i32 {
    -1
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

fn minus_one_i16() -> i16 {
    -1
}

/// One entry of the 36-byte event list. Arcade data has two kinds: `type` 3 changes the BPM to
/// `event`; `type` 4 only marks a time (its value is always 0 in the shipped data). Community files
/// written before this was known carry no `type`; they read as 0, which the runtime treats like 3.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BpmChange {
    #[serde(rename = "type", default)]
    pub kind: u16,
    pub id: u16,
    /// Time in milliseconds.
    pub time: i32,
    /// Absolute BPM.
    pub event: f64,
}

impl BpmChange {
    /// Whether this record uses one of the known community event encodings.
    pub const fn is_known(&self) -> bool {
        self.is_bpm_change() || self.is_time_marker()
    }

    /// Type 4 records mark a time without changing the current BPM.
    pub const fn is_time_marker(&self) -> bool {
        self.kind == 4
    }

    /// Type 3 records change the BPM. Older community files omit the extension key, which
    /// deserializes it as type 0 and has the same BPM-change meaning.
    pub const fn is_bpm_change(&self) -> bool {
        matches!(self.kind, 0 | 3)
    }
}

/// One point of a `Kind::SwitchLong` or `Kind::Slider` note. The community key `position` is stored
/// in `flags` and has dual meaning depending on the owning note's kind:
/// - For `Kind::SwitchLong`, it is the arcade 32-bit flags word: bit 0 draws the simultaneous-hit
///   ring, bit 1 selects the diagonal ring artwork (shipped charts use 0, 1 or 3).
/// - For `Kind::Slider`, it is the target bottom lane `0..=6` (read via [`SoPoint::slider_lane`]).
///
/// The field is named `flags` after the reference simulator while the community JSON key stays
/// `position`. `starttime` is the point's own appearance time; `flytime` is its flight time (in
/// SwitchLong data it matches the parent note's flight time).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SoPoint {
    pub noteid: u16,
    pub id: u16,
    #[serde(rename = "position")]
    pub flags: u16,
    pub starttime: i32,
    pub flytime: i32,
}

impl SoPoint {
    /// Target bottom lane `0..=6` when this point belongs to a `Kind::Slider` note.
    pub const fn slider_lane(&self) -> Option<u8> {
        if self.flags <= 6 {
            Some(self.flags as u8)
        } else {
            None
        }
    }

    /// Time the point arrives at the judge line, ms.
    pub const fn arrival_ms(&self) -> i32 {
        self.starttime.saturating_add(self.flytime)
    }
}

#[cfg(test)]
mod tests {
    use super::{BpmChange, Note, SoPoint};

    fn note(magicnumber: u8) -> Note {
        Note {
            starttime: 0,
            flytime: 0,
            id: 0,
            source: -1,
            numreflectnotes: 0,
            reflectnotes: Vec::new(),
            numalsoreflectednotes: 0,
            side: 0,
            istop: 0,
            kind: 0,
            lolength: 0,
            position: -1,
            isset: 0,
            magicnumber,
            param36: 0,
            chainlastid: -1,
            chainnextid: -1,
            chainid: 0,
            chaindeltatime: 0,
        }
    }

    #[test]
    fn note_magic_semantics_are_canonical() {
        let source = note(0x10);
        assert!(source.is_source());
        assert!(!source.is_chained());

        let chained = note(0x08);
        assert!(!chained.is_source());
        assert!(chained.is_chained());
    }

    #[test]
    fn note_structural_semantics_are_canonical() {
        let mut top = note(0);
        top.istop = 1;
        assert!(top.is_top());

        let mut reflected = note(0);
        reflected.source = 7;
        assert_eq!(reflected.source_index(), Some(7));

        let mut chained = note(0x08);
        chained.chainnextid = 9;
        assert_eq!(chained.chain_next_index(), Some(9));

        chained.chainnextid = -1;
        assert_eq!(chained.chain_next_index(), None);
    }

    fn event(kind: u16) -> BpmChange {
        BpmChange {
            kind,
            id: 0,
            time: 0,
            event: if kind == 4 { 0.0 } else { 120.0 },
        }
    }

    #[test]
    fn bpm_event_kind_semantics_are_canonical() {
        for kind in [0, 3] {
            let change = event(kind);
            assert!(change.is_known());
            assert!(change.is_bpm_change());
            assert!(!change.is_time_marker());
        }
        let marker = event(4);
        assert!(marker.is_known());
        assert!(!marker.is_bpm_change());
        assert!(marker.is_time_marker());
        assert!(!event(1).is_known());
    }

    #[test]
    fn so_point_lane_and_arrival_helpers() {
        let mut point = SoPoint {
            noteid: 0,
            id: 0,
            flags: 0,
            starttime: 1200,
            flytime: 300,
        };
        assert_eq!(point.slider_lane(), Some(0));
        point.flags = 6;
        assert_eq!(point.slider_lane(), Some(6));
        point.flags = 7;
        assert_eq!(point.slider_lane(), None);
        assert_eq!(point.arrival_ms(), 1500);
        point.starttime = i32::MAX - 10;
        point.flytime = 20;
        assert_eq!(point.arrival_ms(), i32::MAX);
    }
}

mod validate;
pub use validate::Problems;

impl Chart {
    /// Parse and validate a chart from JSON text.
    pub fn from_json(text: &str) -> Result<Chart, String> {
        let chart: Chart = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
        let problems = chart.validate();
        if problems.is_empty() {
            Ok(chart)
        } else {
            Err(format!("chart validation failed:\n{problems}"))
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        // The community files are pretty-printed with two spaces; output the same shape.
        serde_json::to_string_pretty(self)
    }

    /// Notes sorted by arrival time (stable by id), as the runtime consumes them.
    pub fn ordered_views(&self) -> Result<Vec<NoteView>, String> {
        let mut v: Vec<NoteView> = self
            .notes
            .iter()
            .enumerate()
            .map(|(i, n)| NoteView::from_note_for_format(i, n, self.format_type))
            .collect::<Result<_, _>>()?;
        v.sort_by_key(|n| (n.arrival_ms, n.id));
        Ok(v)
    }
}
