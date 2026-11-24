//! The community chart JSON: serde types and a strict loader.
//!
//! Field names and semantics follow the `.ply` record layout (see `docs/chart-format.md`):
//! times are milliseconds relative to song start, `side` 0/1 is the chart half, `type` is the object
//! kind, `magicnumber` a bit flag (0x08 chained extension, 0x10 source object, 0x20 reflection list
//! non-empty, 0x04 both sides, 0x02 top+long+sim, 0x01 sim).

use serde::{Deserialize, Serialize};

use crate::model::{Kind, NoteView, Side};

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

/// One object. `position` is -1 for the random-lane objects; `source` is -1 (or absent in some old
/// charts) for the source objects; the chain fields only carry data when `magicnumber & 0x08`.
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

/// One point of a switch long note. The community key `position` holds the arcade record's 32-bit
/// flags word (0, 1 or 3 in the shipped data; the reference simulator named it `position` before the
/// layout was known, and the key name is kept so community files stay readable). `starttime` is the
/// point's own appearance time, `flytime` its parent note's.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SoPoint {
    pub noteid: u16,
    pub id: u16,
    #[serde(rename = "position")]
    pub flags: u16,
    pub starttime: i32,
    pub flytime: i32,
}

/// Everything that is wrong with a chart, collected so a tool can report all of it at once.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Problems(pub Vec<String>);

impl Problems {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn push(&mut self, msg: String) {
        self.0.push(msg);
    }
}

impl std::fmt::Display for Problems {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for p in &self.0 {
            writeln!(f, "- {p}")?;
        }
        Ok(())
    }
}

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

    pub fn to_json(&self) -> String {
        // The community files are pretty-printed with two spaces; output the same shape.
        serde_json::to_string_pretty(self).expect("chart serialisation cannot fail")
    }

    /// All consistency checks the runtime relies on. Anything the format cannot represent is reported
    /// instead of being guessed.
    pub fn validate(&self) -> Problems {
        let mut p = Problems::default();
        if self.format_type != crate::FORMAT_VERSION_CURRENT
            && self.format_type != crate::FORMAT_VERSION_OLD
        {
            p.push(format!(
                "format type {} is not a known chart version ({} or {})",
                self.format_type,
                crate::FORMAT_VERSION_CURRENT,
                crate::FORMAT_VERSION_OLD
            ));
        }
        if self.numnotes as usize != self.notes.len() {
            p.push(format!(
                "numnotes {} does not match {} notes",
                self.numnotes,
                self.notes.len()
            ));
        }
        if self.numbpmchanges as usize != self.bpmchanges.len() {
            p.push(format!(
                "numbpmchanges {} does not match {} entries",
                self.numbpmchanges,
                self.bpmchanges.len()
            ));
        }
        if self.numsopoints as usize != self.sopoints.len() {
            p.push(format!(
                "numsopoints {} does not match {} entries",
                self.numsopoints,
                self.sopoints.len()
            ));
        }
        if !(self.startbpm.is_finite() && self.startbpm > 0.0) {
            p.push(format!(
                "startbpm {} is not a positive finite number",
                self.startbpm
            ));
        }

        let mut generated = 0u32;
        let mut so_by_note = std::collections::HashMap::<u16, Vec<u16>>::new();
        for (i, n) in self.notes.iter().enumerate() {
            let at = |what: &str, msg: String| format!("note {i} (id {}): {what} {msg}", n.id);
            if n.id as usize != i {
                p.push(at(
                    "id",
                    format!(
                        "{} is not the array index; id-to-index translation is not implemented",
                        n.id
                    ),
                ));
            }
            if Kind::from_code(n.kind).is_none() {
                p.push(at("type", format!("{} is not a known object kind", n.kind)));
            }
            if Side::from_code(n.side).is_none() {
                p.push(at("side", format!("{} is not 0 or 1", n.side)));
            }
            if n.istop > 1 {
                p.push(at("istop", format!("{} is not 0 or 1", n.istop)));
            }
            if n.flytime < 0 {
                p.push(at("flytime", format!("{} is negative", n.flytime)));
            }
            if n.numreflectnotes as usize != n.reflectnotes.len() {
                p.push(at(
                    "reflectnotes",
                    format!(
                        "numreflectnotes {} but {} ids",
                        n.numreflectnotes,
                        n.reflectnotes.len()
                    ),
                ));
            }
            for r in &n.reflectnotes {
                if *r as usize >= self.notes.len() {
                    p.push(at("reflectnotes", format!("id {r} is out of range")));
                }
            }
            for (field, value) in [
                ("source", n.source),
                ("chainlastid", n.chainlastid),
                ("chainnextid", n.chainnextid),
            ] {
                if value != -1 && (value < 0 || value as usize >= self.notes.len()) {
                    p.push(at(field, format!("{value} is neither -1 nor a note index")));
                }
            }
            if n.magicnumber & 0x10 != 0 {
                generated += 1;
            }
            if n.kind == 4 {
                so_by_note.insert(n.id, Vec::new());
            }
            // Type 1 long notes carry their length in `lolength`; in the shipped data every other kind
            // (including the switch long notes, whose length is implied by their points) has 0.
            match Kind::from_code(n.kind) {
                Some(Kind::Long) if n.lolength == 0 => {
                    p.push(at("lolength", "long object with zero length".to_string()))
                }
                Some(k) if k != Kind::Long && n.lolength != 0 => p.push(at(
                    "lolength",
                    format!("{k:?} object has length {}", n.lolength),
                )),
                _ => {}
            }
        }
        if generated != self.numgeneratednotes {
            p.push(format!(
                "numgeneratednotes {} but {generated} notes carry magic & 0x10",
                self.numgeneratednotes
            ));
        }

        for (i, s) in self.sopoints.iter().enumerate() {
            if s.noteid as usize >= self.notes.len() {
                p.push(format!("so point {i}: noteid {} is out of range", s.noteid));
                continue;
            }
            let note = &self.notes[s.noteid as usize];
            if note.kind != 4 {
                p.push(format!(
                    "so point {i}: note {} has type {}, but so points belong to type 4 objects",
                    s.noteid, note.kind
                ));
            }
            if let Some(ids) = so_by_note.get_mut(&s.noteid) {
                ids.push(s.id);
            }
            if s.flytime < 0 {
                p.push(format!("so point {i}: negative flytime {}", s.flytime));
            }
        }
        for (i, b) in self.bpmchanges.iter().enumerate() {
            // Times may be negative: a few shipped records sit in the pre-roll before 0 ms.
            if !matches!(b.kind, 0 | 3 | 4) {
                p.push(format!(
                    "bpm change {i}: type {} is not 3, 4 or unspecified",
                    b.kind
                ));
            }
            if b.kind == 4 && b.event != 0.0 {
                p.push(format!(
                    "bpm change {i}: type 4 is a time marker but carries a value ({})",
                    b.event
                ));
            }
            if !(b.event.is_finite() && b.event > 0.0) && b.kind != 4 {
                p.push(format!(
                    "bpm change {i}: event {} is not a positive finite BPM",
                    b.event
                ));
            }
        }
        for (noteid, ids) in &so_by_note {
            if ids.is_empty() {
                p.push(format!("switch long note {noteid} has no so point"));
            }
            let mut sorted = ids.clone();
            sorted.sort_unstable();
            if sorted != *ids {
                p.push(format!(
                    "so points of note {noteid} are not in id order: {ids:?}"
                ));
            }
        }

        p
    }

    /// Notes sorted by arrival time (stable by id), as the runtime consumes them.
    pub fn ordered_views(&self) -> Vec<NoteView> {
        let mut v: Vec<NoteView> = self
            .notes
            .iter()
            .enumerate()
            .map(|(i, n)| NoteView::from_note(i, n))
            .collect();
        v.sort_by_key(|n| (n.arrival_ms, n.id));
        v
    }
}
