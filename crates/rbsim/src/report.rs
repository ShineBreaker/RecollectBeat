//! Compact, deterministic run summaries derived from the simulation's existing state and log.

use std::collections::BTreeMap;

use rbchart::{Chart, Kind, NoteView};
use serde::Serialize;

use crate::{EventKind, Grade, JudgementEvent, PlayerState, ResultRate};

const SECTION_MS: i32 = 8_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CounterSummary {
    pub just: u32,
    pub great: u32,
    pub good: u32,
    pub keep: u32,
    pub miss: u32,
}

impl CounterSummary {
    fn add(&mut self, grade: Grade) {
        match grade {
            Grade::Just => self.just += 1,
            Grade::Great => self.great += 1,
            Grade::Good => self.good += 1,
            Grade::Keep => self.keep += 1,
            Grade::Miss => self.miss += 1,
        }
    }

    fn total(self) -> u32 {
        self.just + self.great + self.good + self.keep + self.miss
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSection {
    pub start_ms: i32,
    pub end_ms: i32,
    pub events: u32,
    pub lost_weight: u32,
    pub accuracy: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankGap {
    pub next_rank: String,
    pub next_basis_points: u16,
    pub weight_needed: u32,
    pub great_to_just: Option<u32>,
    pub good_to_just: Option<u32>,
    pub miss_to_just: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LossMark {
    pub arrival_ms: i32,
    pub grade: &'static str,
    pub note_id: u16,
    pub event_kind: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    pub algorithm_version: &'static str,
    pub length_ms: u32,
    pub losses: Vec<LossMark>,
    pub schema_version: u16,
    pub player_index: u8,
    pub autoplay: bool,
    pub score: i32,
    pub score_multiplier: f64,
    pub achievement_basis_points: u16,
    pub rank: String,
    pub max_combo: u32,
    pub judgement_units: u32,
    pub reflec_launches: u32,
    pub reflec_limit: u32,
    pub gauge: i32,
    pub life: i32,
    pub counters: CounterSummary,
    pub timing_buckets: [u32; 8],
    pub by_note_kind: [CounterSummary; 4],
    pub by_side: [CounterSummary; 2],
    pub by_position: [CounterSummary; 2],
    pub sections: Vec<RunSection>,
    pub loss_by_section: Vec<usize>,
    pub rank_gap: Option<RankGap>,
}

#[derive(Default)]
struct SectionWork {
    max_weight: u32,
    events: u32,
    lost_weight: u32,
}

impl RunReport {
    /// Build a report for one simulation player. Side and top/bottom grouping come from each
    /// referenced chart note, independent of the player's local/opponent index.
    pub fn build(
        chart: &Chart,
        state: &PlayerState,
        events: &[JudgementEvent],
        player_index: u8,
        judgement_units: u32,
        autoplay: bool,
        score_multiplier: f64,
    ) -> Result<Self, String> {
        if player_index > 1 {
            return Err("player_index must be 0 or 1".to_owned());
        }
        let mut full_weight_misses = 0;
        let mut losses = Vec::new();
        let mut length_ms = chart.length;

        let mut by_note_kind = [CounterSummary::default(); 4];
        let mut by_side = [CounterSummary::default(); 2];
        let mut by_position = [CounterSummary::default(); 2];
        let mut sections = BTreeMap::<i32, SectionWork>::new();
        let mut event_counters = CounterSummary::default();
        for event in events.iter().filter(|event| event.player == player_index) {
            let note = chart
                .notes
                .get(event.note_index)
                .ok_or_else(|| format!("unknown note {}", event.note_index))?;
            let view = NoteView::from_note(event.note_index, note)?;
            let kind = view.kind;
            let side = view.side.index();
            event_counters.add(event.grade);
            length_ms = length_ms.max(view.arrival_ms.max(0) as u32);
            if matches!(event.grade, Grade::Great | Grade::Good | Grade::Miss) {
                losses.push(LossMark {
                    arrival_ms: view.arrival_ms.max(0),
                    grade: event.grade.as_str(),
                    note_id: event.note_id,
                    event_kind: event.kind.as_str(),
                });
            }
            by_note_kind[kind_index(kind)].add(event.grade);
            by_side[side].add(event.grade);
            by_position[usize::from(view.top)].add(event.grade);

            let section_start = view.arrival_ms.max(0) / SECTION_MS * SECTION_MS;
            let section = sections.entry(section_start).or_default();
            section.events += 1;
            let max_weight: u32 = match event.kind {
                EventKind::TickKeep
                | EventKind::TickMiss
                | EventKind::TailKeep
                | EventKind::TailMiss => 1,
                _ => 6,
            };
            if max_weight == 6 && event.grade == Grade::Miss {
                full_weight_misses += 1;
            }
            section.max_weight += max_weight;
            section.lost_weight += max_weight
                .checked_sub(event.grade.score_value() as u32)
                .ok_or_else(|| format!("invalid grade on note {}", event.note_index))?;
        }

        let counters = CounterSummary {
            just: state.counters[0],
            great: state.counters[1],
            good: state.counters[2],
            keep: state.counters[3],
            miss: state.counters[4],
        };
        if event_counters != counters {
            return Err(format!(
                "player {player_index} judgement log has {} events but player state has {}",
                event_counters.total(),
                counters.total()
            ));
        }
        if state.buckets.iter().sum::<u32>() != counters.total() {
            return Err("timing bucket total does not match judgement counters".to_owned());
        }

        let section_values: Vec<_> = sections
            .into_iter()
            .map(|(start_ms, section)| RunSection {
                start_ms,
                end_ms: start_ms.saturating_add(SECTION_MS),
                events: section.events,
                lost_weight: section.lost_weight,
                accuracy: 1.0 - section.lost_weight as f32 / section.max_weight as f32,
            })
            .collect();
        let mut loss_by_section: Vec<usize> = (0..section_values.len())
            .filter(|&index| section_values[index].lost_weight > 0)
            .collect();
        loss_by_section.sort_by_key(|&index| {
            (
                std::cmp::Reverse(section_values[index].lost_weight),
                section_values[index].start_ms,
            )
        });
        loss_by_section.truncate(3);

        let rate = ResultRate::from_achievement(state.achievement());
        Ok(Self {
            schema_version: 2,
            algorithm_version: "run-report-1",
            length_ms,
            losses,
            player_index,
            autoplay,
            score: state.score_target(),
            score_multiplier,
            achievement_basis_points: rate.basis_points(),
            rank: rate.rank_name().to_owned(),
            max_combo: state.max_combo,
            judgement_units,
            reflec_launches: state.reflec_launches,
            reflec_limit: state.reflec_limit,
            gauge: state.gauge,
            life: state.life.display(),
            counters,
            timing_buckets: state.buckets,
            by_note_kind,
            by_side,
            by_position,
            sections: section_values,
            loss_by_section,
            rank_gap: rank_gap(state, full_weight_misses),
        })
    }
}

fn kind_index(kind: Kind) -> usize {
    match kind {
        Kind::Tap => 0,
        Kind::Long => 1,
        // Slider temporarily shares the slide bucket in run reports.
        Kind::Slide | Kind::Slider => 2,
        Kind::SwitchLong => 3,
    }
}

fn rank_gap(state: &PlayerState, full_weight_misses: u32) -> Option<RankGap> {
    let next = ResultRate::from_achievement(state.achievement()).next_rank()?;
    let max_weight = state.max_weight;
    if max_weight == 0 {
        return None;
    }

    let mut low = state.earned_weight();
    let mut high = max_weight;
    while low < high {
        let middle = low + (high - low) / 2;
        let achievement = middle as f32 / max_weight as f32;
        if ResultRate::from_achievement(achievement).basis_points() >= next.basis_points() {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    let weight_needed = low.saturating_sub(state.earned_weight());
    let upgrades = |gain, available| {
        let count = weight_needed.div_ceil(gain);
        (count <= available).then_some(count)
    };
    Some(RankGap {
        next_rank: next.rank_name().to_owned(),
        next_basis_points: next.basis_points(),
        weight_needed,
        great_to_just: upgrades(2, state.counters[Grade::Great.index()]),
        good_to_just: upgrades(4, state.counters[Grade::Good.index()]),
        miss_to_just: upgrades(6, full_weight_misses),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbchart::Note;

    fn note(index: u16, kind: u8, side: u8, top: u8) -> Note {
        Note {
            starttime: i32::from(index) * 1_000,
            flytime: 0,
            id: index,
            source: -1,
            numreflectnotes: 0,
            reflectnotes: Vec::new(),
            numalsoreflectednotes: 0,
            side,
            istop: top,
            kind,
            lolength: if kind == 1 { 100 } else { 0 },
            position: 0,
            isset: 0,
            magicnumber: 0,
            param36: 0,
            chainlastid: -1,
            chainnextid: -1,
            chainid: 0,
            chaindeltatime: 0,
        }
    }

    fn chart() -> Chart {
        Chart {
            header: 0,
            format_type: rbchart::FORMAT_VERSION_CURRENT,
            startbpm: 120.0,
            length: 12_000,
            numnotes: 3,
            numbpmchanges: 0,
            numgeneratednotes: 0,
            numsopoints: 0,
            notes: vec![note(0, 0, 0, 0), note(1, 1, 1, 1), note(2, 3, 1, 0)],
            bpmchanges: Vec::new(),
            sopoints: Vec::new(),
        }
    }

    fn event(frame: i32, player: u8, note_index: usize, grade: Grade) -> JudgementEvent {
        JudgementEvent {
            frame,
            player,
            note_index,
            note_id: note_index as u16,
            kind: EventKind::Hit,
            grade,
            c0: 0,
            x: 0,
            y: 0,
            impact_position: (0, 0),
        }
    }

    #[test]
    fn held_ticks_are_not_lost_and_tail_misses_cannot_become_just() {
        let mut tick = event(500, 0, 1, Grade::Keep);
        tick.kind = EventKind::TickKeep;
        let mut tail = event(501, 0, 1, Grade::Miss);
        tail.kind = EventKind::TailMiss;
        let state = PlayerState {
            counters: [0, 1, 0, 1, 1],
            buckets: [1, 0, 0, 0, 1, 1, 0, 0],
            max_weight: 8,
            ..Default::default()
        };
        let events = [event(499, 0, 1, Grade::Great), tick, tail];
        let report = RunReport::build(&chart(), &state, &events, 0, 3, false, 1.0).unwrap();
        assert_eq!(report.sections[0].start_ms, 0);
        assert_eq!(report.sections[0].lost_weight, 3);
        assert_eq!(report.sections[0].accuracy, 0.625);
        let gap = report.rank_gap.unwrap();
        assert_eq!(gap.next_rank, "A");
        assert_eq!(gap.weight_needed, 1);
        assert_eq!(gap.great_to_just, Some(1));
        assert_eq!(gap.miss_to_just, None);
    }

    #[test]
    fn report_filters_the_requested_player_and_splits_chart_dimensions() {
        let chart = chart();
        let log = [
            event(0, 0, 0, Grade::Just),
            event(60, 1, 1, Grade::Miss),
            event(120, 0, 1, Grade::Great),
            event(180, 0, 2, Grade::Miss),
        ];
        let state = PlayerState {
            counters: [1, 1, 0, 0, 1],
            buckets: [1, 0, 0, 0, 0, 1, 0, 1],
            max_combo: 2,
            ..Default::default()
        };
        let report = RunReport::build(&chart, &state, &log, 0, 3, false, 1.0).unwrap();
        assert_eq!(report.counters.total(), 3);
        assert_eq!(report.by_note_kind[0].just, 1);
        assert_eq!(report.by_note_kind[1].great, 1);
        assert_eq!(report.by_note_kind[2].miss, 1);
        assert_eq!(report.by_side[0].just, 1);
        assert_eq!(report.by_side[1].great, 1);
        assert_eq!(report.by_position[1].great, 1);
        assert_eq!(report.timing_buckets.iter().sum::<u32>(), 3);
        assert_eq!(report.sections.len(), 1);
        assert_eq!(report.sections[0].lost_weight, 8);
    }

    #[test]
    fn report_rejects_mismatched_state_and_log() {
        let state = PlayerState::default();
        let error = RunReport::build(
            &chart(),
            &state,
            &[event(0, 0, 0, Grade::Just)],
            0,
            1,
            false,
            1.0,
        )
        .unwrap_err();
        assert!(error.contains("judgement log"));
    }
}
