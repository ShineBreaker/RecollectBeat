use super::*;
use crate::song::{LoadedSong, SongSummary};

fn loaded(chart: rbchart::Chart) -> LoadedSong {
    LoadedSong {
        summary: SongSummary {
            title: "Fixture".to_owned(),
            artist: "Fixture".to_owned(),
            difficulty: "m".to_owned(),
            level: Some(5),
            notes: chart.numnotes as usize,
            duration_s: f64::from(chart.length) / 1000.0,
        },
        chart,
        audio_path: None,
    }
}

fn setup(offset_ms: i32, autoplay: AutoPlay) -> SessionSetup {
    SessionSetup {
        player_side: 0,
        hi_speed: 1.0,
        gauge_mode: rbsim::GaugeMode::Standard,
        opponent: OpponentVisibility::Shown,
        autoplay,
        judge_area_percent: 100,
        audio_offset_ms: offset_ms,
        fall_mode: rbviewer_core::FallMode::Arcade,
        ready_frames: 30,
    }
}

#[test]
fn vertical_fall_is_a_display_option_on_the_loaded_session() {
    let mut options = setup(0, AutoPlay::Off);
    options.fall_mode = rbviewer_core::FallMode::Vertical;
    let mut session =
        Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
            Box::new(SilentSink::new(48_000))
        })
        .unwrap();
    session.playback.advance_to(0.0).unwrap();
    assert_eq!(
        session.playback.options().fall_mode,
        rbviewer_core::FallMode::Vertical
    );
    assert_eq!(
        session.playback.scene().notes[0].target_x,
        session.playback.runtime().note(0).target_point().unwrap().0
    );
}

struct ClockDrivenSink;

impl AudioSink for ClockDrivenSink {
    fn drives_clock(&self) -> bool {
        true
    }

    fn sample_rate(&self) -> u32 {
        48_000
    }

    fn prepare(&mut self) {}

    fn start(&mut self, now_ns: MonotonicNs) -> Anchor {
        Anchor {
            monotonic_ns: now_ns,
            audio_frames: 0,
        }
    }

    fn latest_anchor(&self) -> Option<Anchor> {
        None
    }

    fn pause(&mut self) {}

    fn resume(&mut self, now_ns: MonotonicNs, chart_frames: u64) -> Anchor {
        Anchor {
            monotonic_ns: now_ns,
            audio_frames: chart_frames,
        }
    }

    fn stop(&mut self) {}
}

fn chart_with(bpm: f64, note: serde_json::Value) -> rbchart::Chart {
    let chart = serde_json::json!({
        "header": 1179009618u32,
        "type": 20,
        "startbpm": bpm,
        "length": 6000,
        "numnotes": 1,
        "numbpmchanges": 0,
        "numgeneratednotes": 1,
        "numsopoints": 0,
        "notes": [note],
        "bpmchanges": [],
        "sopoints": []
    });
    rbchart::Chart::from_json(&chart.to_string()).unwrap()
}

fn note_json(istop: u8, position: i16) -> serde_json::Value {
    serde_json::json!({
        "starttime": 0,
        "flytime": 2300,
        "id": 0,
        "source": -1,
        "numreflectnotes": 0,
        "reflectnotes": [],
        "numalsoreflectednotes": 0,
        "side": 0,
        "istop": istop,
        "type": 0,
        "lolength": 0,
        "position": position,
        "isset": 0,
        "magicnumber": 16,
        "chainlastid": -1,
        "chainnextid": -1,
        "chainid": 0,
        "chaindeltatime": 0
    })
}

fn dual_frames(chart: rbchart::Chart, judge_area_percent: u16) -> (LocalSoundFrames, i32) {
    let options = Options {
        player_side: 2,
        show_opponent: true,
        mode: Mode::Game,
        judge_area_percent,
        ..Options::default()
    };
    let playback = Playback::new(chart, options).unwrap();
    assert_eq!(playback.runtime().note(0).route_side, 0);
    let arrival = playback.runtime().note(0).arrival();
    (LocalSoundFrames::collect(&playback).unwrap(), arrival)
}

#[test]
fn dual_upper_half_lanes_mirror_the_bottom_touch_window() {
    let (frames, arrival) = dual_frames(chart_with(120.0, note_json(0, 3)), 100);
    assert_eq!(arrival, 138);
    assert!(frames.has_pair(arrival - 22));
    assert!(frames.has_pair(arrival + 19));
    assert!(!frames.has_pair(arrival - 23));
    assert!(!frames.has_pair(arrival + 20));
}

#[test]
fn dual_upper_half_top_objects_use_the_half_height_window() {
    let (frames, arrival) = dual_frames(chart_with(120.0, note_json(1, 0)), 100);
    assert_eq!(arrival, 138);
    assert!(frames.has_pair(arrival - 23));
    assert!(frames.has_pair(arrival + 23));
    assert!(!frames.has_pair(arrival - 24));
    assert!(!frames.has_pair(arrival + 24));
}

#[test]
fn top_guard_window_scales_with_the_judge_area() {
    let (frames, arrival) = dual_frames(chart_with(120.0, note_json(1, 0)), 150);
    assert_eq!(arrival, 138);
    assert!(frames.has_pair(arrival - 32));
    assert!(frames.has_pair(arrival + 32));
    assert!(!frames.has_pair(arrival - 33));
    assert!(!frames.has_pair(arrival + 33));
}

#[test]
fn setup_clamps_the_initial_offset_and_applies_it_before_the_first_play() {
    for (raw, clamped) in [(9999, 300), (-9999, -300), (75, 75)] {
        let session = Session::with_setup(
            loaded(chart_with(120.0, note_json(0, 3))),
            setup(raw, AutoPlay::Off),
            |_| Box::new(SilentSink::new(48_000)),
        )
        .unwrap();
        assert_eq!(session.user_offset_ms, clamped);
        assert_eq!(session.clock.user_offset_s(), f64::from(clamped) / 1000.0);
        assert_eq!(
            session.chart_time(),
            -session.lead_s - f64::from(clamped) / 1000.0,
            "Ready transport starts one offset behind the lead-in"
        );
        assert!(!session.audio_driven, "silent sinks do not drive the clock");
        assert_eq!(session.run_offset_ms, None);
        assert!(!session.timing_contaminated);
    }
    let driven = Session::with_setup(
        loaded(chart_with(120.0, note_json(0, 3))),
        setup(0, AutoPlay::On),
        |_| Box::new(ClockDrivenSink),
    )
    .unwrap();
    assert!(driven.audio_driven);
    let state = driven.state_json().unwrap();
    let json: serde_json::Value = serde_json::from_str(&state).unwrap();
    assert_eq!(json["audio_driven"], true);
    assert_eq!(json["timing_contaminated"], false);
    assert_eq!(json["run_offset_ms"], serde_json::Value::Null);
    assert_eq!(json["calibration"]["status"], "insufficient");
    for key in [
        "timing",
        "calibration",
        "audio_driven",
        "timing_contaminated",
        "run_offset_ms",
    ] {
        assert!(json.get(key).is_some(), "state lacks {key}");
    }
    assert!(!state.contains("dev_ms"));
}

#[test]
fn pre_scheduled_effects_shift_with_the_setup_offset() {
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Log {
        scheduled: Vec<(String, u64)>,
    }
    struct LogSink(Arc<Mutex<Log>>);
    impl AudioSink for LogSink {
        fn schedule_sfx(&self, key: &str, _gain: f32, stream_frame: u64) -> bool {
            self.0
                .lock()
                .unwrap()
                .scheduled
                .push((key.to_owned(), stream_frame));
            true
        }
        fn sample_rate(&self) -> u32 {
            48_000
        }
        fn prepare(&mut self) {}
        fn start(&mut self, now_ns: MonotonicNs) -> Anchor {
            Anchor {
                monotonic_ns: now_ns,
                audio_frames: 0,
            }
        }
        fn latest_anchor(&self) -> Option<Anchor> {
            None
        }
        fn pause(&mut self) {}
        fn resume(&mut self, now_ns: MonotonicNs, chart_frames: u64) -> Anchor {
            Anchor {
                monotonic_ns: now_ns,
                audio_frames: chart_frames,
            }
        }
        fn stop(&mut self) {}
    }
    let schedule = |offset_ms: i32| {
        let log: Arc<Mutex<Log>> = Default::default();
        let sink_log = Arc::clone(&log);
        let mut session = Session::with_setup(
            loaded(chart_with(120.0, note_json(0, 3))),
            setup(offset_ms, AutoPlay::On),
            move |_| Box::new(LogSink(sink_log)),
        )
        .unwrap();
        session.set_sfx_config(SfxConfig {
            hit_gain: 1.0,
            correct_gain: 0.0,
        });
        session.play(0).unwrap();
        let rows = log.lock().unwrap().scheduled.clone();
        assert!(!rows.is_empty(), "autoplay schedules hit effects");
        rows
    };
    let base = schedule(0);
    let shifted = schedule(50);
    assert_eq!(base.len(), shifted.len());
    for ((base_key, base_frame), (shift_key, shift_frame)) in base.iter().zip(&shifted) {
        assert_eq!(base_key, shift_key);
        assert_eq!(
            *shift_frame - *base_frame,
            50 * 48,
            "a 50 ms offset moves every queued stream frame by 50 ms"
        );
    }
}
