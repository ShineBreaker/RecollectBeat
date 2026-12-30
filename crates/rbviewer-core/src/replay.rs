//! Frame-level input traces and deterministic replay verification.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::playback::fnv1a;
use crate::{
    time_at_frame, FallMode, Mode, Options, Playback, PointerAction, PointerEvent, PointerTracker,
};

pub const TRACE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TraceAction {
    Down,
    Move,
    Up,
}

impl From<PointerAction> for TraceAction {
    fn from(action: PointerAction) -> Self {
        match action {
            PointerAction::Down => Self::Down,
            PointerAction::Move => Self::Move,
            PointerAction::Up => Self::Up,
        }
    }
}

impl From<TraceAction> for PointerAction {
    fn from(action: TraceAction) -> Self {
        match action {
            TraceAction::Down => Self::Down,
            TraceAction::Move => Self::Move,
            TraceAction::Up => Self::Up,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceEvent {
    pub frame: i32,
    pub time_ms: f64,
    pub pointer: u32,
    pub action: TraceAction,
    pub x: i32,
    pub y: i32,
}

impl TraceEvent {
    pub fn from_pointer(event: PointerEvent) -> Self {
        Self {
            frame: event.due_frame(),
            time_ms: event.time_s * 1000.0,
            pointer: event.pointer,
            action: event.action.into(),
            x: event.x,
            y: event.y,
        }
    }

    pub fn to_pointer(self) -> PointerEvent {
        PointerEvent {
            pointer: self.pointer,
            action: self.action.into(),
            x: self.x,
            y: self.y,
            time_s: time_at_frame(self.frame),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputTrace {
    pub schema_version: u32,
    pub chart_hash: String,
    pub difficulty: String,
    pub player_side: u8,
    pub seed: u32,
    pub hi_speed: f32,
    pub gauge_mode: String,
    #[serde(default)]
    pub show_opponent: bool,
    #[serde(default)]
    pub opponent_opacity_percent: u8,
    #[serde(default)]
    pub fall_mode: String,
    pub judge_area_percent: u16,
    #[serde(default)]
    pub infinite_just_reflec: bool,
    #[serde(default)]
    pub mods: rbsim::ModsSnapshot,
    pub opponent_level: u8,
    pub opponent_just_reflec: bool,
    pub complete: bool,
    pub events: Vec<TraceEvent>,
}

fn gauge_from_name(name: &str) -> Result<rbsim::GaugeMode, String> {
    match name {
        "standard" => Ok(rbsim::GaugeMode::Standard),
        "hard" => Ok(rbsim::GaugeMode::Hard),
        _ => Err(format!("unsupported gauge mode: {name}")),
    }
}

fn difficulty_from_key(key: &str) -> Result<rbchart::Difficulty, String> {
    match key {
        "b" => Ok(rbchart::Difficulty::Basic),
        "m" => Ok(rbchart::Difficulty::Medium),
        "h" => Ok(rbchart::Difficulty::Hard),
        "s" => Ok(rbchart::Difficulty::Special),
        "w" => Ok(rbchart::Difficulty::WhiteHard),
        _ => Err(format!("unsupported difficulty: {key}")),
    }
}

fn fall_mode_from_name(name: &str) -> Result<FallMode, String> {
    match name {
        "" | "arcade" => Ok(FallMode::Arcade),
        "vertical" => Ok(FallMode::Vertical),
        _ => Err(format!("unsupported fall mode: {name}")),
    }
}

fn values_match(expected: &Value, actual: &Value) -> bool {
    match (expected, actual) {
        (Value::Number(left), Value::Number(right)) => {
            let (Some(left), Some(right)) = (left.as_f64(), right.as_f64()) else {
                return left == right;
            };
            (left - right).abs() <= 1e-6 * 1.0_f64.max(left.abs()).max(right.abs())
        }
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| values_match(left, right))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, value)| {
                    right
                        .get(key)
                        .is_some_and(|actual| values_match(value, actual))
                })
        }
        _ => expected == actual,
    }
}

pub fn validate_trace_for_chart(
    chart: &rbchart::Chart,
    difficulty: &str,
    trace: &InputTrace,
    require_complete: bool,
) -> Result<(), String> {
    if trace.schema_version != TRACE_SCHEMA_VERSION {
        return Err("unsupported input trace schema".to_owned());
    }
    if require_complete && !trace.complete {
        return Err("input trace is incomplete".to_owned());
    }
    if trace.difficulty != difficulty {
        return Err("trace difficulty does not match the run".to_owned());
    }
    let actual_hash = chart_hash(chart)?;
    if trace.chart_hash != actual_hash {
        return Err("chart hash does not match the trace".to_owned());
    }
    Ok(())
}

pub fn chart_hash(chart: &rbchart::Chart) -> Result<String, String> {
    let canonical = chart.to_json().map_err(|error| error.to_string())?;
    Ok(format!("fnv1a:{:016x}", fnv1a(canonical.as_bytes())))
}

pub fn pointer_tracker_for_trace(trace: &InputTrace) -> PointerTracker {
    let mut tracker = PointerTracker::new();
    for event in &trace.events {
        tracker.push(event.to_pointer());
    }
    tracker
}

/// Rebuild the simulation from a chart and recorded frame-level inputs, then compare every
/// deterministic report field with the saved one. Timing telemetry is intentionally excluded.
pub fn verify_replay_json(
    chart_json: &str,
    difficulty: &str,
    trace_json: &str,
    expected_json: &str,
) -> Result<String, String> {
    let trace: InputTrace = serde_json::from_str(trace_json)
        .map_err(|error| format!("invalid input trace: {error}"))?;

    let expected: Value = serde_json::from_str(expected_json)
        .map_err(|error| format!("invalid saved report: {error}"))?;
    let expected_hash = expected
        .get("chartHash")
        .and_then(Value::as_str)
        .ok_or("saved report has no chart hash")?;
    let chart = rbchart::Chart::from_json(chart_json)?;
    validate_trace_for_chart(&chart, difficulty, &trace, true)?;
    let actual_hash = chart_hash(&chart)?;
    if expected_hash != actual_hash {
        return Err("chart hash does not match the trace".to_owned());
    }
    if expected
        .get("difficulty")
        .and_then(Value::as_str)
        .is_some_and(|saved| saved != difficulty)
    {
        return Err("saved report difficulty does not match the chart".to_owned());
    }

    let legacy_report = expected
        .get("scoreMultiplier")
        .and_then(Value::as_f64)
        .is_none();
    let mut mods = rbsim::Mods::from_snapshot(&trace.mods)?;
    mods.infinite_just_reflec |= trace.infinite_just_reflec;
    let infinite_just_reflec = mods.infinite_just_reflec;
    let options = Options {
        seed: trace.seed,
        player_side: trace.player_side,
        show_opponent: trace.show_opponent,
        mode: Mode::Game,
        fall_mode: fall_mode_from_name(&trace.fall_mode)?,
        hi_speed: trace.hi_speed,
        gauge_mode: gauge_from_name(&trace.gauge_mode)?,
        judge_area_percent: trace.judge_area_percent,
        mods,
    };
    options.validate()?;
    let mut playback = Playback::from_json(chart_json, options)?;
    playback.set_difficulty(difficulty_from_key(difficulty)?);
    if trace.opponent_opacity_percent > 0 {
        playback.set_opponent_opacity_percent(trace.opponent_opacity_percent);
    }
    playback.set_opponent_level(trace.opponent_level)?;
    playback.set_opponent_just_reflec(trace.opponent_just_reflec);
    playback.set_infinite_just_reflec(infinite_just_reflec)?;
    if legacy_report {
        playback.set_legacy_scoring(true);
    }
    playback.restart()?;

    let mut tracker = pointer_tracker_for_trace(&trace);
    playback.advance_to_with_input(playback.end_time(), Some(&mut tracker))?;
    let replay_json = playback
        .run_report_json(0)?
        .ok_or("replay did not produce a report")?;
    let actual: Value = serde_json::from_str(&replay_json)
        .map_err(|error| format!("invalid replay report: {error}"))?;

    let mut mismatches = Vec::new();
    let mut checked = Vec::new();
    let expected_object = expected
        .as_object()
        .ok_or("saved report must be a JSON object")?;
    let actual_object = actual
        .as_object()
        .ok_or("replay report must be a JSON object")?;
    for (key, saved) in expected_object {
        if matches!(
            key.as_str(),
            "timing" | "inputTrace" | "runId" | "savedAt" | "showOpponent"
        ) {
            continue;
        }
        if legacy_report && matches!(key.as_str(), "scoreMultiplier" | "mods" | "unranked") {
            continue;
        }
        checked.push(Value::String(key.clone()));
        if !actual_object
            .get(key)
            .is_some_and(|actual| values_match(saved, actual))
        {
            mismatches.push(Value::String(key.clone()));
        }
    }
    for key in actual_object.keys() {
        if expected_object.contains_key(key) {
            continue;
        }
        if matches!(key.as_str(), "timing") {
            continue;
        }
        if matches!(
            key.as_str(),
            "scoreMultiplier"
                | "seed"
                | "hiSpeed"
                | "gauge"
                | "fallMode"
                | "judgeAreaPercent"
                | "showOpponent"
        ) {
            continue;
        }
        if legacy_report && matches!(key.as_str(), "mods" | "unranked") {
            continue;
        }
        mismatches.push(Value::String(key.clone()));
    }

    let status = if mismatches.is_empty() {
        "verified"
    } else {
        "mismatch"
    };
    Ok(serde_json::json!({
        "ok": true,
        "status": status,
        "schemaVersion": TRACE_SCHEMA_VERSION,
        "eventCount": trace.events.len(),
        "checked": checked,
        "mismatches": mismatches
    })
    .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_event_round_trips_its_due_frame() {
        let event = PointerEvent {
            pointer: 3,
            action: PointerAction::Down,
            x: 120,
            y: 340,
            time_s: 1.5,
        };
        let stored = TraceEvent::from_pointer(event);
        let restored = stored.to_pointer();
        assert_eq!(restored.due_frame(), event.due_frame());
        assert_eq!(restored.x, event.x);
        assert_eq!(restored.y, event.y);
    }

    #[test]
    fn recorded_replay_verifies_and_detects_a_tampered_report() {
        let chart_json = include_str!("../../../viewer/tests/fixtures/synthetic.json");
        let chart = rbchart::Chart::from_json(chart_json).unwrap();
        let options = Options::default();
        let mut playback = Playback::new(chart.clone(), options).unwrap();
        playback.set_difficulty(rbchart::Difficulty::Hard);
        playback.set_opponent_level(7).unwrap();
        let note = playback
            .runtime()
            .notes()
            .iter()
            .find(|note| note.is_local())
            .expect("fixture has a local note");
        let (x, y) = note.target_point().unwrap();
        let arrival = time_at_frame(note.arrival());
        let down = PointerEvent {
            pointer: 1,
            action: PointerAction::Down,
            x,
            y,
            time_s: arrival,
        };
        let up = PointerEvent {
            action: PointerAction::Up,
            time_s: arrival + 0.1,
            ..down
        };
        let mut tracker = PointerTracker::new();
        tracker.push(down);
        tracker.push(up);
        playback
            .advance_to_with_input(playback.end_time(), Some(&mut tracker))
            .unwrap();
        let report_json = playback.run_report_json(0).unwrap().unwrap();
        let report: Value = serde_json::from_str(&report_json).unwrap();
        let chart_hash = report["chartHash"].as_str().unwrap().to_owned();
        let trace = InputTrace {
            schema_version: TRACE_SCHEMA_VERSION,
            chart_hash,
            difficulty: "h".to_owned(),
            player_side: options.player_side,
            seed: options.seed,
            hi_speed: options.hi_speed,
            gauge_mode: options.gauge_mode.as_str().to_owned(),
            show_opponent: options.show_opponent,
            opponent_opacity_percent: 100,
            fall_mode: options.fall_mode.as_str().to_owned(),
            judge_area_percent: options.judge_area_percent,
            infinite_just_reflec: false,
            mods: Default::default(),
            opponent_level: 7,
            opponent_just_reflec: true,
            complete: true,
            events: vec![TraceEvent::from_pointer(down), TraceEvent::from_pointer(up)],
        };
        let trace_json = serde_json::to_string(&trace).unwrap();
        let mut legacy: Value = serde_json::from_str(&trace_json).unwrap();
        legacy.as_object_mut().unwrap().remove("mods");
        let legacy_trace: InputTrace = serde_json::from_value(legacy.clone()).unwrap();
        assert!(legacy_trace.mods.enabled.is_empty());
        assert!(legacy_trace.mods.rate.is_none());
        let verdict: Value = serde_json::from_str(
            &verify_replay_json(chart_json, "h", &legacy.to_string(), &report_json).unwrap(),
        )
        .unwrap();
        assert_eq!(verdict["status"], "verified");
        let verdict: Value = serde_json::from_str(
            &verify_replay_json(chart_json, "h", &trace_json, &report_json).unwrap(),
        )
        .unwrap();
        assert_eq!(verdict["status"], "verified");

        let mut stored = report;
        stored["runId"] = Value::from(42);
        stored["savedAt"] = Value::from(123456789);
        if let Some(axis) = stored
            .pointer("/chartAnalysis/axes/peak")
            .and_then(Value::as_f64)
        {
            stored["chartAnalysis"]["axes"]["peak"] = Value::from(axis + 1e-9);
        }
        let verdict: Value = serde_json::from_str(
            &verify_replay_json(
                chart_json,
                "h",
                &trace_json,
                &serde_json::to_string(&stored).unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(verdict["status"], "verified");

        let mut altered = stored;
        altered["score"] = Value::from(0);
        let verdict: Value = serde_json::from_str(
            &verify_replay_json(
                chart_json,
                "h",
                &trace_json,
                &serde_json::to_string(&altered).unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(verdict["status"], "mismatch");
        assert!(verdict["mismatches"]
            .as_array()
            .unwrap()
            .contains(&Value::String("score".to_owned())));
    }

    #[test]
    fn recorded_replay_verifies_active_mods_and_rejects_missing_mods() {
        let chart_json = include_str!("../../../viewer/tests/fixtures/synthetic.json");
        let chart = rbchart::Chart::from_json(chart_json).unwrap();
        let options = Options {
            mods: rbsim::Mods {
                easy: true,
                sudden_death: true,
                ..Default::default()
            },
            ..Options::default()
        };
        let mut playback = Playback::new(chart, options).unwrap();
        playback.set_difficulty(rbchart::Difficulty::Hard);
        playback.run_to_end().unwrap();
        let report_json = playback.run_report_json(0).unwrap().unwrap();
        let report: Value = serde_json::from_str(&report_json).unwrap();
        assert_eq!(report["failureReason"], "sudden_death");
        assert_eq!(
            report["mods"]["enabled"],
            serde_json::json!(["easy", "sudden_death"])
        );
        let trace = InputTrace {
            schema_version: TRACE_SCHEMA_VERSION,
            chart_hash: report["chartHash"].as_str().unwrap().to_owned(),
            difficulty: "h".to_owned(),
            player_side: options.player_side,
            seed: options.seed,
            hi_speed: options.hi_speed,
            gauge_mode: options.gauge_mode.as_str().to_owned(),
            show_opponent: options.show_opponent,
            opponent_opacity_percent: 0,
            fall_mode: options.fall_mode.as_str().to_owned(),
            judge_area_percent: options.judge_area_percent,
            infinite_just_reflec: options.mods.infinite_just_reflec,
            mods: options.mods.to_snapshot(),
            opponent_level: 10,
            opponent_just_reflec: true,
            complete: true,
            events: Vec::new(),
        };
        let trace_json = serde_json::to_string(&trace).unwrap();
        let verdict: Value = serde_json::from_str(
            &verify_replay_json(chart_json, "h", &trace_json, &report_json).unwrap(),
        )
        .unwrap();
        assert_eq!(verdict["status"], "verified");

        let mut without_mods: Value = serde_json::from_str(&trace_json).unwrap();
        without_mods.as_object_mut().unwrap().remove("mods");
        let verdict: Value = serde_json::from_str(
            &verify_replay_json(chart_json, "h", &without_mods.to_string(), &report_json).unwrap(),
        )
        .unwrap();
        assert_eq!(verdict["status"], "mismatch");
    }

    #[test]
    fn recorded_replays_verify_for_all_non_auto_mods() {
        let chart_json = include_str!("../../../viewer/tests/fixtures/synthetic.json");
        let chart = rbchart::Chart::from_json(chart_json).unwrap();
        let mods = [
            rbsim::Mods {
                straight_fall: true,
                ..Default::default()
            },
            rbsim::Mods {
                infinite_just_reflec: true,
                ..Default::default()
            },
            rbsim::Mods {
                rate: Some(rbsim::RateConfig::double_time(1.5)),
                ..Default::default()
            },
            rbsim::Mods {
                relax: true,
                ..Default::default()
            },
        ];
        for mods in mods {
            let options = Options {
                mods,
                ..Options::default()
            }
            .normalized();
            let mut playback = Playback::new(chart.clone(), options).unwrap();
            playback.set_difficulty(rbchart::Difficulty::Hard);
            playback.run_to_end().unwrap();
            let report_json = playback.run_report_json(0).unwrap().unwrap();
            let report: Value = serde_json::from_str(&report_json).unwrap();
            assert_eq!(report["unranked"], false, "mods {mods:?}");
            assert!(report["scoreMultiplier"].is_number(), "mods {mods:?}");
            let trace = InputTrace {
                schema_version: TRACE_SCHEMA_VERSION,
                chart_hash: report["chartHash"].as_str().unwrap().to_owned(),
                difficulty: "h".to_owned(),
                player_side: options.player_side,
                seed: options.seed,
                hi_speed: options.hi_speed,
                gauge_mode: options.gauge_mode.as_str().to_owned(),
                show_opponent: options.show_opponent,
                opponent_opacity_percent: 0,
                fall_mode: options.fall_mode.as_str().to_owned(),
                judge_area_percent: options.judge_area_percent,
                infinite_just_reflec: options.mods.infinite_just_reflec,
                mods: options.mods.to_snapshot(),
                opponent_level: 10,
                opponent_just_reflec: true,
                complete: true,
                events: Vec::new(),
            };
            let trace_json = serde_json::to_string(&trace).unwrap();
            let verdict: Value = serde_json::from_str(
                &verify_replay_json(chart_json, "h", &trace_json, &report_json).unwrap(),
            )
            .unwrap();
            assert_eq!(verdict["status"], "verified", "mods {mods:?}");
            let mut legacy = serde_json::to_value(&trace).unwrap();
            legacy.as_object_mut().unwrap().remove("infiniteJustReflec");
            let decoded: InputTrace = serde_json::from_value(legacy.clone()).unwrap();
            assert!(!decoded.infinite_just_reflec);
            let verdict: Value = serde_json::from_str(
                &verify_replay_json(chart_json, "h", &legacy.to_string(), &report_json).unwrap(),
            )
            .unwrap();
            assert_eq!(verdict["status"], "verified", "legacy mods {mods:?}");
        }
    }

    #[test]
    fn legacy_reports_verify_with_unscaled_scoring_and_ignore_new_metadata() {
        let chart_json = include_str!("../../../viewer/tests/fixtures/synthetic.json");
        let chart = rbchart::Chart::from_json(chart_json).unwrap();
        let options = Options::default();
        let mut playback = Playback::new(chart, options).unwrap();
        playback.set_difficulty(rbchart::Difficulty::Hard);
        playback.run_to_end().unwrap();
        let report_json = playback.run_report_json(0).unwrap().unwrap();
        let mut legacy_report: Value = serde_json::from_str(&report_json).unwrap();
        let legacy_score = legacy_report["score"].clone();
        for key in [
            "scoreMultiplier",
            "seed",
            "hiSpeed",
            "gauge",
            "fallMode",
            "judgeAreaPercent",
            "showOpponent",
        ] {
            legacy_report.as_object_mut().unwrap().remove(key);
        }
        legacy_report["mods"] = serde_json::json!({ "enabled": [] });
        legacy_report["unranked"] = Value::Bool(false);
        let trace = InputTrace {
            schema_version: TRACE_SCHEMA_VERSION,
            chart_hash: legacy_report["chartHash"].as_str().unwrap().to_owned(),
            difficulty: "h".to_owned(),
            player_side: options.player_side,
            seed: options.seed,
            hi_speed: options.hi_speed,
            gauge_mode: options.gauge_mode.as_str().to_owned(),
            show_opponent: options.show_opponent,
            opponent_opacity_percent: 0,
            fall_mode: "vertical".to_owned(),
            judge_area_percent: options.judge_area_percent,
            infinite_just_reflec: false,
            mods: Default::default(),
            opponent_level: 10,
            opponent_just_reflec: true,
            complete: true,
            events: Vec::new(),
        };
        let verdict: Value = serde_json::from_str(
            &verify_replay_json(
                chart_json,
                "h",
                &serde_json::to_string(&trace).unwrap(),
                &serde_json::to_string(&legacy_report).unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(verdict["status"], "verified", "{verdict}");
        assert_eq!(legacy_report["score"], legacy_score);

        // A legacy modded report used unranked=true and base scoring; new metadata is ignored.
        legacy_report["mods"] = serde_json::json!({ "enabled": ["hidden"] });
        legacy_report["unranked"] = Value::Bool(true);
        let mut modded_trace = trace;
        modded_trace.mods = rbsim::Mods {
            hidden: true,
            ..Default::default()
        }
        .to_snapshot();
        let verdict: Value = serde_json::from_str(
            &verify_replay_json(
                chart_json,
                "h",
                &serde_json::to_string(&modded_trace).unwrap(),
                &serde_json::to_string(&legacy_report).unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(verdict["status"], "verified", "{verdict}");
    }
}
