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
    /// Slide object; judgement is a normal tap inside a wider rectangle.
    Slide = 3,
    /// Switch long note (alternating release/press points), white-hard charts only.
    SwitchLong = 4,
}

impl Kind {
    pub fn from_code(code: u8) -> Option<Kind> {
        match code {
            0 => Some(Kind::Tap),
            1 => Some(Kind::Long),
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
    /// Build the view of the note at `index`.
    pub fn from_note(index: usize, n: &Note) -> NoteView {
        let kind = Kind::from_code(n.kind).expect("validated chart");
        let side = Side::from_code(n.side).expect("validated chart");
        let top = n.istop == 1;
        // Bottom: `position` 0..=6 counts from the right, so the lane is 6 - position (the reflec
        // simulator's mapping and the arcade data agree). Top: position 0..=2 selects the slot.
        let (lane, top_slot) = if top {
            (None, Some(n.position.clamp(0, 2) as u8))
        } else if n.position < 0 {
            (None, None)
        } else {
            (Some((6 - n.position).clamp(0, 6) as u8), None)
        };
        NoteView {
            index,
            id: n.id,
            kind,
            side,
            top,
            arrival_ms: n.starttime.saturating_add(n.flytime),
            start_ms: n.starttime,
            hold_ms: n.lolength,
            lane,
            top_slot,
            source: n.magicnumber & 0x10 != 0,
            reflected_from: if n.source >= 0 {
                Some(n.source as u16)
            } else {
                None
            },
            chained: n.magicnumber & 0x08 != 0,
            chain_next: if n.magicnumber & 0x08 != 0 && n.chainnextid >= 0 {
                Some(n.chainnextid as u16)
            } else {
                None
            },
        }
    }
}
