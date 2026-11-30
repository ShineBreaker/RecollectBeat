//! Arcade capture comparison and route-model verification.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use super::Playback;
use crate::time_at_frame;

/// One object position read from the original arcade game's capture (one sampler frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaptureObs {
    pub frame: i32,
    /// Index into the chart note array (the capture uses the same file order).
    pub note: u32,
    pub x: i32,
    pub y: i32,
    /// The game's float position (`+0xA8/+0xAC`) at this sample, when the capture exported it.
    /// `compare_route_float` uses this with the reference comparison's 0.5 px tolerance.
    pub ax: f32,
    pub ay: f32,
    /// Route target time stored in the game's object at this sample (the capture's `c0m`).
    pub c0m: f64,
    /// Route counter stored in the game's object at this sample.
    pub counter: i32,
    /// The game's `judged19c` state is non-zero: this row belongs to the original run's touch
    /// history (or an object kept after judgement), not to an unjudged playback object.
    pub judged: bool,
}

/// Result of comparing a captured arcade run with the current playback.
///
/// Every observation is classified exactly once:
///
/// * `exact` — the renderer position at the same step equals the arcade position;
/// * `late_one` / `early_one` — equals the step before / after (the known sampler race: the
///   game's object step and the pixel write happen on either side of the read);
/// * `subpixel` — within one pixel at the same step (float-to-int rounding);
/// * `missing` — the note was not visible in any of the three steps;
/// * `unexplained` — visible but not explained by the above.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CaptureReport {
    pub offset: i32,
    pub rows: usize,
    /// Rows whose capture state is already judged; they are excluded from the frame-level check
    /// (the original run's touches are not replayed) but included in the route-level check.
    pub judged_rows: usize,
    pub frames: usize,
    pub exact: usize,
    pub late_one: usize,
    pub early_one: usize,
    pub subpixel: usize,
    pub missing: usize,
    pub unexplained: usize,
    pub examples: Vec<String>,

    /// Route-model check using the capture's own `c0m`/`counter` (the same method as the native
    /// `motion_real` test). These fields are independent of the frame alignment above.
    pub route_exact: usize,
    pub route_late_one: usize,
    pub route_early_one: usize,
    pub route_subpixel: usize,
    /// Lag histogram from the float comparison (0..=8 route steps).
    pub route_lag: [usize; 9],
    /// The game's float position is resting at the target point.
    pub route_resting: usize,
    /// Rows that need one of the two documented route rewrites (see `route_check_float`). The
    /// arcade rebuilds an object's template in two rare cases that this model does not implement:
    /// the head moves to the object's current pixel, and the mid slots are recomputed (zero or two
    /// of them) instead of the normal single sway slot.
    pub route_rewrite_rows: usize,
    /// Chart notes that needed a route-rewrite explanation. The run1a capture has exactly two
    /// (notes 200 and 883); a growing set means the route model has a broader problem.
    pub route_rewrite_notes: Vec<u32>,
    pub route_waiting_ok: usize,
    pub route_waiting_bad: usize,
    pub route_unexplained: usize,
    pub route_examples: Vec<String>,
}

impl Playback {
    /// Compare this playback with an arcade capture.
    ///
    /// `frame_offset` shifts every captured frame before sampling the simulation. The method
    /// restarts the playback, walks the capture's frames in order and classifies each observation
    /// as exact, one step late/early, subpixel or unexplained. `show_opponent` must be enabled by
    /// the caller when the capture contains both chart halves.
    pub fn compare_capture(&mut self, obs: &[CaptureObs], frame_offset: i32) -> CaptureReport {
        let mut report = CaptureReport {
            offset: frame_offset,
            rows: obs.len(),
            judged_rows: obs.iter().filter(|observation| observation.judged).count(),
            ..CaptureReport::default()
        };
        if obs.is_empty() {
            return report;
        }

        let mut groups: BTreeMap<i32, Vec<CaptureObs>> = BTreeMap::new();
        for observation in obs {
            groups
                .entry(observation.frame)
                .or_default()
                .push(*observation);
        }
        report.frames = groups.len();
        let Some((&first_frame, _)) = groups.first_key_value() else {
            return report;
        };

        self.restart();
        let first_target = first_frame + frame_offset;
        self.advance_to(time_at_frame(first_target - 1));
        let mut prev = self.scene_positions();
        self.advance_to(time_at_frame(first_target));
        let mut current = self.scene_positions();
        let mut at = first_target;

        for (&group_frame, rows) in &groups {
            let target = group_frame + frame_offset;
            // Move the one-step window to `target - 1 / target`. Groups are sparse; advancing one
            // step at a time keeps `prev` exactly one logic step before `current`.
            while at < target {
                self.advance_to(time_at_frame(at + 1));
                prev = std::mem::take(&mut current);
                current = self.scene_positions();
                at += 1;
            }
            debug_assert_eq!(at, target);

            let mut pending: Vec<(CaptureObs, bool)> = Vec::new();
            for observation in rows {
                if observation.judged {
                    continue;
                }
                let note = observation.note;
                if let Some(&(x, y)) = current.get(&note) {
                    if (x, y) == (observation.x, observation.y) {
                        report.exact += 1;
                        continue;
                    }
                    if let Some(&(px, py)) = prev.get(&note) {
                        if (px, py) == (observation.x, observation.y) {
                            report.late_one += 1;
                            continue;
                        }
                    }
                    if (x - observation.x).abs() <= 1 && (y - observation.y).abs() <= 1 {
                        report.subpixel += 1;
                        continue;
                    }
                    pending.push((*observation, true));
                } else if let Some(&(px, py)) = prev.get(&note) {
                    if (px, py) == (observation.x, observation.y) {
                        report.late_one += 1;
                    } else if (px - observation.x).abs() <= 1 && (py - observation.y).abs() <= 1 {
                        report.subpixel += 1;
                    } else {
                        pending.push((*observation, false));
                    }
                } else {
                    pending.push((*observation, false));
                }
            }

            // Look one step ahead to classify the sampler's other race direction. The extra step
            // also becomes the `current` state for the next group, so no work is wasted.
            self.advance_to(time_at_frame(target + 1));
            let next = self.scene_positions();
            for (observation, present_now) in pending {
                let note = observation.note;
                if let Some(&(x, y)) = next.get(&note) {
                    if (x, y) == (observation.x, observation.y) {
                        report.early_one += 1;
                        continue;
                    }
                    if (x - observation.x).abs() <= 1 && (y - observation.y).abs() <= 1 {
                        report.subpixel += 1;
                        continue;
                    }
                }
                if !present_now && !next.contains_key(&note) {
                    report.missing += 1;
                } else {
                    report.unexplained += 1;
                    if report.examples.len() < 12 {
                        let show = |map: &HashMap<u32, (i32, i32)>| {
                            map.get(&note)
                                .map(|&(x, y)| format!("({x}, {y})"))
                                .unwrap_or_else(|| "absent".to_string())
                        };
                        report.examples.push(format!(
                            "frame {group_frame} note {note}: arcade ({}, {}), sim prev {}, at {}, next {}",
                            observation.x,
                            observation.y,
                            show(&prev),
                            show(&current),
                            show(&next)
                        ));
                    }
                }
            }

            prev = std::mem::take(&mut current);
            current = next;
            at = target + 1;
        }

        self.route_check(obs, &mut report);
        report
    }

    fn scene_positions(&self) -> HashMap<u32, (i32, i32)> {
        self.scene()
            .notes
            .iter()
            .map(|note| (note.index, (note.x as i32, note.y as i32)))
            .collect()
    }
}
