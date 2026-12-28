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
        if !crate::is_known_format_version(self.format_type) {
            p.push(format!(
                "format type {} is not a known chart version (11, 13, 14 or 20)",
                self.format_type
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
        let mut so_by_note = std::collections::HashMap::<usize, Vec<usize>>::new();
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
            // The loader resolves entries and route templates in array order: a reflection
            // source and a chain predecessor must already have their final slot, and a chain
            // successor must still be ahead of the current note. Forward or cyclic links leave
            // final_slot at -1 without a pixel position in the slot geometry.
            if n.source_index().is_some_and(|source| source >= i) {
                p.push(at(
                    "source",
                    format!("{} must refer to an earlier note", n.source),
                ));
            }
            if n.chain_last_index().is_some_and(|last| last >= i) {
                p.push(at(
                    "chainlastid",
                    format!("{} must refer to an earlier note", n.chainlastid),
                ));
            }
            if n.chain_next_index().is_some_and(|next| next <= i) {
                p.push(at(
                    "chainnextid",
                    format!("{} must refer to a later note", n.chainnextid),
                ));
            }
            if n.is_source() {
                generated += 1;
            }
            if kind == Some(Kind::SwitchLong) || kind == Some(Kind::Slider) {
                so_by_note.insert(i, Vec::new());
            }
            if kind == Some(Kind::Slider) {
                if n.istop != 0 {
                    p.push(at(
                        "istop",
                        "slider notes must be bottom objects (istop == 0)".to_string(),
                    ));
                }
                if !(0..=6).contains(&n.position) {
                    p.push(at(
                        "position",
                        format!("{} is not a bottom lane 0..=6 for a slider", n.position),
                    ));
                }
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
            let parent_kind = Kind::from_code(note.kind);
            if parent_kind != Some(Kind::SwitchLong) && parent_kind != Some(Kind::Slider) {
                p.push(format!(
                    "so point {i}: note {} has type {}, but so points belong to type 2 or type 4 objects",
                    s.noteid, note.kind
                ));
            }
            if parent_kind == Some(Kind::Slider) && s.slider_lane().is_none() {
                p.push(format!(
                    "so point {i}: slider position {} is not in 0..=6",
                    s.flags
                ));
            }
            if let Some(points) = so_by_note.get_mut(&(s.noteid as usize)) {
                points.push(i);
            }
            if s.flytime < 0 {
                p.push(format!("so point {i}: negative flytime {}", s.flytime));
            }
        }
        for (i, b) in self.bpmchanges.iter().enumerate() {
            // Times may be negative: a few shipped records sit in the pre-roll before 0 ms.
            if !b.is_known() {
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
        for (note_index, points) in &so_by_note {
            let n = &self.notes[*note_index];
            let is_slider = Kind::from_code(n.kind) == Some(Kind::Slider);
            let label = if is_slider { "slider" } else { "switch long" };
            if points.is_empty() {
                p.push(format!("{label} note {note_index} has no so point"));
            }
            let ids: Vec<u16> = points.iter().map(|&j| self.sopoints[j].id).collect();
            let mut sorted = ids.clone();
            sorted.sort_unstable();
            if sorted != ids {
                p.push(format!(
                    "so points of note {note_index} are not in id order: {ids:?}"
                ));
            }
            if is_slider {
                let mut prev_arrival = n.starttime.saturating_add(n.flytime);
                for &j in points {
                    let arrival = self.sopoints[j].arrival_ms();
                    if arrival <= prev_arrival {
                        p.push(format!(
                            "slider note {note_index}: so point arrival times must be strictly increasing ({arrival} is not after {prev_arrival})"
                        ));
                    }
                    prev_arrival = arrival;
                }
            }
        }

        p
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Chart, Note, SoPoint};

    fn note(id: u16, magic: u8) -> Note {
        Note {
            starttime: 0,
            flytime: 1000,
            id,
            source: -1,
            numreflectnotes: 0,
            reflectnotes: Vec::new(),
            numalsoreflectednotes: 0,
            side: 0,
            istop: 0,
            kind: 0,
            lolength: 0,
            position: 0,
            isset: 0,
            magicnumber: magic,
            param36: 0,
            chainlastid: -1,
            chainnextid: -1,
            chainid: 0,
            chaindeltatime: 0,
        }
    }

    fn chart(notes: Vec<Note>) -> Chart {
        Chart {
            header: 0,
            format_type: crate::FORMAT_VERSION_CURRENT,
            startbpm: 120.0,
            length: 60_000,
            numnotes: notes.len() as u32,
            numbpmchanges: 0,
            numgeneratednotes: notes.iter().filter(|note| note.is_source()).count() as u32,
            numsopoints: 0,
            notes,
            bpmchanges: Vec::new(),
            sopoints: Vec::new(),
        }
    }

    #[test]
    fn rejects_forward_reflection_and_chain_links() {
        let mut source = note(0, 0x10);
        source.source = 1;
        let mut chain = note(1, 0x08);
        chain.chainlastid = 1;
        chain.chainnextid = 0;
        let problems = chart(vec![source, chain]).validate();
        let text = problems.to_string();
        assert!(
            text.contains("source 1 must refer to an earlier note"),
            "{text}"
        );
        assert!(
            text.contains("chainlastid 1 must refer to an earlier note"),
            "{text}"
        );
        assert!(
            text.contains("chainnextid 0 must refer to a later note"),
            "{text}"
        );
    }

    #[test]
    fn accepts_backward_source_and_forward_chain_links() {
        let mut root = note(0, 0x10 | 0x08);
        root.chainnextid = 1;
        let mut member = note(1, 0x08);
        member.chainlastid = 0;
        let mut reflected = note(2, 0);
        reflected.source = 0;
        assert!(chart(vec![root, member, reflected]).validate().is_empty());
    }

    #[test]
    fn accepts_known_format_versions_and_rejects_unknown_ones() {
        for version in [11, 13, 14, 20] {
            let mut c = chart(Vec::new());
            c.format_type = version;
            assert!(
                c.validate().is_empty(),
                "version {version}: {}",
                c.validate()
            );
        }
        for version in [0, 10, 12, 15, 19, 21] {
            let mut c = chart(Vec::new());
            c.format_type = version;
            assert!(!c.validate().is_empty(), "version {version} accepted");
        }
    }

    fn so_point(id: u16, lane: u16, starttime: i32, flytime: i32) -> SoPoint {
        SoPoint {
            noteid: 0,
            id,
            flags: lane,
            starttime,
            flytime,
        }
    }

    fn slider_chart() -> Chart {
        let mut n = note(0, 0);
        n.kind = 2;
        n.position = 2;
        let mut c = chart(vec![n]);
        c.sopoints = vec![so_point(0, 5, 200, 1000), so_point(1, 0, 400, 1000)];
        c.numsopoints = c.sopoints.len() as u32;
        c
    }

    #[test]
    fn accepts_valid_single_and_multi_segment_sliders() {
        let mut single = slider_chart();
        single.sopoints.truncate(1);
        single.numsopoints = 1;
        assert!(single.validate().is_empty(), "{}", single.validate());

        let multi = slider_chart();
        assert!(multi.validate().is_empty(), "{}", multi.validate());
    }

    #[test]
    fn rejects_invalid_slider_shapes_and_points() {
        let mut cases: Vec<(&str, Chart)> = Vec::new();

        let mut c = slider_chart();
        c.notes[0].istop = 1;
        cases.push(("top slider", c));

        let mut c = slider_chart();
        c.notes[0].position = -1;
        cases.push(("negative position", c));

        let mut c = slider_chart();
        c.notes[0].position = 7;
        cases.push(("position 7", c));

        let mut c = slider_chart();
        c.notes[0].lolength = 100;
        cases.push(("nonzero lolength", c));

        let mut c = slider_chart();
        c.sopoints.clear();
        c.numsopoints = 0;
        cases.push(("missing so point", c));

        let mut c = slider_chart();
        c.sopoints[1].flags = 7;
        cases.push(("so point position 7", c));

        let mut c = slider_chart();
        c.sopoints[0].id = 1;
        c.sopoints[1].id = 0;
        cases.push(("so point ids out of order", c));

        let mut c = slider_chart();
        c.sopoints[1].starttime = 200; // arrival 1200 == first point arrival 1200
        cases.push(("equal consecutive arrivals", c));

        let mut c = slider_chart();
        c.sopoints[1].starttime = 100; // arrival 1100 < first point arrival 1200
        cases.push(("decreasing arrivals", c));

        let mut c = slider_chart();
        c.sopoints[0].starttime = 0; // arrival 1000 == parent arrival 1000
        cases.push(("first point at parent arrival", c));

        let mut c = slider_chart();
        c.sopoints[0].flytime = -1;
        cases.push(("negative so point flytime", c));

        let mut c = slider_chart();
        c.notes[0].kind = 0;
        cases.push(("so points on a tap note", c));

        for (name, c) in cases {
            assert!(!c.validate().is_empty(), "{name} passed validation");
        }
    }
}
