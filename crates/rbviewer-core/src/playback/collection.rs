//! Per-object grades saved for Just Collection.
use std::collections::BTreeMap;

use rbsim::{EventKind, Grade, Runtime};
use serde::{Deserialize, Serialize};

use super::{Mode, Playback};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectionDisplay {
    Show,
    Hide,
}

/// Each vector is in sub-event order. Its key is the chart's object ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CollectionRecord(BTreeMap<u16, Vec<u8>>);

impl CollectionRecord {
    /// /: a head and each switch or slider point are separate collection targets.
    /// Continuous hold ticks and the ordinary tail never add targets.
    pub fn counts(&self, runtime: &Runtime) -> ([u32; 2], [u32; 2]) {
        let mut just = [0; 2];
        let total = [0, 1].map(|side| runtime.base_object_count(side) as u32);
        for note in runtime.notes() {
            let side = usize::from(note.side);
            let point_count = note.switch_points.len().max(note.slider_points.len());
            if let Some((head, body)) = self.0.get(&note.id).and_then(|row| row.split_first()) {
                just[side] += u32::from(*head == 1);
                just[side] += body
                    .iter()
                    .filter(|&&c| c != 4 && c != 5)
                    .take(point_count)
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
        // omits continuous KEEP/MISS and consumes up to 16 SO markers.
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
    pub fn set_collection_record(&mut self, record: &CollectionRecord, display: CollectionDisplay) {
        for (visual, note) in self.visuals.iter_mut().zip(self.runtime.notes()) {
            visual.collection_mask = if display == CollectionDisplay::Show
                && note.is_local()
                && self.options.mode == Mode::Game
            {
                record.mask(note.id)
            } else {
                0
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::playback::{CollectionRecord, Mode, Options, Playback};

    /// A local multi-segment slider plus an opponent tap so both chart sides have targets.
    fn slider_chart() -> String {
        serde_json::json!({
            "header": 1179009618,
            "type": 20,
            "startbpm": 120.0,
            "length": 6000,
            "numnotes": 2,
            "numbpmchanges": 0,
            "numgeneratednotes": 2,
            "numsopoints": 3,
            "notes": [
                {
                    "starttime": 1000, "flytime": 1200, "id": 0, "source": -1,
                    "numreflectnotes": 0, "reflectnotes": [], "numalsoreflectednotes": 0,
                    "side": 0, "istop": 0, "type": 2, "lolength": 0, "position": 0,
                    "isset": 0, "magicnumber": 16, "chainlastid": -1, "chainnextid": -1,
                    "chainid": 0, "chaindeltatime": 0
                },
                {
                    "starttime": 4000, "flytime": 1200, "id": 1, "source": -1,
                    "numreflectnotes": 0, "reflectnotes": [], "numalsoreflectednotes": 0,
                    "side": 1, "istop": 0, "type": 0, "lolength": 0, "position": 3,
                    "isset": 0, "magicnumber": 16, "chainlastid": -1, "chainnextid": -1,
                    "chainid": 0, "chaindeltatime": 0
                }
            ],
            "bpmchanges": [],
            "sopoints": [
                {"noteid": 0, "id": 0, "position": 6, "starttime": 1800, "flytime": 1200},
                {"noteid": 0, "id": 1, "position": 6, "starttime": 2400, "flytime": 1200},
                {"noteid": 0, "id": 2, "position": 2, "starttime": 3000, "flytime": 1200}
            ]
        })
        .to_string()
    }

    fn pointer(
        action: crate::playback::PointerAction,
        x: i32,
        y: i32,
        frame: i32,
    ) -> crate::playback::PointerEvent {
        crate::playback::PointerEvent {
            pointer: 1,
            action,
            x,
            y,
            time_s: crate::time_at_frame(frame),
        }
    }

    fn run_slider(inputs: Vec<crate::playback::PointerEvent>) -> Playback {
        let mut play = Playback::from_json(
            &slider_chart(),
            Options {
                mode: Mode::Game,
                ..Options::default()
            },
        )
        .unwrap();
        let mut input = crate::playback::PointerTracker::new();
        for event in inputs {
            input.push(event);
        }
        play.advance_to_with_input(play.end_time(), Some(&mut input))
            .unwrap();
        play
    }

    #[test]
    fn slider_points_count_towards_just_collection() {
        use crate::playback::PointerAction::{Down, Move, Up};
        use rbsim::{EventKind, Grade};

        let probe = Playback::from_json(
            &slider_chart(),
            Options {
                mode: Mode::Game,
                ..Options::default()
            },
        )
        .unwrap();
        let note = probe
            .runtime()
            .notes()
            .iter()
            .find(|n| n.is_local() && n.is_slider())
            .unwrap();
        let note_id = note.id;
        let arrival = note.arrival();
        let offsets: Vec<i32> = note.slider_points.iter().map(|p| p.offset).collect();
        assert_eq!(offsets, vec![48, 84, 120]);
        let end = arrival + *offsets.last().unwrap();
        let (hx, hy) = note.target_point().unwrap();
        let x_at = |elapsed: i32| note.slider_x_at(elapsed as f32).unwrap().round() as i32;

        // 1. Full follow: Down at arrival, Move along slider_x_at through end + 2, then Up.
        let mut full_inputs = vec![pointer(Down, hx, hy, arrival)];
        for frame in arrival + 1..=end + 2 {
            full_inputs.push(pointer(Move, x_at(frame - arrival), hy, frame));
        }
        full_inputs.push(pointer(Up, x_at(end - arrival), hy, end + 3));
        let full = run_slider(full_inputs);

        let local_events: Vec<_> = full
            .judgement_events()
            .iter()
            .filter(|e| e.player == 0)
            .map(|e| (e.kind, e.grade))
            .collect();
        assert!(
            local_events.contains(&(EventKind::Hit, Grade::Just)),
            "head JUST expected: {local_events:?}"
        );
        assert_eq!(
            local_events
                .iter()
                .filter(|&&e| e == (EventKind::PointKeep, Grade::Just))
                .count(),
            3,
            "3 point JUST expected: {local_events:?}"
        );
        assert!(
            !local_events.iter().any(|(_, g)| *g == Grade::Miss),
            "no misses expected: {local_events:?}"
        );

        let mut record = CollectionRecord::default();
        assert!(record.merge_play(&full));
        let (just, total) = record.counts(full.runtime());
        assert_eq!(total[0], 4, "1 slider head + 3 slider points on local side");
        assert_eq!(just[0], 4);

        // 2. Missing a middle slider point (code 6 in the stored row).
        let mut mid_inputs = vec![pointer(Down, hx, hy, arrival)];
        for frame in arrival + 1..=arrival + 60 {
            mid_inputs.push(pointer(Move, x_at(frame - arrival), hy, frame));
        }
        mid_inputs.push(pointer(Up, x_at(60), hy, arrival + 60));
        // Point 2 (offset 84) misses at frame arrival + 95 (offset > 9). Re-contact afterwards.
        let rejoin = arrival + 96;
        mid_inputs.push(pointer(Down, x_at(rejoin - arrival), hy, rejoin));
        for frame in rejoin + 1..=end + 2 {
            mid_inputs.push(pointer(Move, x_at(frame - arrival), hy, frame));
        }
        mid_inputs.push(pointer(Up, x_at(end - arrival), hy, end + 3));
        let mid = run_slider(mid_inputs);

        let mut mid_record = CollectionRecord::default();
        mid_record.merge_play(&mid);
        let mid_row = &mid_record.0[&note_id];
        assert!(
            mid_row
                .iter()
                .filter(|&&c| c != 4 && c != 5)
                .any(|&c| c == 6),
            "middle point miss should be stored as code 6: {mid_row:?}"
        );
        let (mid_just, _) = mid_record.counts(mid.runtime());
        assert_eq!(mid_just[0], 3, "missing one middle point gives just==3");

        // 3. Missing the head (code 6) while keeping all 3 points.
        let mut head_inputs = Vec::new();
        let start = arrival + 15; // after head miss, before inflection point 1 (offset 48)
        head_inputs.push(pointer(Down, x_at(start - arrival), hy, start));
        for frame in start + 1..=end + 2 {
            head_inputs.push(pointer(Move, x_at(frame - arrival), hy, frame));
        }
        head_inputs.push(pointer(Up, x_at(end - arrival), hy, end + 3));
        let head = run_slider(head_inputs);

        let head_events: Vec<_> = head
            .judgement_events()
            .iter()
            .filter(|e| e.player == 0)
            .map(|e| (e.kind, e.grade))
            .collect();
        assert!(head_events.contains(&(EventKind::HeadMiss, Grade::Miss)));
        assert_eq!(
            head_events
                .iter()
                .filter(|&&e| e == (EventKind::PointKeep, Grade::Just))
                .count(),
            3
        );
        let mut head_record = CollectionRecord::default();
        head_record.merge_play(&head);
        let head_row = &head_record.0[&note_id];
        assert_eq!(
            head_row.first(),
            Some(&6),
            "head miss code is 6: {head_row:?}"
        );
        let (head_just, _) = head_record.counts(head.runtime());
        assert_eq!(
            head_just[0], 3,
            "head miss with 3 kept points gives just==3"
        );
    }
}
