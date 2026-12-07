//! Route-only arcade capture comparison and route reconstruction.

use super::{CaptureObs, CaptureReport, Playback};

impl Playback {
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
            // A judged source actor is removed; its reflection child is a separate actor and is
            // compared below like any other reflection. The capture's judged rows therefore
            // describe the source object after judgement, not a route the simulation should
            // reproduce. The two Just Reflec rewrites are classified below.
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
            // remaining notes are Just Reflec activations. CaptureObs omits the gesture and
            // rival decision; the run1a test independently replays both routes (K110):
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
    pub(super) fn route_check(&self, obs: &[CaptureObs], report: &mut CaptureReport) {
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
