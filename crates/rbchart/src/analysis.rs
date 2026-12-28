//! Deterministic, chart-only difficulty features.
//!
//! These values describe chart structure. They are raw measurements, not official difficulty
//! ratings and are intentionally independent of a player's results or a song corpus.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::{Chart, Kind, NoteView};

const CHORD_TOLERANCE_MS: i32 = 10;
const PEAK_WINDOW_MS: i32 = 4_000;
const TIMELINE_BIN_MS: i32 = 1_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisBucket {
    pub start_ms: i32,
    pub end_ms: i32,
    pub count: u32,
    pub nps: f64,
    pub tap: u32,
    pub long: u32,
    pub slide: u32,
    pub slider: u32,
    pub switch_long: u32,
    pub max_concurrent: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartFeatures {
    pub schema_version: u16,
    pub algorithm_version: &'static str,
    pub length_ms: u32,
    pub note_count: usize,
    pub top_count: usize,
    pub side_counts: [usize; 2],
    pub peak_start_ms: i32,
    pub bpm_changes_ms: Vec<i32>,
    pub axes: BTreeMap<String, f64>,
    pub timeline: Vec<AnalysisBucket>,
    pub tags: Vec<String>,
}

pub const ALGORITHM_VERSION: &str = "chart-analysis-2";

/// Analyze one validated chart using the same derived note semantics as the runtime.
pub fn analyze_chart(chart: &Chart) -> Result<ChartFeatures, String> {
    let mut notes = chart.ordered_views()?;
    notes.sort_by_key(|note| (note.arrival_ms, note.id));
    let length_ms = chart.length.max(
        notes
            .iter()
            .map(|note| note.arrival_ms.max(0) as u32)
            .max()
            .unwrap_or(0),
    );
    if length_ms > 86_400_000 {
        return Err("chart exceeds the 24-hour analysis window".to_owned());
    }
    let seconds = if length_ms == 0 {
        1.0
    } else {
        f64::from(length_ms) / 1_000.0
    };
    let count = notes.len();

    let chord_groups = chord_groups(&notes);
    let chord_notes: usize = chord_groups
        .iter()
        .filter(|group| group.len() >= 2)
        .map(Vec::len)
        .sum();
    let (peak, peak_start_ms) = peak_density(&notes);
    let same_side_ratio = same_side_ratio(&notes);
    let long_count = notes.iter().filter(|note| note.kind == Kind::Long).count();
    let switch_count = notes
        .iter()
        .filter(|note| note.kind == Kind::SwitchLong)
        .count();
    let movement = movement_score(&notes);
    let bpm_change_count = chart
        .bpmchanges
        .iter()
        .filter(|change| change.is_bpm_change())
        .count();
    let timeline = timeline(&notes, length_ms);
    let visual_load = f64::from(
        timeline
            .iter()
            .map(|bin| bin.max_concurrent)
            .max()
            .unwrap_or_default(),
    );
    let top_count = notes.iter().filter(|note| note.top).count();
    let blue = notes.iter().filter(|note| note.side.index() == 1).count();

    let mut axes = BTreeMap::new();
    axes.insert("volume".to_owned(), count as f64 / seconds);
    axes.insert("peak".to_owned(), peak);
    axes.insert(
        "chord".to_owned(),
        if count == 0 {
            0.0
        } else {
            chord_notes as f64 / count as f64
        },
    );
    axes.insert("sameSideStream".to_owned(), same_side_ratio);
    axes.insert(
        "longSwitch".to_owned(),
        if count == 0 {
            0.0
        } else {
            (long_count + switch_count) as f64 / count as f64
        },
    );
    axes.insert("movement".to_owned(), movement);
    axes.insert("rhythmChanges".to_owned(), bpm_change_count as f64);
    axes.insert("visualLoad".to_owned(), visual_load);

    let mut tags = Vec::new();
    if peak >= 8.0 {
        tags.push("peak_density".to_owned());
    }
    if same_side_ratio >= 0.5 {
        tags.push("same_side_stream".to_owned());
    }
    if count > 0 && chord_notes as f64 / count as f64 >= 0.25 {
        tags.push("dense_chords".to_owned());
    }
    if count > 0 && (long_count + switch_count) as f64 / count as f64 >= 0.25 {
        tags.push("long_segments".to_owned());
    }
    if bpm_change_count > 0 {
        tags.push("bpm_changes".to_owned());
    }

    if top_count > count / 2 {
        tags.push("top_majority".to_owned());
    }
    Ok(ChartFeatures {
        top_count,
        side_counts: [count - blue, blue],
        peak_start_ms,
        bpm_changes_ms: chart
            .bpmchanges
            .iter()
            .filter(|change| change.is_bpm_change())
            .map(|change| change.time)
            .collect(),
        schema_version: 1,
        algorithm_version: ALGORITHM_VERSION,
        length_ms,
        note_count: count,
        axes,
        timeline,
        tags,
    })
}

/// Percentile ranks against a supplied chart corpus; missing or undersized corpora stay absent.
pub fn normalize_percentiles(
    features: &ChartFeatures,
    corpus: &[ChartFeatures],
) -> Option<BTreeMap<String, u8>> {
    const MIN_CORPUS_SIZE: usize = 4;
    if corpus.len() < MIN_CORPUS_SIZE {
        return None;
    }
    let normalized = features
        .axes
        .iter()
        .filter_map(|(axis, value)| {
            let values: Vec<_> = corpus
                .iter()
                .filter_map(|chart| chart.axes.get(axis).copied())
                .filter(|value| value.is_finite())
                .collect();
            if values.len() < MIN_CORPUS_SIZE {
                return None;
            }
            let less = values.iter().filter(|sample| **sample < *value).count();
            let equal = values.iter().filter(|sample| **sample == *value).count();
            let rank = if values.len() == 1 {
                50.0
            } else {
                (less as f64 + equal.saturating_sub(1) as f64 / 2.0) / (values.len() - 1) as f64
                    * 100.0
            };
            Some((axis.clone(), rank.round().clamp(0.0, 100.0) as u8))
        })
        .collect();
    Some(normalized)
}

fn chord_groups(notes: &[NoteView]) -> Vec<Vec<&NoteView>> {
    let mut groups: Vec<Vec<&NoteView>> = Vec::new();
    for note in notes {
        if let Some(group) = groups.last_mut() {
            if note.arrival_ms.saturating_sub(group[0].arrival_ms) <= CHORD_TOLERANCE_MS {
                group.push(note);
                continue;
            }
        }
        groups.push(vec![note]);
    }
    groups
}

fn peak_density(notes: &[NoteView]) -> (f64, i32) {
    let (mut end, mut peak, mut start) = (0, 0, 0);
    for (index, note) in notes.iter().enumerate() {
        while end < notes.len()
            && i64::from(notes[end].arrival_ms) - i64::from(note.arrival_ms)
                < i64::from(PEAK_WINDOW_MS)
        {
            end += 1;
        }
        if end - index > peak {
            peak = end - index;
            start = note.arrival_ms;
        }
    }
    (peak as f64 / (f64::from(PEAK_WINDOW_MS) / 1_000.0), start)
}

fn same_side_ratio(notes: &[NoteView]) -> f64 {
    if notes.len() < 2 {
        return 0.0;
    }
    let same = notes
        .windows(2)
        .filter(|pair| pair[0].side == pair[1].side)
        .count();
    same as f64 / (notes.len() - 1) as f64
}

fn movement_score(notes: &[NoteView]) -> f64 {
    let mut total = 0.0;
    let mut transitions = 0usize;
    for pair in notes.windows(2) {
        let left = slot(&pair[0]);
        let right = slot(&pair[1]);
        if let (Some(left), Some(right)) = (left, right) {
            total += (left - right).unsigned_abs() as f64;
            transitions += 1;
        }
    }
    if transitions == 0 {
        0.0
    } else {
        total / transitions as f64
    }
}

fn slot(note: &NoteView) -> Option<i32> {
    if note.top {
        note.top_slot.map(i32::from)
    } else {
        note.lane.map(i32::from)
    }
}

fn timeline(notes: &[NoteView], length_ms: u32) -> Vec<AnalysisBucket> {
    let bins = (length_ms as i32 / TIMELINE_BIN_MS).saturating_add(1) as usize;
    let mut buckets = (0..bins)
        .map(|index| AnalysisBucket {
            start_ms: index as i32 * TIMELINE_BIN_MS,
            end_ms: (index as i32 + 1) * TIMELINE_BIN_MS,
            count: 0,
            nps: 0.0,
            tap: 0,
            long: 0,
            slide: 0,
            slider: 0,
            switch_long: 0,
            max_concurrent: 0,
        })
        .collect::<Vec<_>>();
    let mut starts: Vec<_> = notes.iter().map(|note| note.start_ms).collect();
    starts.sort_unstable();
    let (mut entered, mut finished) = (0, 0);
    for note in notes {
        while entered < starts.len() && starts[entered] <= note.arrival_ms {
            entered += 1;
        }
        while finished < notes.len() && notes[finished].arrival_ms < note.arrival_ms {
            finished += 1;
        }
        let index = (note.arrival_ms.max(0) / TIMELINE_BIN_MS) as usize;
        let Some(bucket) = buckets.get_mut(index) else {
            continue;
        };
        bucket.count += 1;
        match note.kind {
            Kind::Tap => bucket.tap += 1,
            Kind::Long => bucket.long += 1,
            Kind::Slide => bucket.slide += 1,
            Kind::Slider => bucket.slider += 1,
            Kind::SwitchLong => bucket.switch_long += 1,
        }
        bucket.max_concurrent = bucket
            .max_concurrent
            .max(entered.saturating_sub(finished) as u32);
    }
    for bucket in &mut buckets {
        let seconds = f64::from((bucket.end_ms - bucket.start_ms).max(1)) / 1_000.0;
        bucket.nps = f64::from(bucket.count) / seconds;
    }
    buckets
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BpmChange, Chart, Note};

    fn note(id: u16, kind: u8, side: u8, position: i16, starttime: i32) -> Note {
        Note {
            starttime,
            flytime: 0,
            id,
            source: -1,
            numreflectnotes: 0,
            reflectnotes: Vec::new(),
            numalsoreflectednotes: 0,
            side,
            istop: 0,
            kind,
            lolength: if kind == 1 { 100 } else { 0 },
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

    fn chart(notes: Vec<Note>) -> Chart {
        Chart {
            header: 0,
            format_type: crate::FORMAT_VERSION_CURRENT,
            startbpm: 120.0,
            length: 8_000,
            numnotes: notes.len() as u32,
            numbpmchanges: 1,
            numgeneratednotes: 0,
            numsopoints: 0,
            notes,
            bpmchanges: vec![BpmChange {
                kind: 3,
                id: 0,
                time: 2_000,
                event: 180.0,
            }],
            sopoints: Vec::new(),
        }
    }

    #[test]
    fn empty_chart_has_finite_zero_features() {
        let features = analyze_chart(&chart(Vec::new())).unwrap();
        assert_eq!(features.note_count, 0);
        assert!(features
            .axes
            .values()
            .all(|value| value.is_finite() && *value >= 0.0));
    }

    #[test]
    fn analysis_counts_chords_types_peak_and_bpm_changes() {
        let features = analyze_chart(&chart(vec![
            note(0, 0, 0, 0, 0),
            note(1, 1, 0, 1, 5),
            note(2, 3, 1, 2, 2_000),
            note(3, 4, 1, 1, 3_000),
        ]))
        .unwrap();
        assert_eq!(features.note_count, 4);
        assert_eq!(features.axes["longSwitch"], 0.5);
        assert_eq!(features.axes["chord"], 0.5);
        assert_eq!(features.axes["rhythmChanges"], 1.0);
        assert_eq!(features.peak_start_ms, 0);
        assert_eq!(features.timeline[0].tap, 1);
        assert_eq!(features.timeline[0].long, 1);

        let mut with_slider = chart(vec![note(0, 2, 0, 2, 1_000)]);
        with_slider.sopoints = vec![crate::SoPoint {
            noteid: 0,
            id: 0,
            flags: 3,
            starttime: 100,
            flytime: 500,
        }];
        with_slider.numsopoints = 1;
        let slider_features = analyze_chart(&with_slider).unwrap();
        assert_eq!(slider_features.timeline[1].count, 1);
        assert_eq!(slider_features.timeline[1].slider, 1);
        assert_eq!(slider_features.timeline[1].switch_long, 0);
        assert!(features.tags.contains(&"dense_chords".to_owned()));
    }

    #[test]
    fn timeline_uses_full_bins_for_notes_at_the_song_end() {
        let mut chart = chart(vec![note(0, 0, 0, 0, 1_000)]);
        chart.length = 1_000;
        let features = analyze_chart(&chart).unwrap();
        assert_eq!(features.timeline[1].start_ms, 1_000);
        assert_eq!(features.timeline[1].end_ms, 2_000);
        assert_eq!(features.timeline[1].count, 1);
        assert_eq!(features.timeline[1].nps, 1.0);
    }

    #[test]
    fn percentile_normalization_uses_ties_and_requires_a_small_corpus() {
        let chart = |volume| ChartFeatures {
            top_count: 0,
            side_counts: [0; 2],
            peak_start_ms: 0,
            bpm_changes_ms: vec![],
            schema_version: 1,
            algorithm_version: ALGORITHM_VERSION,
            length_ms: 1_000,
            note_count: 1,
            axes: BTreeMap::from([("volume".to_owned(), volume)]),
            timeline: Vec::new(),
            tags: Vec::new(),
        };
        assert!(
            normalize_percentiles(&chart(2.0), &[chart(1.0), chart(3.0), chart(2.0)]).is_none()
        );
        let corpus = [chart(1.0), chart(2.0), chart(2.0), chart(3.0)];
        assert_eq!(
            normalize_percentiles(&chart(2.0), &corpus).unwrap()["volume"],
            50
        );
        assert_eq!(
            normalize_percentiles(&chart(4.0), &corpus).unwrap()["volume"],
            100
        );
    }
}
