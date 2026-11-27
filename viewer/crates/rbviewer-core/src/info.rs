//! Summary of a chart for the viewer UI.

use rbchart::{Chart, Kind};
use serde::Serialize;

/// Note counts by kind. The chart validator rejects other kinds, so the four fields cover every
/// note in a loaded chart.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct KindCounts {
    pub tap: usize,
    pub long: usize,
    pub slide: usize,
    pub switch_long: usize,
}

impl KindCounts {
    pub fn total(&self) -> usize {
        self.tap + self.long + self.slide + self.switch_long
    }
}

/// Facts the sidebar shows. Every field is read from the validated chart; nothing is estimated.
#[derive(Debug, Clone, Serialize)]
pub struct ChartInfo {
    pub format_type: u32,
    pub start_bpm: f64,
    pub length_ms: u32,
    pub notes: usize,
    pub bpm_changes: usize,
    pub time_markers: usize,
    pub so_points: usize,
    pub kinds: KindCounts,
    /// Notes on chart side 0 / 1.
    pub sides: [usize; 2],
    pub top: usize,
    pub sources: usize,
    pub reflected: usize,
    pub chained: usize,
    pub random_lane: usize,
    pub min_bpm: f64,
    pub max_bpm: f64,
    pub first_note_ms: i32,
    pub last_note_ms: i32,
    /// Type 4 (switch long) is present. The simulation implements its body from a single-source
    /// description; no verified arcade run contains one.
    pub has_switch_long: bool,
}

impl ChartInfo {
    pub fn from_chart(chart: &Chart) -> ChartInfo {
        let mut kinds = KindCounts::default();
        let mut sides = [0usize; 2];
        let (mut top, mut sources, mut reflected, mut chained, mut random_lane) = (0, 0, 0, 0, 0);
        let mut min_bpm = chart.startbpm;
        let mut max_bpm = chart.startbpm;
        let mut first_note_ms = i32::MAX;
        let mut last_note_ms = i32::MIN;
        let mut bpm_changes = 0;
        let mut time_markers = 0;

        for note in &chart.notes {
            match Kind::from_code(note.kind) {
                Some(Kind::Tap) => kinds.tap += 1,
                Some(Kind::Long) => kinds.long += 1,
                Some(Kind::Slide) => kinds.slide += 1,
                Some(Kind::SwitchLong) => kinds.switch_long += 1,
                None => {}
            }
            sides[usize::from(note.side)] += 1;
            top += usize::from(note.istop == 1);
            sources += usize::from(note.magicnumber & 0x10 != 0);
            reflected += usize::from(note.source != -1);
            chained += usize::from(note.magicnumber & 0x08 != 0);
            random_lane += usize::from(note.istop == 0 && note.position < 0);
            first_note_ms = first_note_ms.min(note.starttime);
            last_note_ms = last_note_ms.max(note.starttime.saturating_add(note.flytime));
        }
        for point in &chart.sopoints {
            if let Some(note) = chart.notes.get(usize::from(point.noteid)) {
                let _ = note;
                last_note_ms = last_note_ms.max(point.starttime.saturating_add(point.flytime));
            }
        }
        for change in &chart.bpmchanges {
            if change.kind == 4 {
                time_markers += 1;
            } else {
                bpm_changes += 1;
                if change.event.is_finite() && change.event > 0.0 {
                    min_bpm = min_bpm.min(change.event);
                    max_bpm = max_bpm.max(change.event);
                }
            }
        }
        if first_note_ms == i32::MAX {
            first_note_ms = 0;
        }
        if last_note_ms == i32::MIN {
            last_note_ms = chart.length as i32;
        }

        ChartInfo {
            format_type: chart.format_type,
            start_bpm: chart.startbpm,
            length_ms: chart.length,
            notes: chart.notes.len(),
            bpm_changes,
            time_markers,
            so_points: chart.sopoints.len(),
            kinds,
            sides,
            top,
            sources,
            reflected,
            chained,
            random_lane,
            min_bpm,
            max_bpm,
            first_note_ms,
            last_note_ms,
            has_switch_long: chart.notes.iter().any(|n| n.kind == 4),
        }
    }
}
