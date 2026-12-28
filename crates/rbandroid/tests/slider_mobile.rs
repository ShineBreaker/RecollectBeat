//! Mobile multi-touch slider scenarios on the portable `Session`: a tall phone surface with
//! `Fit::WidthFirst`, off-playfield drag coordinates, simultaneous slider + tap pointers, and
//! slider head-miss recovery, using a synthetic v14 chart written to a temp song directory.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rbtime::{Anchor, MonotonicNs};
use rbviewer_core::layout::{playfield_to_logical_fit, Fit};
use rbviewer_core::playback::{CollectionDisplay, BUILTIN_READY_FRAMES};
use rbviewer_core::{time_at_frame, DEFAULT_SEED};
use recollectbeat_player::input::{RawTouch, TouchAction};
use recollectbeat_player::session::{
    AudioSink, AutoPlay, OpponentVisibility, Phase, Session, SessionSetup, SfxConfig, SilentSink,
};
use recollectbeat_player::song::{self, LoadedSong};
use serde_json::{json, Value};

const SURFACE_W: u32 = 1080;
const SURFACE_H: u32 = 2340;
const SCALE: f32 = SURFACE_W as f32 / 768.0;
const OY: f32 = (SURFACE_H as f32 - 1360.0 * SCALE) * 0.5;

struct RecordingSink {
    inner: SilentSink,
    keys: Arc<Mutex<Vec<String>>>,
}

impl AudioSink for RecordingSink {
    fn trigger_sfx(&self, key: &str, _gain: f32) -> bool {
        self.keys.lock().unwrap().push(key.to_owned());
        true
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn prepare(&mut self) {
        self.inner.prepare();
    }
    fn start(&mut self, now_ns: MonotonicNs) -> Anchor {
        self.inner.start(now_ns)
    }
    fn latest_anchor(&self) -> Option<Anchor> {
        self.inner.latest_anchor()
    }
    fn pause(&mut self) {
        self.inner.pause();
    }
    fn resume(&mut self, now_ns: MonotonicNs, chart_frames: u64) -> Anchor {
        self.inner.resume(now_ns, chart_frames)
    }
    fn stop(&mut self) {
        self.inner.stop();
    }
}

fn note_json(id: i32, kind: i32, position: i32, starttime: i32, side: i32, lolength: i32) -> Value {
    json!({
        "starttime": starttime,
        "flytime": 1200,
        "id": id,
        "source": -1,
        "numreflectnotes": 0,
        "reflectnotes": [],
        "numalsoreflectednotes": 0,
        "side": side,
        "istop": 0,
        "type": kind,
        "lolength": lolength,
        "position": position,
        "isset": 0,
        "magicnumber": 16,
        "chainlastid": -1,
        "chainnextid": -1,
        "chainid": 0,
        "chaindeltatime": 0
    })
}

fn chart_text() -> String {
    json!({
        "header": 1179009618,
        "type": 14,
        "startbpm": 120.0,
        "length": 8000,
        "numnotes": 4,
        "numbpmchanges": 0,
        "numgeneratednotes": 4,
        "numsopoints": 4,
        "notes": [
            note_json(0, 2, 0, 1000, 0, 0),
            note_json(1, 0, 4, 1500, 0, 0),
            note_json(2, 1, 1, 3400, 0, 500),
            note_json(3, 2, 3, 4200, 1, 0),
        ],
        "bpmchanges": [],
        "sopoints": [
            {"noteid": 0, "id": 0, "position": 6, "starttime": 1600, "flytime": 1200},
            {"noteid": 0, "id": 1, "position": 6, "starttime": 2100, "flytime": 1200},
            {"noteid": 0, "id": 2, "position": 2, "starttime": 2600, "flytime": 1200},
            {"noteid": 3, "id": 3, "position": 4, "starttime": 4800, "flytime": 1200}
        ]
    })
    .to_string()
}

struct Fixture {
    dir: PathBuf,
    chart_text: String,
    slider: rbsim::RuntimeNote,
    vo_tap: rbsim::RuntimeNote,
    vo_long: rbsim::RuntimeNote,
}

fn setup_fixture(tag: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!(
        "rbandroid-slider-mobile-{}-{tag}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let chart_text = chart_text();
    fs::write(dir.join("notes_special.json"), &chart_text).unwrap();
    fs::write(
        dir.join("song.json"),
        r#"{"format":1,"id":"slider-mobile","title":"Slider Mobile","artist":"Fixture","version":0,"levels":{"s":12},"charts":{"s":"notes_special.json"},"cover":null,"audio":null}"#,
    )
    .unwrap();

    let loaded = song::load_dir(&dir, "s").unwrap();
    let runtime = rbsim::Runtime::build_with_speed(&loaded.chart, DEFAULT_SEED, 0, 1.0).unwrap();
    let note_by_id = |id: u16| {
        runtime
            .notes()
            .iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("note id {id} in runtime"))
            .clone()
    };
    Fixture {
        dir,
        chart_text,
        slider: note_by_id(0),
        vo_tap: note_by_id(1),
        vo_long: note_by_id(2),
    }
}

fn make_session(dir: &Path, keys: Arc<Mutex<Vec<String>>>) -> Session {
    let loaded: LoadedSong = song::load_dir(dir, "s").unwrap();
    let mut session = Session::with_setup(
        loaded,
        SessionSetup {
            player_side: 0,
            hi_speed: 1.0,
            gauge_mode: rbsim::GaugeMode::Standard,
            opponent: OpponentVisibility::Shown,
            opponent_opacity_percent: 100,
            rival_sfx_enabled: false,
            autoplay: AutoPlay::Off,
            infinite_just_reflec: false,
            opponent_level: 10,
            opponent_just_reflec: true,
            judge_area_percent: rbsim::JUDGE_AREA_DEFAULT_PERCENT,
            audio_offset_ms: 0,
            fall_mode: rbviewer_core::FallMode::Arcade,
            ready_frames: BUILTIN_READY_FRAMES,
            mods: rbsim::Mods::default(),
        },
        move |_| {
            Box::new(RecordingSink {
                inner: SilentSink::new(48_000),
                keys,
            })
        },
    )
    .unwrap();
    session.set_surface(SURFACE_W, SURFACE_H);
    session.set_sfx_config(SfxConfig {
        hit_gain: 1.0,
        correct_gain: 1.0,
    });
    session
}

/// Convert logical playfield coordinates to tall-phone surface pixels (`WidthFirst`, ox = 0).
fn to_surface(lx: f32, ly: f32) -> (f32, f32) {
    (lx * SCALE, OY + ly * SCALE)
}

fn touch(pointer: i32, action: TouchAction, lx: f32, ly: f32) -> RawTouch {
    let (x, y) = to_surface(lx, ly);
    RawTouch {
        pointer,
        action,
        x,
        y,
        event_time_ns: 0,
    }
}

/// Drives `Session` one logic step per advance so each event with `due_frame == f` is applied in
/// step `f` both live and during deterministic replay verification.
fn run_session(session: &mut Session, plan: BTreeMap<i32, Vec<RawTouch>>) {
    session.play(0).unwrap();
    let lead_s = -session.first_time();
    let now_at_frame_start =
        |frame: i32| -> i64 { ((time_at_frame(frame) + lead_s) * 1e9).round() as i64 };

    let max_planned = plan.keys().next_back().copied().unwrap_or(0);
    let mut frame = 0;
    loop {
        if let Some(events) = plan.get(&frame) {
            for raw in events {
                let mut raw = *raw;
                raw.event_time_ns = now_at_frame_start(frame);
                session.push_touch(raw);
            }
        }
        // Advance to 2 ms inside logic step `frame` so `frame_at_time(t)` lands on `frame`.
        let now_ns = (now_at_frame_start(frame) + 2_000_000).max(0) as u128;
        session.advance(now_ns).unwrap();
        if session.phase() == Phase::Ended {
            assert!(
                frame > max_planned,
                "session ended before planned touches were delivered at frame {frame}"
            );
            break;
        }
        frame += 1;
        assert!(frame < 10_000, "session did not finish in 10,000 steps");
    }
}

fn hud(session: &Session) -> Value {
    serde_json::from_str(&session.state_json().unwrap()).unwrap()
}

fn slider_point_due_frames(slider: &rbsim::RuntimeNote) -> Vec<i32> {
    slider
        .slider_points
        .iter()
        .map(|p| slider.arrival() + p.offset)
        .collect()
}

#[test]
fn mobile_slider_drag_with_off_bottom_clamp_sfx_collection_and_replay() {
    let fx = setup_fixture("clamp-collection-replay");
    let keys = Arc::new(Mutex::new(Vec::new()));
    let mut session = make_session(&fx.dir, Arc::clone(&keys));
    let record_path = fx.dir.join("collection.json");
    session.load_collection(record_path.clone(), None, CollectionDisplay::Show);

    let arrival = fx.slider.arrival();
    let target_y = fx.slider.target_point().unwrap().1 as f32;
    let due = slider_point_due_frames(&fx.slider);
    let end = *due.last().unwrap();

    let mut plan: BTreeMap<i32, Vec<RawTouch>> = BTreeMap::new();
    plan.entry(arrival).or_default().push(touch(
        0,
        TouchAction::Down,
        fx.slider.slider_x_at(0.0).unwrap(),
        target_y,
    ));
    for frame in arrival + 1..=end + 2 {
        let x = fx.slider.slider_x_at((frame - arrival) as f32).unwrap();
        // While sliding into leftmost lane 0 (`due[0]`, x=96), drag 25px past the left edge so
        // `playfield_to_logical_fit` returns `None`. Dropping `Move` would freeze the finger near
        // the middle and miss `due[0]`; clamping keeps it at x=0 (within 144px of x=96).
        let raw = if frame >= due[0] - 8 && frame <= due[0] + 2 {
            let (_, y_px) = to_surface(0.0, target_y);
            let x_px = -25.0;
            assert_eq!(
                playfield_to_logical_fit(x_px, y_px, SURFACE_W, SURFACE_H, Fit::WidthFirst),
                None,
                "raw touch is genuinely outside the playfield"
            );
            RawTouch {
                pointer: 0,
                action: TouchAction::Move,
                x: x_px,
                y: y_px,
                event_time_ns: 0,
            }
        } else {
            touch(0, TouchAction::Move, x, target_y)
        };
        plan.entry(frame).or_default().push(raw);
    }
    plan.entry(end + 3).or_default().push(touch(
        0,
        TouchAction::Up,
        fx.slider.slider_x_at((end - arrival) as f32).unwrap(),
        target_y,
    ));

    // VO Tap mid-slider and VO Long later with pointer 1.
    let vo_tap_arrival = fx.vo_tap.arrival();
    let (tx, ty) = fx.vo_tap.target_point().unwrap();
    plan.entry(vo_tap_arrival)
        .or_default()
        .push(touch(1, TouchAction::Down, tx as f32, ty as f32));
    plan.entry(vo_tap_arrival + 2).or_default().push(touch(
        1,
        TouchAction::Up,
        tx as f32,
        ty as f32,
    ));

    let vo_long_arrival = fx.vo_long.arrival();
    let (lx, ly) = fx.vo_long.target_point().unwrap();
    let vo_long_release = vo_long_arrival + fx.vo_long.body_frames() + 6;
    plan.entry(vo_long_arrival).or_default().push(touch(
        1,
        TouchAction::Down,
        lx as f32,
        ly as f32,
    ));
    plan.entry(vo_long_release)
        .or_default()
        .push(touch(1, TouchAction::Up, lx as f32, ly as f32));

    run_session(&mut session, plan);

    let state = hud(&session);
    assert_eq!(state["miss"], 0, "{state}");
    assert!(state["just"].as_u64().unwrap() >= 6, "{state}");
    assert!(state["keep"].as_u64().unwrap() >= 1, "{state}");
    let collection = &state["collection"];
    assert_eq!(
        collection["just"][0], collection["total"][0],
        "{collection}"
    );
    assert_eq!(collection["total"][0], 6, "{collection}");

    let recorded = keys.lock().unwrap();
    assert!(
        recorded.iter().any(|k| k == "hit_just"),
        "sfx keys: {recorded:?}"
    );
    assert!(
        recorded.iter().any(|k| k == "hit_correct"),
        "sfx keys: {recorded:?}"
    );
    drop(recorded);

    let started_ns = state["result_start_ns"].as_u64().unwrap();
    let report_json = session.finished_report(started_ns).unwrap();
    let report: Value = serde_json::from_str(&report_json).unwrap();
    let trace_json = report["inputTrace"].to_string();
    let verdict: Value = serde_json::from_str(
        &rbviewer_core::replay::verify_replay_json(&fx.chart_text, "s", &trace_json, &report_json)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(verdict["status"], "verified", "{verdict}");
    let _ = fs::remove_dir_all(&fx.dir);
}

#[test]
fn mobile_multitouch_slider_drag_while_tapping_vo() {
    let fx = setup_fixture("multitouch");
    let keys = Arc::new(Mutex::new(Vec::new()));
    let mut session = make_session(&fx.dir, keys);
    let record_path = fx.dir.join("collection.json");
    session.load_collection(record_path.clone(), None, CollectionDisplay::Hide);

    let arrival = fx.slider.arrival();
    let target_y = fx.slider.target_point().unwrap().1 as f32;
    let end = *slider_point_due_frames(&fx.slider).last().unwrap();

    let mut plan: BTreeMap<i32, Vec<RawTouch>> = BTreeMap::new();
    // Pointer 0 holds and drags the slider across lanes.
    plan.entry(arrival).or_default().push(touch(
        0,
        TouchAction::Down,
        fx.slider.slider_x_at(0.0).unwrap(),
        target_y,
    ));
    for frame in arrival + 1..=end + 2 {
        plan.entry(frame).or_default().push(touch(
            0,
            TouchAction::Move,
            fx.slider.slider_x_at((frame - arrival) as f32).unwrap(),
            target_y,
        ));
    }
    plan.entry(end + 3).or_default().push(touch(
        0,
        TouchAction::Up,
        fx.slider.slider_x_at((end - arrival) as f32).unwrap(),
        target_y,
    ));

    // Pointer 1 simultaneously taps the mid-slider VO Tap, then holds the later VO Long so no
    // unrelated local object misses.
    let vo_tap_arrival = fx.vo_tap.arrival();
    assert!(vo_tap_arrival > arrival && vo_tap_arrival < end);
    let (tx, ty) = fx.vo_tap.target_point().unwrap();
    plan.entry(vo_tap_arrival)
        .or_default()
        .push(touch(1, TouchAction::Down, tx as f32, ty as f32));
    plan.entry(vo_tap_arrival + 2).or_default().push(touch(
        1,
        TouchAction::Up,
        tx as f32,
        ty as f32,
    ));

    let vo_long_arrival = fx.vo_long.arrival();
    let (lx, ly) = fx.vo_long.target_point().unwrap();
    plan.entry(vo_long_arrival).or_default().push(touch(
        1,
        TouchAction::Down,
        lx as f32,
        ly as f32,
    ));
    plan.entry(vo_long_arrival + fx.vo_long.body_frames() + 6)
        .or_default()
        .push(touch(1, TouchAction::Up, lx as f32, ly as f32));

    run_session(&mut session, plan);

    let state = hud(&session);
    assert_eq!(state["miss"], 0, "{state}");
    let collection = &state["collection"];
    assert_eq!(
        collection["just"][0], collection["total"][0],
        "{collection}"
    );

    // Inspect persisted collection codes: 1 = JUST head/point, non-4/5 entries are head + points.
    let saved: Value = serde_json::from_str(&fs::read_to_string(&record_path).unwrap()).unwrap();
    let slider_row: Vec<u64> = saved[fx.slider.id.to_string()]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .filter(|c| *c != 4 && *c != 5)
        .collect();
    assert_eq!(slider_row, vec![1, 1, 1, 1], "slider head + 3 points JUST");
    let tap_row = saved[fx.vo_tap.id.to_string()].as_array().unwrap();
    assert_eq!(tap_row[0].as_u64().unwrap(), 1, "VO Tap JUST");
    let _ = fs::remove_dir_all(&fx.dir);
}

#[test]
fn mobile_slider_head_miss_can_recover_on_later_points() {
    let fx = setup_fixture("head-miss-recovery");
    let keys = Arc::new(Mutex::new(Vec::new()));
    let mut session = make_session(&fx.dir, keys);
    let record_path = fx.dir.join("collection.json");
    session.load_collection(record_path.clone(), None, CollectionDisplay::Hide);

    let arrival = fx.slider.arrival();
    let target_y = fx.slider.target_point().unwrap().1 as f32;
    let due = slider_point_due_frames(&fx.slider);

    // No touch at head arrival (head misses at arrival + 11). Contact the moving track before
    // inflection point 1 and drag through point 2.
    let down_frame = due[0] - 6;
    assert!(down_frame > arrival + 11);
    let mut plan: BTreeMap<i32, Vec<RawTouch>> = BTreeMap::new();
    plan.entry(down_frame).or_default().push(touch(
        0,
        TouchAction::Down,
        fx.slider
            .slider_x_at((down_frame - arrival) as f32)
            .unwrap(),
        target_y,
    ));
    let up_frame = due[1] + 6;
    for frame in down_frame + 1..=up_frame - 1 {
        plan.entry(frame).or_default().push(touch(
            0,
            TouchAction::Move,
            fx.slider.slider_x_at((frame - arrival) as f32).unwrap(),
            target_y,
        ));
    }
    plan.entry(up_frame).or_default().push(touch(
        0,
        TouchAction::Up,
        fx.slider.slider_x_at((up_frame - arrival) as f32).unwrap(),
        target_y,
    ));

    run_session(&mut session, plan);

    let state = hud(&session);
    assert!(state["miss"].as_u64().unwrap() >= 1, "{state}");
    assert!(state["just"].as_u64().unwrap() >= 2, "{state}");

    // Per-slider verification from persisted collection codes: head is code 6 (Miss) and the
    // first two non-tick body entries are code 1 (PointKeep JUST).
    let saved: Value = serde_json::from_str(&fs::read_to_string(&record_path).unwrap()).unwrap();
    let row: Vec<u64> = saved[fx.slider.id.to_string()]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert_eq!(row[0], 6, "slider head stored as miss code 6: {row:?}");
    let point_codes: Vec<u64> = row[1..]
        .iter()
        .copied()
        .filter(|c| *c != 4 && *c != 5)
        .collect();
    assert_eq!(
        point_codes[0], 1,
        "point 1 kept JUST after head miss: {point_codes:?}"
    );
    assert_eq!(
        point_codes[1], 1,
        "point 2 kept JUST after head miss: {point_codes:?}"
    );
    let _ = fs::remove_dir_all(&fx.dir);
}
