//! Summary of a chart for the viewer UI.

use rbchart::{Chart, Kind};
use serde::Serialize;

/// Note counts by kind. The chart validator rejects other kinds, so the five fields cover every
/// note in a loaded chart.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct KindCounts {
    pub tap: usize,
    pub long: usize,
    pub slider: usize,
    pub slide: usize,
    pub switch_long: usize,
}

impl KindCounts {
    pub fn total(&self) -> usize {
        self.tap + self.long + self.slider + self.slide + self.switch_long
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
    pub fn from_chart(chart: &Chart) -> Result<ChartInfo, String> {
        let mut kinds = KindCounts::default();
        let mut sides = [0usize; 2];
        let (mut top, mut sources, mut reflected, mut chained, mut random_lane) = (0, 0, 0, 0, 0);
        let mut min_bpm = chart.startbpm;
        let mut max_bpm = chart.startbpm;
        let mut first_note_ms = i32::MAX;
        let mut last_note_ms = i32::MIN;
        let mut bpm_changes = 0;
        let mut time_markers = 0;

        for note in chart.ordered_views()? {
            match note.kind {
                Kind::Tap => kinds.tap += 1,
                Kind::Long => kinds.long += 1,
                Kind::Slider => kinds.slider += 1,
                Kind::Slide => kinds.slide += 1,
                Kind::SwitchLong => kinds.switch_long += 1,
            }
            sides[note.side.index()] += 1;
            top += usize::from(note.top);
            sources += usize::from(note.source);
            reflected += usize::from(note.reflected_from.is_some());
            chained += usize::from(note.chained);
            random_lane += usize::from(!note.top && note.lane.is_none());
            first_note_ms = first_note_ms.min(note.start_ms);
            last_note_ms = last_note_ms.max(note.arrival_ms);
        }
        for point in &chart.sopoints {
            if chart.notes.get(usize::from(point.noteid)).is_some() {
                last_note_ms = last_note_ms.max(point.starttime.saturating_add(point.flytime));
            }
        }
        for change in &chart.bpmchanges {
            if change.is_time_marker() {
                time_markers += 1;
            } else if change.is_bpm_change() {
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
        let has_switch_long = kinds.switch_long != 0;

        Ok(ChartInfo {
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
            has_switch_long,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::KindCounts;

    #[test]
    fn kind_counts_total_includes_sliders() {
        let counts = KindCounts {
            tap: 1,
            long: 2,
            slider: 3,
            slide: 4,
            switch_long: 5,
        };
        assert_eq!(counts.total(), 15);
    }
}
