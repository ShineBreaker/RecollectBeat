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

    /// Route-only comparison. Use this for captures whose render loop was not locked to the
    /// logic rate (run1a ran uncapped, so frame numbers are not comparable); the route model is
    /// checked against the game's own `c0m`/`counter` instead.
    pub fn compare_route(&self, obs: &[CaptureObs]) -> CaptureReport {
        let mut report = CaptureReport {
            rows: obs.len(),
            judged_rows: obs.iter().filter(|observation| observation.judged).count(),
            ..CaptureReport::default()
        };
        self.route_check(obs, &mut report);
        report
    }

    /// Route-only comparison using the game's float position and the reference tool's lag window
    /// (0..=8 steps) and 0.5 px tolerance. This is the right check for the uncapped run1a capture,
    /// where the render loop ran ahead of the counter and positions can lag by more than one step.
    pub fn compare_route_float(&self, obs: &[CaptureObs]) -> CaptureReport {
        let mut report = CaptureReport {
            rows: obs.len(),
            judged_rows: obs.iter().filter(|observation| observation.judged).count(),
            ..CaptureReport::default()
        };
        self.route_check_float(obs, &mut report);
        report
    }

    fn route_check_float(&self, obs: &[CaptureObs], report: &mut CaptureReport) {
        const TOL: f64 = 0.5;
        for observation in obs {
            // Post-hit bounce routes are not implemented (the simulation removes judged objects);
            // the capture's judged rows can describe such a rewritten route. They are counted in
            // `judged_rows` and excluded here so this check measures the playback of unjudged
            // objects.
            if observation.judged {
                continue;
            }
            let Some(note) = self.runtime.notes().get(observation.note as usize) else {
                continue;
            };
            let waiting =
                note.is_source && (observation.c0m - f64::from(note.fly_frames)).abs() < 0.01;
            if waiting {
                if (observation.ax - note.entry.0 as f32).abs() < TOL as f32
                    && (observation.ay - note.entry.1 as f32).abs() < TOL as f32
                {
                    report.route_waiting_ok += 1;
                } else {
                    report.route_waiting_bad += 1;
                }
                continue;
            }
            let c0m = observation.c0m.round() as i32;
            if c0m <= 1 {
                continue;
            }
            let mut matched = false;
            for lag in 0..=8 {
                let steps = observation.counter - lag;
                if steps < 0 {
                    break;
                }
                let Some((x, y)) = route_position_float(note, c0m, steps) else {
                    continue;
                };
                if (x - f64::from(observation.ax)).abs() < TOL
                    && (y - f64::from(observation.ay)).abs() < TOL
                {
                    report.route_lag[lag as usize] += 1;
                    matched = true;
                    break;
                }
            }
            if matched {
                continue;
            }
            let (tx, ty) = note.target_point();
            if (f64::from(observation.ax) - f64::from(tx)).abs() < TOL
                && (f64::from(observation.ay) - f64::from(ty)).abs() < TOL
            {
                report.route_resting += 1;
                continue;
            }
            // The arcade route tables show the normal reflection template head is the source
            // object's *target point* (467 of 468 reflection tables in run1a; K81). The two
            // remaining notes are in-place route rebuilds that this model does not implement:
            //
            // * note 883: the template head is its first observed pixel (666,209) instead of the
            //   source target (672,204), with two mid slots 17 and 6 from the hit-rewrite formula
            //   in FUN_100a3070 (final slot 15, rnd16c 1);
            // * note 200: spawned early by an early source hit, then rebuilt with the head at the
            //   pixel it had reached (178,1074) and no mid slot (command table [0,4,6]).
            //
            // Classify those rows separately and expose the affected note set; the popcount is
            // pinned in the tests so a broader regression cannot hide here.
            if note.source_index().is_some() {
                report.route_rewrite_rows += 1;
                if !report.route_rewrite_notes.contains(&observation.note) {
                    report.route_rewrite_notes.push(observation.note);
                    report.route_rewrite_notes.sort_unstable();
                }
                continue;
            }
            report.route_unexplained += 1;
            if report.route_examples.len() < 12 {
                let model = route_position_float(note, c0m, observation.counter)
                    .map(|(x, y)| format!("({x:.2}, {y:.2})"))
                    .unwrap_or_else(|| "n/a".to_string());
                report.route_examples.push(format!(
                    "frame {} note {} counter {} c0m {}: game float ({:.2}, {:.2}) model {}",
                    observation.frame,
                    observation.note,
                    observation.counter,
                    observation.c0m,
                    observation.ax,
                    observation.ay,
                    model
                ));
            }
        }
    }

    /// Compare every observation against the route rebuilt from the game's own `c0m`/`counter`.
    /// This is the model-level check: it does not depend on how many render-loop iterations the
    /// original happened to run between two counter frames.
    fn route_check(&self, obs: &[CaptureObs], report: &mut CaptureReport) {
        for observation in obs {
            let Some(note) = self.runtime.notes().get(observation.note as usize) else {
                continue;
            };
            let waiting =
                note.is_source && (observation.c0m - f64::from(note.fly_frames)).abs() < 0.01;
            if waiting {
                if (observation.x, observation.y) == note.entry {
                    report.route_waiting_ok += 1;
                } else {
                    report.route_waiting_bad += 1;
                    if report.route_examples.len() < 12 {
                        report.route_examples.push(format!(
                            "frame {} note {}: waiting at ({}, {}), entry {:?}",
                            observation.frame,
                            observation.note,
                            observation.x,
                            observation.y,
                            note.entry
                        ));
                    }
                }
                continue;
            }
            let c0m = observation.c0m.round() as i32;
            if c0m <= 1 {
                continue;
            }
            let Some((px, py)) = route_position(note, c0m, observation.counter) else {
                continue;
            };
            if (px, py) == (observation.x, observation.y) {
                report.route_exact += 1;
                continue;
            }
            if let Some((qx, qy)) = route_position(note, c0m, observation.counter - 1) {
                if (qx, qy) == (observation.x, observation.y) {
                    report.route_late_one += 1;
                    continue;
                }
            }
            if let Some((qx, qy)) = route_position(note, c0m, observation.counter + 1) {
                if (qx, qy) == (observation.x, observation.y) {
                    report.route_early_one += 1;
                    continue;
                }
            }
            if (px - observation.x).abs() <= 1 && (py - observation.y).abs() <= 1 {
                report.route_subpixel += 1;
                continue;
            }
            report.route_unexplained += 1;
            if report.route_examples.len() < 12 {
                report.route_examples.push(format!(
                    "frame {} note {} counter {} c0m {}: route ({}, {}) game ({}, {})",
                    observation.frame,
                    observation.note,
                    observation.counter,
                    observation.c0m,
                    px,
                    py,
                    observation.x,
                    observation.y
                ));
            }
        }
    }

    fn scene_positions(&self) -> HashMap<u32, (i32, i32)> {
        self.scene()
            .notes
            .iter()
            .map(|note| (note.index, (note.x as i32, note.y as i32)))
            .collect()
    }
}

fn round_px(value: f64) -> i32 {
    if value >= 0.0 {
        (value + 0.5).floor() as i32
    } else {
        -((-value + 0.5).floor() as i32)
    }
}

/// Position of a note's route after `steps` route steps, rebuilt with `c0m` remaining steps at
/// the target. Mirrors the native `motion_real` verification.
fn route_position(note: &rbsim::RuntimeNote, c0m: i32, steps: i32) -> Option<(i32, i32)> {
    route_position_float(note, c0m, steps).map(|(x, y)| (round_px(x), round_px(y)))
}

fn route_position_float(note: &rbsim::RuntimeNote, c0m: i32, steps: i32) -> Option<(f64, f64)> {
    if steps < 0 {
        return None;
    }
    let (points, cmds) = rbsim::actor::note_route_points(note);
    let segments = rbsim::route::segments(&points, &cmds, c0m);
    let trajectory = rbsim::route::trajectory(note.entry, &segments, steps);
    trajectory.get(steps as usize).copied()
}
