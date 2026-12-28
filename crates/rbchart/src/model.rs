//! Derived view of a note: what the judgement engine and the renderer actually need.
//!
//! The raw fields stay in [`crate::chart::Note`]; this module only interprets the ones whose meaning
//! is established (object kinds, sides, arrival time) and keeps everything it does not know verbatim.

use crate::chart::Note;

/// Object kind, `type` in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Bottom tap that bounces off the line.
    Tap = 0,
    /// Long note (hold).
    Long = 1,
    /// Sliding object (VOLZZA / RB plus `type = 2`): a bottom-lane polyline whose segments are
    /// defined by `SoPoint` lanes and arrival times, with a playable head and track points.
    /// Distinct from `Kind::Slide` (`3`), the Reflesia BigBang wide tap whose judgement is a
    /// single normal tap inside a wider rectangle.
    Slider = 2,
    /// Slide object (Reflesia BigBang wide bar); judgement is a normal tap inside a wider rectangle.
    Slide = 3,
    /// Switch long note (alternating release/press points), white-hard charts only.
    SwitchLong = 4,
}

impl Kind {
    pub fn from_code(code: u8) -> Option<Kind> {
        match code {
            0 => Some(Kind::Tap),
            1 => Some(Kind::Long),
            2 => Some(Kind::Slider),
            3 => Some(Kind::Slide),
            4 => Some(Kind::SwitchLong),
            _ => None,
        }
    }

    pub fn code(self) -> u8 {
        self as u8
    }

    /// Whether this object has a playable body after its head.
    pub const fn is_long(self) -> bool {
        matches!(self, Kind::Long | Kind::SwitchLong)
    }

    /// Whether this object is a `type = 2` sliding track note.
    pub const fn is_slider(self) -> bool {
        matches!(self, Kind::Slider)
    }

    /// Whether this object alternates contact at switch points.
    pub const fn is_switch_long(self) -> bool {
        matches!(self, Kind::SwitchLong)
    }

    /// Whether this object uses the slide-note presentation and timing marker.
    pub const fn is_slide(self) -> bool {
        matches!(self, Kind::Slide)
    }
}

#[cfg(test)]
mod tests {
    use super::Kind;

    #[test]
    fn note_kind_semantics_are_canonical() {
        assert!(!Kind::Tap.is_long());
        assert!(Kind::Long.is_long());
        assert!(Kind::SwitchLong.is_long());
        assert!(!Kind::Slider.is_long());
        assert!(!Kind::Slider.is_switch_long());
        assert!(Kind::Slider.is_slider());
        assert_eq!(Kind::from_code(2), Some(Kind::Slider));
        assert!(!Kind::Slide.is_slider());
        assert!(!Kind::Tap.is_slider());
        assert!(Kind::SwitchLong.is_switch_long());
        assert!(Kind::Slide.is_slide());
        assert!(!Kind::Long.is_switch_long());
    }
}

/// Chart half. Which half is local is a play-request parameter, not a property of the chart: the
/// runtime sets `+0x148 = chart_side != player_side`, and 0 marks the local player's objects
/// (verified runs use both values; see `docs/tech-profile.md` 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Zero = 0,
    One = 1,
}

impl Side {
    pub fn from_code(code: u8) -> Option<Side> {
        match code {
            0 => Some(Side::Zero),
            1 => Some(Side::One),
            _ => None,
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

/// A note plus everything that is a pure function of its fields.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteView {
    /// Index into [`crate::chart::Chart::notes`].
    pub index: usize,
    pub id: u16,
    pub kind: Kind,
    pub side: Side,
    /// Top objects bounce between the upper lanes instead of the bottom judge line.
    pub top: bool,
    /// Time the object arrives at the judge line, ms.
    pub arrival_ms: i32,
    /// Time the object appears, ms (may be negative: pre-roll).
    pub start_ms: i32,
    pub hold_ms: u16,
    /// Lane index 0..=6 for bottom objects, `None` for random-lane objects and top objects.
    pub lane: Option<u8>,
    /// Native vertical object (VO): fixed bottom lane, straight fall without a diagonal entry.
    pub vertical: bool,
    /// Top slot index 0..=2 for top objects.
    pub top_slot: Option<u8>,
    /// `magicnumber & 0x10`: source object scheduled by the chart (the others are reflections).
    pub source: bool,
    /// `source` field as an index into the notes array, for reflected objects.
    pub reflected_from: Option<u16>,
    /// `magicnumber & 0x08`: this note participates in a chain.
    pub chained: bool,
    /// Chain successor for chained notes (`magicnumber & 0x08`).
    pub chain_next: Option<u16>,
}

impl NoteView {
    /// Build the view of the note at `index` using the current format version.
    pub fn from_note(index: usize, n: &Note) -> Result<NoteView, String> {
        Self::from_note_for_format(index, n, crate::FORMAT_VERSION_CURRENT)
    }

    /// Build the view of the note at `index` with `format_type` position semantics.
    pub fn from_note_for_format(
        index: usize,
        n: &Note,
        format_type: u32,
    ) -> Result<NoteView, String> {
        let kind = Kind::from_code(n.kind)
            .ok_or_else(|| format!("note {index}: unknown kind {}", n.kind))?;
        let side = Side::from_code(n.side)
            .ok_or_else(|| format!("note {index}: unknown side {}", n.side))?;
        let top = n.is_top();
        let has_vertical_positions = crate::has_vertical_positions(format_type);
        // Bottom: `position` 0..=6 counts from the right, so the lane is 6 - position (the reflec
        // simulator's mapping and the arcade data agree). Top: position 0..=2 selects the slot.
        // Before v13 bottom positions carry no fixed lane (v11 writes 0 for random).
        let (lane, top_slot) = if top {
            (None, Some(n.position.clamp(0, 2) as u8))
        } else if !has_vertical_positions || n.position < 0 {
            (None, None)
        } else {
            (Some((6 - n.position).clamp(0, 6) as u8), None)
        };
        let vertical = has_vertical_positions
            && !top
            && matches!(kind, Kind::Tap | Kind::Long)
            && n.position >= 0
            && (n.isset & 2) == 0
            && n.source < 0;
        Ok(NoteView {
            index,
            id: n.id,
            kind,
            side,
            top,
            arrival_ms: n.starttime.saturating_add(n.flytime),
            start_ms: n.starttime,
            hold_ms: n.lolength,
            lane,
            vertical,
            top_slot,
            source: n.is_source(),
            reflected_from: n.source_index().map(|index| index as u16),
            chained: n.is_chained(),
            chain_next: n.chain_next_index().map(|index| index as u16),
        })
    }
}

#[cfg(test)]
mod view_tests {
    use super::{Kind, NoteView};
    use crate::chart::{Chart, Note};

    fn note(kind: u8, position: i16) -> Note {
        Note {
            starttime: 1000,
            flytime: 500,
            id: 0,
            source: -1,
            numreflectnotes: 0,
            reflectnotes: Vec::new(),
            numalsoreflectednotes: 0,
            side: 0,
            istop: 0,
            kind,
            lolength: if kind == 1 { 200 } else { 0 },
            position,
            isset: 0,
            magicnumber: 0,
            param36: 0,
            chainlastid: -1,
            chainnextid: -1,
            chainid: 0,
            chaindeltatime: 0,
        }
    }

    #[test]
    fn v11_bottom_positions_are_random_and_never_vertical() {
        for position in [0, 3, -1] {
            let n = note(0, position);
            let view = NoteView::from_note_for_format(0, &n, 11).unwrap();
            assert_eq!(view.lane, None);
            assert!(!view.vertical);
        }
        let top = Note {
            istop: 1,
            position: 1,
            ..note(0, 1)
        };
        let view = NoteView::from_note_for_format(0, &top, 11).unwrap();
        assert_eq!(view.top_slot, Some(1));
        assert_eq!(view.lane, None);
        assert!(!view.vertical);

        let chart = Chart {
            header: crate::HEADER_MAGIC,
            format_type: 11,
            startbpm: 120.0,
            length: 10_000,
            numnotes: 1,
            numbpmchanges: 0,
            numgeneratednotes: 0,
            numsopoints: 0,
            notes: vec![note(0, 0)],
            bpmchanges: Vec::new(),
            sopoints: Vec::new(),
        };
        let views = chart.ordered_views().unwrap();
        assert_eq!(views[0].lane, None);
        assert!(!views[0].vertical);
    }

    #[test]
    fn v13_and_v14_native_vertical_objects() {
        for format_type in [13, 14] {
            for position in 0..=6 {
                for kind in [0, 1] {
                    let n = note(kind, position);
                    let view = NoteView::from_note_for_format(0, &n, format_type).unwrap();
                    assert_eq!(view.lane, Some(6 - position as u8));
                    assert!(view.vertical);
                }
            }
            for position in 0..=6 {
                let slanted = Note {
                    isset: 2,
                    ..note(0, position)
                };
                assert!(
                    !NoteView::from_note_for_format(0, &slanted, format_type)
                        .unwrap()
                        .vertical
                );
            }
            let reflected = Note {
                source: 0,
                ..note(0, 3)
            };
            assert!(
                !NoteView::from_note_for_format(1, &reflected, format_type)
                    .unwrap()
                    .vertical
            );
            let top = Note {
                istop: 1,
                position: 1,
                ..note(0, 1)
            };
            assert!(
                !NoteView::from_note_for_format(0, &top, format_type)
                    .unwrap()
                    .vertical
            );
            let random = note(0, -1);
            let random_view = NoteView::from_note_for_format(0, &random, format_type).unwrap();
            assert_eq!(random_view.lane, None);
            assert!(!random_view.vertical);
            for kind in [Kind::Slider.code(), Kind::Slide.code()] {
                assert!(
                    !NoteView::from_note_for_format(0, &note(kind, 2), format_type)
                        .unwrap()
                        .vertical
                );
            }
        }
    }
}
