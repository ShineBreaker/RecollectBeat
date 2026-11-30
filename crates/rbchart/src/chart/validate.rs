//! Strict chart consistency validation.
//!
//! This module owns the error collection and the rules required before runtime loading.

use super::Chart;
use crate::model::{Kind, Side};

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
            let kind = Kind::from_code(n.kind);
            if kind.is_none() {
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
            if kind == Some(Kind::SwitchLong) {
                so_by_note.insert(n.id, Vec::new());
            }
            // Type 1 long notes carry their length in `lolength`; in the shipped data every other kind
            // (including the switch long notes, whose length is implied by their points) has 0.
            match kind {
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
            if Kind::from_code(note.kind) != Some(Kind::SwitchLong) {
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
            if b.is_time_marker() && b.event != 0.0 {
                p.push(format!(
                    "bpm change {i}: type 4 is a time marker but carries a value ({})",
                    b.event
                ));
            }
            if !(b.event.is_finite() && b.event > 0.0) && !b.is_time_marker() {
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
}
