//! Per-object grades saved for Just Collection (0x1008fad0, 0x100900a0).
use std::collections::BTreeMap;

use rbsim::{EventKind, Grade, Runtime};
use serde::{Deserialize, Serialize};

use super::{Mode, Playback};

/// Each vector is in sub-event order. Its key is the chart's object ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CollectionRecord(BTreeMap<u16, Vec<u8>>);

impl CollectionRecord {
    /// K183/K186: a head and each switch action are separate collection
    /// targets. Continuous hold ticks and the ordinary tail never add targets.
    pub fn counts(&self, runtime: &Runtime) -> ([u32; 2], [u32; 2]) {
        let mut just = [0; 2];
        let total = [0, 1].map(|side| runtime.base_object_count(side) as u32);
        for note in runtime.notes() {
            let side = usize::from(note.side);
            if let Some((head, body)) = self.0.get(&note.id).and_then(|row| row.split_first()) {
                just[side] += u32::from(*head == 1);
                just[side] += body
                    .iter()
                    .filter(|&&c| c != 4 && c != 5)
                    .take(note.switch_points.len())
                    .filter(|&&c| c == 1)
                    .count() as u32;
            }
        }
        (just, total)
    }

    /// Isolate custom chart revisions and songs even when the object IDs coincide.
    pub fn chart_key(song: &str, chart: &[u8]) -> String {
        let hash = song
            .bytes()
            .chain([0])
            .chain(chart.iter().copied())
            .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
            });
        format!("{hash:016x}")
    }

    fn mask(&self, id: u16) -> u32 {
        let Some((head, body)) = self.0.get(&id).and_then(|row| row.split_first()) else {
            return 0;
        };
        let mut mask = u32::from(*head > 1);
        // 0x10156950 omits continuous KEEP/MISS and consumes up to 16 SO markers.
        for (i, code) in body
            .iter()
            .filter(|&&c| c != 4 && c != 5)
            .take(16)
            .enumerate()
        {
            mask |= u32::from(*code > 1) << (i + 1);
        }
        mask
    }

    /// Merge a completed manual play, preserving better grades from previous runs.
    pub fn merge_play(&mut self, play: &Playback) -> bool {
        if play.options.mode != Mode::Game || play.frame() < play.end_frame {
            return false;
        }
        let mut result = Self::default();
        for event in play
            .judgement_events()
            .iter()
            .filter(|event| event.player == 0)
        {
            let code = match event.grade {
                Grade::Miss if event.kind == EventKind::TickMiss => 5,
                Grade::Miss => 6,
                grade => grade as u8 + 1,
            };
            result.0.entry(event.note_id).or_default().push(code);
        }
        self.merge(&result)
    }

    pub fn merge(&mut self, incoming: &Self) -> bool {
        let mut changed = false;
        for (id, grades) in &incoming.0 {
            let row = self.0.entry(*id).or_default();
            for (i, &grade) in grades.iter().enumerate() {
                if let Some(old) = row.get_mut(i) {
                    let best = (*old).min(grade.max(1));
                    changed |= *old != best;
                    *old = best;
                } else {
                    row.push(grade);
                    changed = true;
                }
            }
        }
        changed
    }
}

impl Playback {
    /// The caller supplies the history for this chart, difficulty and play side.
    pub fn set_collection_record(&mut self, record: &CollectionRecord, enabled: bool) {
        for (visual, note) in self.visuals.iter_mut().zip(self.runtime.notes()) {
            visual.collection_mask =
                if enabled && note.is_local() && self.options.mode == Mode::Game {
                    record.mask(note.id)
                } else {
                    0
                };
        }
    }
}
