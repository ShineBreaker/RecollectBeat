use super::*;
use crate::song::{LoadedSong, SongSummary};
use crate::telemetry::Telemetry;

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
        opponent_opacity_percent: 100,
        rival_sfx_enabled: true,
        autoplay,
        infinite_just_reflec: false,
        opponent_level: 10,
        opponent_just_reflec: true,
        judge_area_percent: 100,
        audio_offset_ms: offset_ms,
        fall_mode: rbviewer_core::FallMode::Arcade,
        ready_frames: 30,
        mods: rbsim::Mods::default(),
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

#[test]
fn manual_play_records_frame_level_touches_and_stop_clears_them() {
    let mut session = Session::with_setup(
        loaded(chart_with(120.0, note_json(0, 3))),
        setup(0, AutoPlay::Off),
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    session.set_surface(768, 1366);
    session.play(0).unwrap();
    session.push_touch(RawTouch {
        pointer: 2,
        action: TouchAction::Down,
        x: 384.0,
        y: 700.0,
        event_time_ns: 8_000_000_000,
    });
    assert_eq!(session.input_trace.len(), 1);
    assert!(session.input_trace_complete);
    assert_eq!(session.input_trace[0].pointer, 2);
    assert!(session.input_trace[0].frame > 0);

    session.stop().unwrap();
    assert!(session.input_trace.is_empty());
    assert!(session.input_trace_complete);
}

/// Session reporting into a test-owned counter set: the process-wide `TELEMETRY` is shared by
/// every test case running in parallel, so reading it back could pass on another case's
/// samples. Each caller declares its own `static METRICS`.
fn isolated_session(
    chart: rbchart::Chart,
    autoplay: AutoPlay,
    metrics: &'static Telemetry,
) -> Session {
    let mut session = Session::with_setup(loaded(chart), setup(0, autoplay), |_| {
        Box::new(SilentSink::new(48_000))
    })
    .unwrap();
    session.metrics = metrics;
    session.set_surface(768, 1366);
    session
}

#[test]
fn touch_inside_a_step_is_applied_at_the_next_step_boundary() {
    // Phase 0 baseline contract shared with `rbviewer-core`: `due_frame` rounds a press up to
    // the next logic step while `advance_to` floors the cursor, so a press that lands inside a
    // 60 Hz step waits for that boundary (0..16.67 ms) before the simulation consumes it.
    static METRICS: Telemetry = Telemetry::new();
    let metrics = &METRICS;
    let mut session = isolated_session(chart_with(120.0, note_json(0, 3)), AutoPlay::Off, metrics);
    session.play(0).unwrap();
    let index = session.first_local_note().expect("a local note");
    let (lx, ly) = session.target_point(index).unwrap();
    let [px, py] = session
        .playfield_projection()
        .logical_to_pixel(lx as f32, ly as f32)
        .unwrap();
    let arrival_frame = rbviewer_core::frame_at_time(session.arrival_time_s(index));
    let inside = rbviewer_core::time_at_frame(arrival_frame) + 0.5 / rbviewer_core::LOGIC_HZ;
    let event_time_ns = ((session.lead_s + inside) * 1e9).round() as i64;

    session.push_touch(RawTouch {
        pointer: 1,
        action: TouchAction::Down,
        x: px,
        y: py,
        event_time_ns,
    });
    assert_eq!(session.pending_touches(), 1);
    let queued = metrics.summary();
    assert_eq!(
        queued.touch_due_wait.samples, 1,
        "the due-frame floor is known"
    );
    assert_eq!(
        queued.touch_to_queue.samples, 1,
        "the queue drain is measured"
    );
    assert_eq!(
        queued.touch_to_step.samples, 0,
        "nothing is consumed yet, so no step latency is reported"
    );

    // At the event's own timestamp the cursor still floors to the running step, so the press
    // is not consumed yet: that wait is the due-frame latency the baseline measures.
    session.advance(event_time_ns as u128).unwrap();
    assert_eq!(session.playback.frame(), arrival_frame);
    assert_eq!(session.pending_touches(), 1);
    assert_eq!(
        state_hits(&session),
        (0, 0),
        "not judged at its own timestamp"
    );
    assert_eq!(
        metrics.summary().touch_to_step.samples,
        0,
        "the press sits in the step the cursor is already in"
    );

    // The next step boundary consumes it and the press is still a JUST hit.
    let boundary_ns =
        ((session.lead_s + rbviewer_core::time_at_frame(arrival_frame + 1)) * 1e9).round() as u128;
    session.advance(boundary_ns).unwrap();
    assert_eq!(session.playback.frame(), arrival_frame + 1);
    assert_eq!(session.pending_touches(), 0);
    assert_eq!(state_hits(&session), (1, 0));
    assert_eq!(metrics.summary().touch_to_step.samples, 1);
    assert_eq!(metrics.summary().touch_to_queue.samples, 1);
}

#[test]
fn late_touch_is_counted_only_when_a_step_actually_consumes_it() {
    // A press that reaches the render thread after its step already ran is still pending: the
    // step that enters its due frame is the next one. Recording it during an advance that
    // crosses no step boundary would report a latency for a step that never happened.
    static METRICS: Telemetry = Telemetry::new();
    let metrics = &METRICS;
    let mut session = isolated_session(chart_with(120.0, note_json(0, 3)), AutoPlay::Off, metrics);
    session.play(0).unwrap();
    let index = session.first_local_note().expect("a local note");
    let (lx, ly) = session.target_point(index).unwrap();
    let [px, py] = session
        .playfield_projection()
        .logical_to_pixel(lx as f32, ly as f32)
        .unwrap();
    let arrival_frame = rbviewer_core::frame_at_time(session.arrival_time_s(index));
    let inside = rbviewer_core::time_at_frame(arrival_frame) + 0.5 / rbviewer_core::LOGIC_HZ;
    let event_time_ns = ((session.lead_s + inside) * 1e9).round() as i64;
    let due_ns =
        ((session.lead_s + rbviewer_core::time_at_frame(arrival_frame + 1)) * 1e9).round() as u128;

    // The cursor is already in the press's due step when the event is drained.
    session.advance(due_ns).unwrap();
    assert_eq!(session.playback.frame(), arrival_frame + 1);
    session.push_touch(RawTouch {
        pointer: 1,
        action: TouchAction::Down,
        x: px,
        y: py,
        event_time_ns,
    });
    assert_eq!(session.pending_touches(), 1);
    assert_eq!(metrics.summary().touch_to_step.samples, 0);

    // Advancing inside the same step crosses no boundary: nothing is consumed, so no
    // touch-to-step sample may appear (the old drain keyed on `due_frame <= frame` did).
    let catchup_before = metrics.summary().sim_catchup_steps;
    session.advance(due_ns + 5_000_000).unwrap();
    assert_eq!(session.playback.frame(), arrival_frame + 1);
    assert_eq!(session.pending_touches(), 1);
    assert_eq!(metrics.summary().touch_to_step.samples, 0);
    assert_eq!(
        metrics.summary().sim_catchup_steps,
        catchup_before,
        "no logic step ran, so no catch-up step is counted"
    );

    // The next step does consume it and judges the press one step late.
    session.advance(due_ns + 25_000_000).unwrap();
    assert_eq!(session.playback.frame(), arrival_frame + 2);
    assert_eq!(session.pending_touches(), 0);
    assert_eq!(metrics.summary().touch_to_step.samples, 1);
    let (hits, misses) = state_hits(&session);
    assert_eq!(hits + misses, 1, "the late press was judged exactly once");
    assert_eq!(hits, 1, "one step late is still inside the hit window");
}

#[test]
fn blocked_render_thread_reports_wall_clock_latency_and_still_judges_the_press() {
    // A 120 ms stall between draining the touch and stepping the simulation: the queue latency
    // stays tiny while the touch-to-step latency is the real wall-clock block, and the press is
    // still applied in its own due step.
    static METRICS: Telemetry = Telemetry::new();
    let metrics = &METRICS;
    let mut session = isolated_session(chart_with(120.0, note_json(0, 3)), AutoPlay::Off, metrics);
    let index = session.first_local_note().expect("a local note");
    let (lx, ly) = session.target_point(index).unwrap();
    let [px, py] = session
        .playfield_projection()
        .logical_to_pixel(lx as f32, ly as f32)
        .unwrap();
    let arrival_frame = rbviewer_core::frame_at_time(session.arrival_time_s(index));
    let press_s = rbviewer_core::time_at_frame(arrival_frame) + 0.5 / rbviewer_core::LOGIC_HZ;
    // Anchor the chart clock so the press's hardware timestamp is "now" in CLOCK_MONOTONIC:
    // `chart_time(ns) = (ns - anchor) / 1e9 - lead_s`.
    let now = SystemMonotonic.now_ns();
    let anchor = now.saturating_sub(((press_s + session.lead_s) * 1e9).round() as u128);
    let pre_s = rbviewer_core::time_at_frame(arrival_frame) + 0.1 / rbviewer_core::LOGIC_HZ;
    let pre_ns = anchor + ((pre_s + session.lead_s) * 1e9).round() as u128;
    session.play(anchor).unwrap();
    // 先推进到触摸所在步（触摸前一步），把开局追赶从阻塞测量里剥离出去。
    session.advance(pre_ns).unwrap();
    assert_eq!(session.playback.frame(), arrival_frame);
    let catchup_before = metrics.summary().sim_catchup_steps;

    session.push_touch(RawTouch {
        pointer: 1,
        action: TouchAction::Down,
        x: px,
        y: py,
        event_time_ns: now as i64,
    });
    std::thread::sleep(std::time::Duration::from_millis(120));
    // 阻塞结束按真实时钟推进：一次前进必须真的补跑被阻塞期间的多个 60 Hz 步。
    let after_block = SystemMonotonic.now_ns();
    session.advance(after_block).unwrap();

    let summary = metrics.summary();
    assert_eq!(summary.touch_to_queue.samples, 1);
    assert_eq!(summary.touch_to_step.samples, 1);
    assert!(
        summary.touch_to_queue.max_ms < 120.0,
        "the event left the queue immediately, got {:.1} ms",
        summary.touch_to_queue.max_ms
    );
    assert!(
        summary.touch_to_step.max_ms >= 120.0,
        "the blocked step is measured against the wall clock, got {:.1} ms",
        summary.touch_to_step.max_ms
    );
    assert!(summary.touch_to_step.max_ms >= summary.touch_to_queue.max_ms);
    // The stall skipped logic steps in one advance; those are catch-up steps, not play frames,
    // and nothing but a real renderer presentation counts a frame.
    let blocked_catchup = summary.sim_catchup_steps - catchup_before;
    assert!(
        blocked_catchup >= 4,
        "the 120 ms block must catch up the stepped-over logic frames, got {blocked_catchup}"
    );
    assert!(
        summary.sim_catchup_steps > catchup_before,
        "catch-up must grow during the blocked advance"
    );
    assert_eq!(summary.frames, 0);
    assert_eq!(
        state_hits(&session),
        (1, 0),
        "the press still judges a JUST"
    );
}

#[test]
fn autoplay_skips_but_infinite_just_reflec_records_input_trace() {
    for (autoplay, infinite, records) in [(AutoPlay::On, false, false), (AutoPlay::Off, true, true)]
    {
        let mut options = setup(0, autoplay);
        options.infinite_just_reflec = infinite;
        let mut session =
            Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
                Box::new(SilentSink::new(48_000))
            })
            .unwrap();
        session.set_surface(768, 1366);
        session.play(0).unwrap();
        session.push_touch(RawTouch {
            pointer: 1,
            action: TouchAction::Down,
            x: 384.0,
            y: 700.0,
            event_time_ns: 8_000_000_000,
        });
        assert_eq!(session.input_trace.len(), usize::from(records));
        let state = state_value(&session);
        assert_eq!(state["unranked"], autoplay == AutoPlay::On);
    }
    let mut options = setup(0, AutoPlay::Off);
    options.mods = rbsim::Mods {
        infinite_just_reflec: true,
        ..Default::default()
    };
    let mut session =
        Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
            Box::new(SilentSink::new(48_000))
        })
        .unwrap();
    let state = state_value(&session);
    assert_eq!(state["unranked"], false);
    assert_eq!(state["mods"], serde_json::json!(["infinite_just_reflec"]));
    session.set_surface(768, 1366);
    session.play(0).unwrap();
    session.push_touch(RawTouch {
        pointer: 1,
        action: TouchAction::Down,
        x: 384.0,
        y: 700.0,
        event_time_ns: 8_000_000_000,
    });
    assert_eq!(session.input_trace.len(), 1);
}

#[test]
fn replay_preloads_its_trace_and_ignores_live_touches() {
    let chart = chart_with(120.0, note_json(0, 3));
    let mut session = Session::with_setup(loaded(chart.clone()), setup(0, AutoPlay::Off), |_| {
        Box::new(SilentSink::new(48_000))
    })
    .unwrap();
    let trace = rbviewer_core::replay::InputTrace {
        schema_version: rbviewer_core::replay::TRACE_SCHEMA_VERSION,
        chart_hash: rbviewer_core::replay::chart_hash(&chart).unwrap(),
        difficulty: "m".to_owned(),
        player_side: 0,
        seed: rbviewer_core::DEFAULT_SEED,
        hi_speed: 1.0,
        gauge_mode: "standard".to_owned(),
        show_opponent: true,
        opponent_opacity_percent: 100,
        fall_mode: "arcade".to_owned(),
        judge_area_percent: 100,
        infinite_just_reflec: false,
        mods: Default::default(),
        opponent_level: 10,
        opponent_just_reflec: true,
        complete: true,
        events: vec![rbviewer_core::replay::TraceEvent {
            frame: 120,
            time_ms: 2000.0,
            pointer: 1,
            action: rbviewer_core::replay::TraceAction::Down,
            x: 384,
            y: 600,
        }],
    };
    session.begin_replay(&trace).unwrap();
    session.set_surface(768, 1366);
    session.play(0).unwrap();
    session.push_touch(RawTouch {
        pointer: 2,
        action: TouchAction::Down,
        x: 384.0,
        y: 700.0,
        event_time_ns: 8_000_000_000,
    });
    assert_eq!(session.tracker.pending_len(), 1);
    assert!(session.input_trace.is_empty());
}

struct RecordingSink {
    scheduled: std::sync::Arc<std::sync::Mutex<Vec<(String, u64)>>>,
    muted: std::sync::Arc<std::sync::Mutex<Vec<bool>>>,
}

impl AudioSink for RecordingSink {
    fn schedule_sfx(&self, key: &str, _gain: f32, stream_frame: u64) -> bool {
        self.scheduled
            .lock()
            .unwrap()
            .push((key.to_owned(), stream_frame));
        true
    }

    fn set_song_muted(&self, muted: bool) {
        self.muted.lock().unwrap().push(muted);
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

fn state_value(session: &Session) -> serde_json::Value {
    serde_json::from_str(&session.state_json().unwrap()).unwrap()
}

#[test]
fn rate_mods_drive_chart_time_touches_effects_pause_and_end() {
    use rbsim::{Mods, PitchMode as SimPitch, RateConfig, RateKind};

    let cases = [
        ("double_time", RateConfig::double_time(1.5)),
        ("half_time", RateConfig::half_time(0.75)),
        ("wind_up", RateConfig::wind_up(1.0, 1.5)),
    ];
    for (name, rate) in cases {
        let mods = Mods {
            rate: Some(rate),
            ..Default::default()
        };
        let (tempo, pitch) = tempo_for_mods(mods, 6.0);
        let expected_pitch = match rate.pitch {
            SimPitch::Preserve => rbaudio::PitchMode::Preserve,
            SimPitch::FollowRate => rbaudio::PitchMode::FollowRate,
        };
        assert_eq!(pitch, expected_pitch, "{name}: pitch policy");

        let mut options = setup(0, AutoPlay::Off);
        options.mods = mods;
        let mut session =
            Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
                Box::new(SilentSink::new(48_000))
            })
            .unwrap();
        let lead = -session.chart_time();
        let index = session.first_local_note().expect("a local object");
        let arrival_s = session.arrival_time_s(index);
        session.set_surface(768, 1360);
        session.play(0).unwrap();

        session.advance(500_000_000).unwrap();
        let t_half = session.chart_time();
        let expected_half = match rate.kind {
            RateKind::DoubleTime => -lead + 0.5 * 1.5,
            RateKind::HalfTime => -lead + 0.5 * 0.75,
            _ => tempo.chart_at_real_from(-lead, 0.5),
        };
        assert!(
            (t_half - expected_half).abs() < 1e-6,
            "{name}: half-second chart time {t_half} != {expected_half}"
        );
        let half_state = state_value(&session);
        let rate_now = half_state["rate"].as_f64().unwrap();
        let words = session.hud_frame(5).words();
        assert_eq!(words[23], (expected_half * 1000.0).round() as i32);
        assert_eq!(
            words[25],
            (tempo.rate_at_chart(t_half) * 1000.0).round() as i32
        );
        assert!(
            (rate_now - tempo.rate_at_chart(t_half)).abs() < 1e-9,
            "{name}: reported rate {rate_now}"
        );

        let touch_ns = (session.clock.stream_time_for_chart(arrival_s) * 1e9).round() as i64;
        let target = session.target_point(index).unwrap();
        session.push_touch(RawTouch {
            pointer: 1,
            action: TouchAction::Down,
            x: target.0 as f32,
            y: target.1 as f32,
            event_time_ns: touch_ns,
        });
        session.push_touch(RawTouch {
            pointer: 1,
            action: TouchAction::Up,
            x: target.0 as f32,
            y: target.1 as f32,
            event_time_ns: touch_ns + 8_000_000,
        });
        let judged_ns = (touch_ns as u128) + 150_000_000;
        session.advance(judged_ns).unwrap();
        let judged = state_value(&session);
        assert_eq!(
            judged["just"], 1,
            "{name}: the on-arrival touch hits JUST: {judged}"
        );
        assert_eq!(judged["miss"], 0, "{name}: no miss: {judged}");
        assert_eq!(judged["unranked"], false, "{name}");
        let expected_multiplier = mods.score_multiplier();
        let (start_multiplier, end_multiplier) = mods.score_multiplier_range();
        assert!(
            (judged["score_multiplier"].as_f64().unwrap() - expected_multiplier).abs() < 1e-12,
            "{name}: score_multiplier"
        );
        assert_eq!(
            judged["score_multiplier_range"],
            serde_json::json!([start_multiplier, end_multiplier]),
            "{name}"
        );
        assert_eq!(
            judged["mods"],
            serde_json::json!([rate.kind.id()]),
            "{name}"
        );

        let paused_t = session.chart_time();
        session.pause();
        session.advance(judged_ns + 500_000_000).unwrap();
        assert_eq!(session.chart_time(), paused_t, "{name}: paused time holds");
        let resume_ns = judged_ns + 500_000_000;
        session.resume(resume_ns);
        session.advance(resume_ns + 250_000_000).unwrap();
        let expected_resume = tempo.chart_at_real_from(paused_t, 0.25);
        assert!(
            (session.chart_time() - expected_resume).abs() < 1e-3,
            "{name}: resume chart time {} != {expected_resume}",
            session.chart_time()
        );
        session.advance(60_000_000_000).unwrap();
        assert_eq!(session.phase(), Phase::Ended, "{name}: reaches Ended");

        // AutoPlay pre-schedules its effects through the same tempo map.
        let scheduled = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, u64)>::new()));
        let muted = std::sync::Arc::new(std::sync::Mutex::new(Vec::<bool>::new()));
        let sink_scheduled = std::sync::Arc::clone(&scheduled);
        let sink_muted = std::sync::Arc::clone(&muted);
        let mut auto_options = setup(0, AutoPlay::On);
        auto_options.mods = mods;
        let mut auto = Session::with_setup(
            loaded(chart_with(120.0, note_json(0, 3))),
            auto_options,
            move |_| {
                Box::new(RecordingSink {
                    scheduled: sink_scheduled,
                    muted: sink_muted,
                })
            },
        )
        .unwrap();
        auto.set_sfx_config(SfxConfig {
            hit_gain: 1.0,
            correct_gain: 0.0,
        });
        auto.play(0).unwrap();
        let rows = scheduled.lock().unwrap().clone();
        let expected_frame = (tempo.real_time_from(-lead, arrival_s) * 48_000.0).round() as u64;
        assert!(
            rows.iter()
                .any(|(key, frame)| key == "hit_just" && *frame == expected_frame),
            "{name}: scheduled SFX frames {rows:?} lack hit_just at {expected_frame}"
        );
        assert!(
            muted.lock().unwrap().iter().all(|muted| !*muted),
            "{name}: rate-only mods keep the song unmuted"
        );
    }
}

#[test]
fn sudden_death_mod_fails_on_a_local_miss() {
    let mut options = setup(0, AutoPlay::Off);
    options.mods = rbsim::Mods {
        sudden_death: true,
        ..Default::default()
    };
    let mut session =
        Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
            Box::new(SilentSink::new(48_000))
        })
        .unwrap();
    session.play(0).unwrap();
    let lead = -session.chart_time();
    session
        .advance(((lead + 5.0) * 1e9).round() as u128)
        .unwrap();
    assert_eq!(session.phase(), Phase::Ended);
    assert!(!session.result_is_clear(), "a failed mod run is not clear");
    let state = state_value(&session);
    assert_eq!(state["failure_reason"], "sudden_death");
    assert_eq!(state["unranked"], false);
    assert_eq!(state["mods"], serde_json::json!(["sudden_death"]));
    assert_eq!(state["normal_clear"], false);
}

#[test]
fn perfect_mod_fails_on_a_local_great() {
    let mut options = setup(0, AutoPlay::Off);
    options.mods = rbsim::Mods {
        perfect: true,
        ..Default::default()
    };
    let mut session =
        Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
            Box::new(SilentSink::new(48_000))
        })
        .unwrap();
    session.set_surface(768, 1360);
    session.play(0).unwrap();
    let lead = -session.chart_time();
    let index = session.first_local_note().expect("a local object");
    let target = session.target_point(index).unwrap();
    let arrival_ns = ((lead + session.arrival_time_s(index)) * 1e9).round() as i64;
    // Four frames late is inside GREAT, outside JUST.
    let event_ns = arrival_ns + 66_666_667;
    session.push_touch(RawTouch {
        pointer: 1,
        action: TouchAction::Down,
        x: target.0 as f32,
        y: target.1 as f32,
        event_time_ns: event_ns,
    });
    session.push_touch(RawTouch {
        pointer: 1,
        action: TouchAction::Up,
        x: target.0 as f32,
        y: target.1 as f32,
        event_time_ns: event_ns + 8_000_000,
    });
    session.advance((event_ns as u128) + 100_000_000).unwrap();
    let judged = state_value(&session);
    assert_eq!(judged["great"], 1, "the late touch is a GREAT: {judged}");
    assert_eq!(judged["unranked"], false);
    assert_eq!(judged["mods"], serde_json::json!(["perfect"]));
    session
        .advance(((lead + 5.0) * 1e9).round() as u128)
        .unwrap();
    assert_eq!(session.phase(), Phase::Ended);
    assert!(!session.result_is_clear());
    let state = state_value(&session);
    assert_eq!(state["failure_reason"], "perfect");
    assert_eq!(state["unranked"], false);
    assert_eq!(state["normal_clear"], false);
}

#[test]
fn muted_mod_silences_the_song_but_records_the_trace() {
    let muted_log = std::sync::Arc::new(std::sync::Mutex::new(Vec::<bool>::new()));
    let scheduled = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, u64)>::new()));
    let sink_muted = std::sync::Arc::clone(&muted_log);
    let sink_scheduled = std::sync::Arc::clone(&scheduled);
    let mut options = setup(0, AutoPlay::Off);
    options.mods = rbsim::Mods {
        muted: true,
        ..Default::default()
    };
    let mut session = Session::with_setup(
        loaded(chart_with(120.0, note_json(0, 3))),
        options,
        move |_| {
            Box::new(RecordingSink {
                scheduled: sink_scheduled,
                muted: sink_muted,
            })
        },
    )
    .unwrap();
    assert_eq!(muted_log.lock().unwrap().as_slice(), &[true]);
    let state = state_value(&session);
    assert_eq!(state["unranked"], false);
    assert_eq!(state["score_multiplier"], 1.0);
    assert_eq!(state["mods"], serde_json::json!(["muted"]));
    assert_eq!(
        state["mods_snapshot"]["enabled"],
        serde_json::json!(["muted"])
    );
    session.set_surface(768, 1360);
    session.play(0).unwrap();
    session.push_touch(RawTouch {
        pointer: 1,
        action: TouchAction::Down,
        x: 384.0,
        y: 600.0,
        event_time_ns: 8_000_000_000,
    });
    assert_eq!(session.input_trace.len(), 1, "ranked runs record the trace");
}

#[test]
fn autoplay_and_relax_mod_conflict_is_rejected_at_setup() {
    let mut options = setup(0, AutoPlay::On);
    options.mods = rbsim::Mods {
        relax: true,
        ..Default::default()
    };
    let error =
        match Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
            Box::new(SilentSink::new(48_000))
        }) {
            Ok(_) => panic!("autoplay + relax must be rejected"),
            Err(error) => error,
        };
    assert!(error.contains("autoplay and relax"), "{error}");
    let mut options = setup(0, AutoPlay::Off);
    options.mods = rbsim::Mods {
        autoplay: true,
        relax: true,
        ..Default::default()
    };
    let error =
        match Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
            Box::new(SilentSink::new(48_000))
        }) {
            Ok(_) => panic!("mods autoplay + relax must be rejected"),
            Err(error) => error,
        };
    assert!(error.contains("autoplay and relax"), "{error}");
}

#[test]
fn nightcore_installs_bpm_beat_schedule_on_audio_sink() {
    struct NightcoreRecorder {
        beats: std::sync::Arc<std::sync::Mutex<Vec<(f64, u8)>>>,
    }
    impl AudioSink for NightcoreRecorder {
        fn set_nightcore_beats(&self, beats: &[(f64, u8)], _lead_s: f64, _tempo: rbtime::TempoMap) {
            *self.beats.lock().unwrap() = beats.to_vec();
        }
        fn sample_rate(&self) -> u32 {
            48_000
        }
        fn prepare(&mut self) {}
        fn start(&mut self, now_ns: rbtime::MonotonicNs) -> rbtime::Anchor {
            rbtime::Anchor {
                monotonic_ns: now_ns,
                audio_frames: 0,
            }
        }
        fn latest_anchor(&self) -> Option<rbtime::Anchor> {
            None
        }
        fn pause(&mut self) {}
        fn resume(&mut self, now_ns: rbtime::MonotonicNs, chart_frames: u64) -> rbtime::Anchor {
            rbtime::Anchor {
                monotonic_ns: now_ns,
                audio_frames: chart_frames,
            }
        }
        fn stop(&mut self) {}
    }

    let recorded = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut options = setup(0, AutoPlay::On);
    options.mods = rbsim::Mods {
        rate: Some(rbsim::RateConfig::nightcore(1.5)),
        ..Default::default()
    };
    let handle = std::sync::Arc::clone(&recorded);
    let mut session =
        Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
            Box::new(NightcoreRecorder { beats: handle })
        })
        .unwrap();
    session.play(0).unwrap();
    let beats = recorded.lock().unwrap();
    assert!(!beats.is_empty(), "Nightcore must schedule beat percussion");
    assert_eq!(beats[0].1, rbsim::runtime::NIGHTCORE_FINISH);
    assert_eq!(beats[1].1, rbsim::runtime::NIGHTCORE_HAT);
    assert_eq!(beats[2].1, rbsim::runtime::NIGHTCORE_CLAP);
    assert_eq!(beats[3].1, rbsim::runtime::NIGHTCORE_HAT);
}

fn chart_with_notes(notes: Vec<serde_json::Value>) -> rbchart::Chart {
    let count = notes.len();
    let chart = serde_json::json!({
        "header": 1179009618u32,
        "type": 20,
        "startbpm": 120.0,
        "length": 6000,
        "numnotes": count,
        "numbpmchanges": 0,
        "numgeneratednotes": count,
        "numsopoints": 0,
        "notes": notes,
        "bpmchanges": [],
        "sopoints": []
    });
    rbchart::Chart::from_json(&chart.to_string()).unwrap()
}

fn projection_for(
    width: u32,
    height: u32,
    perspective: PlayfieldPerspective,
) -> PlayfieldProjection {
    PlayfieldView {
        width,
        height,
        fit: Fit::WidthFirst,
        perspective,
    }
    .projection()
}

fn state_hits(session: &Session) -> (u64, u64) {
    let state: serde_json::Value = serde_json::from_str(&session.state_json().unwrap()).unwrap();
    let hits = ["just", "great", "good"]
        .iter()
        .map(|key| state[*key].as_u64().unwrap())
        .sum();
    (hits, state["miss"].as_u64().unwrap())
}

#[test]
fn tilted_landscape_touch_hits_judge_line_and_top_notes() {
    let perspective = PlayfieldPerspective {
        enabled: true,
        ..PlayfieldPerspective::default()
    };
    assert_eq!(perspective.tilt_deg, 45.0);
    let proj = projection_for(1600, 720, perspective);
    let flat = projection_for(1600, 720, PlayfieldPerspective::default());
    assert!(proj.is_perspective);

    for (label, note) in [("judge-line", note_json(0, 3)), ("top", note_json(1, 0))] {
        let mut session = Session::with_setup(
            loaded(chart_with(120.0, note)),
            setup(0, AutoPlay::Off),
            |_| Box::new(SilentSink::new(48_000)),
        )
        .unwrap();
        session.set_surface(1600, 720);
        session.set_perspective(perspective);
        session.play(0).unwrap();

        let index = session.first_local_note().expect("a local note");
        let (lx, ly) = session.target_point(index).unwrap();
        let arrival = session.arrival_time_s(index);
        let event_time_ns = ((session.lead_s + arrival) * 1e9).round() as i64;
        let [px, py] = proj.logical_to_pixel(lx as f32, ly as f32).unwrap();
        assert_ne!(
            flat.pixel_to_logical(px, py),
            Some((lx, ly)),
            "{label}: a flat mapping would miss the tilted touch point"
        );

        session.push_touch(RawTouch {
            pointer: 1,
            action: TouchAction::Down,
            x: px,
            y: py,
            event_time_ns,
        });

        let down = session
            .input_trace
            .iter()
            .find(|event| event.pointer == 1)
            .expect("press recorded in trace");
        assert_eq!((down.x, down.y), (lx, ly), "{label} inverse projection");

        let now = ((session.lead_s + arrival + 0.1) * 1e9).round() as u128;
        session.advance(now).unwrap();
        assert_eq!(
            state_hits(&session),
            (1, 0),
            "{label} note must hit at its tilted screen position"
        );
    }
}

#[test]
fn landscape_2d_width_first_uses_letterbox_to_hit_upper_and_lower_halves() {
    let perspective = PlayfieldPerspective::default();
    let proj = projection_for(1600, 720, perspective);
    assert!(!proj.is_perspective);
    let [origin_x, origin_y] = proj.logical_to_pixel(0.0, 0.0).unwrap();
    assert!((origin_x - (1600.0 - 768.0 * 720.0 / 1360.0) * 0.5).abs() < 1e-3);
    assert!(origin_y.abs() < 1e-3);

    let mut upper = note_json(0, 2);
    upper["side"] = 0.into();
    let mut lower = note_json(0, 4);
    lower["starttime"] = 600.into();
    lower["side"] = 1.into();
    lower["id"] = 1.into();
    lower["chainid"] = 1.into();
    let chart = chart_with_notes(vec![upper, lower]);

    let mut options = setup(0, AutoPlay::Off);
    options.player_side = 2;
    let mut session = Session::with_setup(loaded(chart), options, |_| {
        Box::new(SilentSink::new(48_000))
    })
    .unwrap();
    session.set_surface(1600, 720);
    session.set_perspective(perspective);
    session.play(0).unwrap();

    for (index, pointer) in [(0_usize, 1_u32), (1, 2)] {
        let (lx, ly) = session.target_point(index).unwrap();
        let arrival = session.arrival_time_s(index);
        let event_time_ns = ((session.lead_s + arrival) * 1e9).round() as i64;
        let [px, py] = proj.logical_to_pixel(lx as f32, ly as f32).unwrap();
        session.push_touch(RawTouch {
            pointer: pointer as i32,
            action: TouchAction::Down,
            x: px,
            y: py,
            event_time_ns,
        });
        let down = session
            .input_trace
            .iter()
            .find(|event| event.pointer == pointer)
            .expect("press recorded in trace");
        assert_eq!((down.x, down.y), (lx, ly));
    }
    assert!(
        session.target_point(0).unwrap().1 < 500,
        "first note sits on the upper judge line"
    );
    assert!(
        session.target_point(1).unwrap().1 > 900,
        "second note sits on the lower judge line"
    );

    let second_arrival = session.arrival_time_s(1);
    let now = ((session.lead_s + second_arrival + 0.1) * 1e9).round() as u128;
    session.advance(now).unwrap();
    assert_eq!(state_hits(&session), (2, 0));
}

#[test]
fn dual_play_perspective_stays_flat_2d_for_inverse_touch() {
    let perspective = PlayfieldPerspective {
        enabled: true,
        tilt_deg: 45.0,
        lane_cover: 0.3,
        scene_scale: 1.1,
    };
    let tilted = projection_for(1600, 720, perspective);
    assert!(tilted.is_perspective);

    let mut upper = note_json(0, 2);
    upper["side"] = 0.into();
    let mut lower = note_json(0, 4);
    lower["starttime"] = 600.into();
    lower["side"] = 1.into();
    lower["id"] = 1.into();
    lower["chainid"] = 1.into();
    let chart = chart_with_notes(vec![upper, lower]);

    let mut options = setup(0, AutoPlay::Off);
    options.player_side = 2;
    let mut session = Session::with_setup(loaded(chart), options, |_| {
        Box::new(SilentSink::new(48_000))
    })
    .unwrap();
    session.set_surface(1600, 720);
    session.set_perspective(perspective);

    let proj = session.playfield_projection();
    assert_eq!(
        proj,
        projection_for(
            1600,
            720,
            PlayfieldPerspective {
                enabled: false,
                ..perspective
            }
        )
    );
    assert!(!proj.is_perspective);

    session.play(0).unwrap();
    for (index, pointer) in [(0_usize, 1_u32), (1, 2)] {
        let (lx, ly) = session.target_point(index).unwrap();
        let arrival = session.arrival_time_s(index);
        let event_time_ns = ((session.lead_s + arrival) * 1e9).round() as i64;
        let [px, py] = proj.logical_to_pixel(lx as f32, ly as f32).unwrap();
        session.push_touch(RawTouch {
            pointer: pointer as i32,
            action: TouchAction::Down,
            x: px,
            y: py,
            event_time_ns,
        });
        let down = session
            .input_trace
            .iter()
            .find(|event| event.pointer == pointer)
            .expect("press recorded in trace");
        assert_eq!((down.x, down.y), (lx, ly));
    }

    let second_arrival = session.arrival_time_s(1);
    let now = ((session.lead_s + second_arrival + 0.1) * 1e9).round() as u128;
    session.advance(now).unwrap();
    assert_eq!(state_hits(&session), (2, 0));
}

#[test]
fn state_json_reports_live_life_life_max_and_gauge_mode() {
    let mut options = setup(0, AutoPlay::Off);
    options.gauge_mode = rbsim::GaugeMode::Hard;
    let mut session =
        Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
            Box::new(SilentSink::new(48_000))
        })
        .unwrap();
    session.set_surface(768, 1360);
    session.play(0).unwrap();
    let index = session.first_local_note().expect("a local object");
    let arrival = session.arrival_time_s(index);
    let before = state_value(&session);
    assert_eq!(before["life"], 1300);
    assert_eq!(before["life_max"], 1300);
    assert_eq!(before["gauge_mode"], "hard");

    let miss_ns = ((session.lead_s + arrival + 1.0) * 1e9).round() as u128;
    session.advance(miss_ns).unwrap();
    let after = state_value(&session);
    let life = session.scene().life[0];
    assert!(
        life.current < life.max,
        "the unplayed note drains HARD life"
    );
    assert_eq!(after["life"], life.current);
    assert_eq!(after["life_max"], life.max);
    assert_eq!(after["gauge_mode"], "hard");
}

#[test]
fn non_auto_mods_record_verifiable_input_traces() {
    let chart = chart_with(120.0, note_json(0, 3));
    let chart_json = chart.to_json().unwrap();
    let cases = [
        (
            "straight_fall",
            rbsim::Mods {
                straight_fall: true,
                ..Default::default()
            },
        ),
        (
            "infinite_just_reflec",
            rbsim::Mods {
                infinite_just_reflec: true,
                ..Default::default()
            },
        ),
        (
            "double_time",
            rbsim::Mods {
                rate: Some(rbsim::RateConfig::double_time(1.5)),
                ..Default::default()
            },
        ),
        (
            "relax",
            rbsim::Mods {
                relax: true,
                ..Default::default()
            },
        ),
    ];
    for (name, mods) in cases {
        let mut options = setup(0, AutoPlay::Off);
        options.mods = mods;
        let mut session = Session::with_setup(loaded(chart.clone()), options, |_| {
            Box::new(SilentSink::new(48_000))
        })
        .unwrap();
        session.set_surface(768, 1366);
        let initial = state_value(&session);
        assert_eq!(initial["unranked"], false, "{name}");
        assert!(initial["score_multiplier"].is_number(), "{name}");
        assert!(initial["score_multiplier_range"].is_array(), "{name}");
        session.play(0).unwrap();
        let lead = -session.chart_time();
        let touch_ns = ((lead + 1.0) * 1e9).round() as i64;
        session.push_touch(RawTouch {
            pointer: 1,
            action: TouchAction::Down,
            x: 384.0,
            y: 600.0,
            event_time_ns: touch_ns,
        });
        session.push_touch(RawTouch {
            pointer: 1,
            action: TouchAction::Up,
            x: 384.0,
            y: 600.0,
            event_time_ns: touch_ns + 8_000_000,
        });
        assert_eq!(session.input_trace.len(), 2, "{name}");
        let end_s = session.playback.end_time();
        session
            .advance(((lead + end_s + 2.0) * 1e9).round() as u128)
            .unwrap();
        assert_eq!(session.phase(), Phase::Ended, "{name}");
        let state = state_value(&session);
        assert_eq!(state["unranked"], false, "{name}");
        let start = state["result_start_ns"].as_u64().unwrap();
        let report_json = session.finished_report(start).unwrap();
        let report: serde_json::Value = serde_json::from_str(&report_json).unwrap();
        assert_eq!(report["unranked"], false, "{name}");
        assert!(report["scoreMultiplier"].is_number(), "{name}");
        let trace = report
            .get("inputTrace")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        assert!(!trace.is_null(), "{name}: inputTrace recorded");
        let verdict = rbviewer_core::replay::verify_replay_json(
            &chart_json,
            "m",
            &trace.to_string(),
            &report_json,
        )
        .unwrap();
        let verdict: serde_json::Value = serde_json::from_str(&verdict).unwrap();
        assert_eq!(verdict["status"], "verified", "{name}: {verdict}");
    }
}

#[test]
fn autoplay_is_unranked_and_omits_the_input_trace() {
    let mut session = Session::with_setup(
        loaded(chart_with(120.0, note_json(0, 3))),
        setup(0, AutoPlay::On),
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    session.play(0).unwrap();
    let lead = -session.chart_time();
    let end_s = session.playback.end_time();
    session
        .advance(((lead + end_s + 2.0) * 1e9).round() as u128)
        .unwrap();
    assert_eq!(session.phase(), Phase::Ended);
    let state = state_value(&session);
    assert_eq!(state["unranked"], true);
    let start = state["result_start_ns"].as_u64().unwrap();
    let report: serde_json::Value =
        serde_json::from_str(&session.finished_report(start).unwrap()).unwrap();
    assert_eq!(report["unranked"], true);
    assert!(report.get("inputTrace").is_none());
}

/// 真实 SFX 日志：记录 `trigger_sfx` / `schedule_sfx` / 循环与释放调用，供预发声与去重断言。
#[derive(Default)]
struct SfxLog {
    triggered: Vec<(String, f32)>,
    scheduled: Vec<(String, u64)>,
    loops: Vec<(String, String)>,
    released: Vec<String>,
}

struct SfxLogSink(std::sync::Arc<std::sync::Mutex<SfxLog>>);

impl AudioSink for SfxLogSink {
    fn trigger_sfx(&self, key: &str, gain: f32) -> bool {
        self.0
            .lock()
            .unwrap()
            .triggered
            .push((key.to_owned(), gain));
        true
    }

    fn schedule_sfx(&self, key: &str, _gain: f32, stream_frame: u64) -> bool {
        self.0
            .lock()
            .unwrap()
            .scheduled
            .push((key.to_owned(), stream_frame));
        true
    }

    fn loop_sfx(&self, loop_id: &str, key: &str, _gain: f32) {
        self.0
            .lock()
            .unwrap()
            .loops
            .push((loop_id.to_owned(), key.to_owned()));
    }

    fn release_sfx_loop(&self, loop_id: &str) {
        self.0.lock().unwrap().released.push(loop_id.to_owned());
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

fn sfx_log_session(
    chart: rbchart::Chart,
    autoplay: AutoPlay,
) -> (Session, std::sync::Arc<std::sync::Mutex<SfxLog>>) {
    let log = std::sync::Arc::new(std::sync::Mutex::new(SfxLog::default()));
    let sink_log = std::sync::Arc::clone(&log);
    let mut session = Session::with_setup(loaded(chart), setup(0, autoplay), move |_| {
        Box::new(SfxLogSink(sink_log))
    })
    .unwrap();
    session.set_surface(768, 1360);
    (session, log)
}

/// `SilentSink` / `AnchorSink` 在 `play(0)` 后把流帧 0 放在单调 0，`chart_time(ns) = ns*1e-9 - lead`。
fn chart_ns(session: &Session, chart_s: f64) -> u128 {
    ((session.lead_s + chart_s) * 1e9).round() as u128
}

fn arrival_frame_of(session: &Session, index: usize) -> i32 {
    rbviewer_core::frame_at_time(session.arrival_time_s(index))
}

/// 在逻辑步 `frame` 的中间时刻推进会话：引擎停在该步，下一步是 `frame + 1`。
fn advance_inside_step(session: &mut Session, frame: i32) {
    let inside = rbviewer_core::time_at_frame(frame) + 0.5 / rbviewer_core::LOGIC_HZ;
    session.advance(chart_ns(session, inside)).unwrap();
    assert_eq!(session.playback.logic_frame(), frame);
}

/// 越过步边界进入 `frame` 步：多走 0.05 步（约 0.8 ms），避免纳秒取整把边界落在前一步。
fn advance_into_step(session: &mut Session, frame: i32) {
    let past = rbviewer_core::time_at_frame(frame) + 0.05 / rbviewer_core::LOGIC_HZ;
    session.advance(chart_ns(session, past)).unwrap();
}

fn down_logical(session: &mut Session, pointer: i32, x: i32, y: i32, chart_s: f64) {
    let [px, py] = session
        .playfield_projection()
        .logical_to_pixel(x as f32, y as f32)
        .unwrap();
    session.push_touch(RawTouch {
        pointer,
        action: TouchAction::Down,
        x: px,
        y: py,
        event_time_ns: ((session.lead_s + chart_s) * 1e9).round() as i64,
    });
}

#[test]
fn real_down_prevoices_the_hit_before_the_step_boundary_and_never_repeats() {
    let (mut session, log) = sfx_log_session(chart_with(120.0, note_json(0, 3)), AutoPlay::Off);
    session.set_sfx_config(SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();
    let index = session.first_local_note().expect("a local note");
    let (lx, ly) = session.target_point(index).unwrap();
    let arrival = arrival_frame_of(&session, index);
    // 先推进到到达步（本步无触摸），再在步内按下：due_frame = 到达步 + 1。
    advance_inside_step(&mut session, arrival);
    let press_s = rbviewer_core::time_at_frame(arrival) + 0.5 / rbviewer_core::LOGIC_HZ;
    down_logical(&mut session, 1, lx, ly, press_s);
    assert_eq!(session.pending_touches(), 1);
    {
        let log = log.lock().unwrap();
        // 先红后绿：真实 Down 在判定步之前就已经触发了打击音。
        assert_eq!(
            log.triggered.len(),
            1,
            "Down must pre-voice before the logic step: {:?}",
            log.triggered
        );
        assert_eq!(log.triggered[0].0, "hit_just");
    }
    advance_into_step(&mut session, arrival + 1);
    assert_eq!(session.pending_touches(), 0);
    assert_eq!(state_hits(&session), (1, 0));
    let log = log.lock().unwrap();
    let hits = log
        .triggered
        .iter()
        .filter(|(key, _)| key == "hit_just")
        .count();
    assert_eq!(
        hits, 1,
        "the judgement step must not repeat the pre-voiced hit: {:?}",
        log.triggered
    );
}

/// 命中类音效计数（排除通关/失败提示音 `exc` / `fc`）。
fn hit_voice_count(log: &std::sync::Mutex<SfxLog>, key: &str) -> usize {
    log.lock()
        .unwrap()
        .triggered
        .iter()
        .filter(|(name, _)| name == key)
        .count()
}

/// 所有打击/长押/伤害类音效键（排除与预发声无关的结束提示音）。
fn hit_voices(log: &std::sync::Mutex<SfxLog>) -> Vec<String> {
    log.lock()
        .unwrap()
        .triggered
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| {
            name.starts_with("hit_")
                || name == "bigbang"
                || name == "long_on"
                || name == "long_end"
                || name == "damage"
        })
        .collect()
}

fn chord_and_long_chart() -> rbchart::Chart {
    let make = |id: u8, position: i16, starttime: i32| {
        let mut note = note_json(0, position);
        note["id"] = id.into();
        note["chainid"] = id.into();
        note["starttime"] = starttime.into();
        note
    };
    let mut long = make(2, 4, 1000);
    long["type"] = 1.into();
    long["lolength"] = 500.into();
    chart_with_notes(vec![
        make(0, 3, 0),
        make(1, 5, 0),
        long,
        make(3, 2, 2000),
        make(4, 6, 3000),
    ])
}

#[test]
fn prevoice_matches_judgement_and_score_logs_without_duplicate_voices() {
    let chart = chord_and_long_chart();
    let make_session = |enabled: bool| {
        let (mut session, log) = sfx_log_session(chart.clone(), AutoPlay::Off);
        session.set_sfx_config(SfxConfig {
            hit_gain: if enabled { 1.0 } else { 0.0 },
            correct_gain: if enabled { 0.5 } else { 0.0 },
        });
        session.play(0).unwrap();
        (session, log)
    };
    let (mut enabled, log_enabled) = make_session(true);
    let (mut control, _log_control) = make_session(false);

    let drive_chord = |session: &mut Session| {
        let arrival = arrival_frame_of(session, 0);
        assert_eq!(
            arrival_frame_of(session, 1),
            arrival,
            "chord shares one frame"
        );
        let (x0, y0) = session.target_point(0).unwrap();
        let (x1, y1) = session.target_point(1).unwrap();
        advance_inside_step(session, arrival);
        let press_s = rbviewer_core::time_at_frame(arrival) + 0.5 / rbviewer_core::LOGIC_HZ;
        down_logical(session, 1, x0, y0, press_s);
        down_logical(session, 2, x1, y1, press_s);
        advance_into_step(session, arrival + 1);
    };
    let drive_touch = |session: &mut Session, pointer: i32, index: usize, due: i32| {
        advance_inside_step(session, due - 1);
        let (x, y) = session.target_point(index).unwrap();
        let press_s = rbviewer_core::time_at_frame(due - 1) + 0.5 / rbviewer_core::LOGIC_HZ;
        down_logical(session, pointer, x, y, press_s);
        advance_into_step(session, due);
        assert_eq!(
            session.playback.logic_frame(),
            due,
            "drive_touch must enter the due step"
        );
        assert_eq!(
            session.pending_touches(),
            0,
            "the due step must consume the press"
        );
    };

    for session in [&mut enabled, &mut control] {
        drive_chord(session);
    }
    {
        // 同帧和弦：同一帧同一种声音只响一次，且判定步不再重复。
        assert_eq!(
            hit_voice_count(&log_enabled, "hit_just"),
            1,
            "chord voices: {:?}",
            log_enabled.lock().unwrap().triggered
        );
        assert_eq!(hit_voice_count(&log_enabled, "hit_correct"), 1);
    }

    // 长押头：预发 hit_just + hit_correct + long_on 与 long_loop，判定步不重复。
    let long_arrival = arrival_frame_of(&enabled, 2);
    for session in [&mut enabled, &mut control] {
        advance_inside_step(session, long_arrival);
        let (x, y) = session.target_point(2).unwrap();
        let press_s = rbviewer_core::time_at_frame(long_arrival) + 0.5 / rbviewer_core::LOGIC_HZ;
        down_logical(session, 3, x, y, press_s);
    }
    {
        let log = log_enabled.lock().unwrap();
        let tail: Vec<&str> = log.triggered[2..]
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        assert_eq!(
            tail,
            vec!["hit_just", "hit_correct", "long_on"],
            "long head pre-voice: {:?}",
            log.triggered
        );
        assert_eq!(
            log.loops,
            vec![("keep2".to_owned(), "long_loop".to_owned())]
        );
    }
    for session in [&mut enabled, &mut control] {
        advance_into_step(session, long_arrival + 1);
    }
    {
        assert_eq!(
            hit_voice_count(&log_enabled, "hit_just"),
            2,
            "the long head step must not repeat voices: {:?}",
            log_enabled.lock().unwrap().triggered
        );
        assert_eq!(hit_voice_count(&log_enabled, "hit_correct"), 2);
        assert_eq!(hit_voice_count(&log_enabled, "long_on"), 1);
        assert_eq!(
            log_enabled.lock().unwrap().loops.len(),
            1,
            "the long loop must start once"
        );
    }

    // GREAT 分级：`c0 = -4`，落在 GREAT 窗口。
    let great_arrival = arrival_frame_of(&enabled, 3);
    for session in [&mut enabled, &mut control] {
        drive_touch(session, 4, 3, great_arrival + 5);
    }
    {
        assert_eq!(
            hit_voice_count(&log_enabled, "hit_great"),
            1,
            "one GREAT voice, no duplicate: {:?}",
            log_enabled.lock().unwrap().triggered
        );
    }

    // GOOD 分级：`c0 = 13`，在真实触摸可达窗口内但超过 GREAT 窗口。
    let good_arrival = arrival_frame_of(&enabled, 4);
    for session in [&mut enabled, &mut control] {
        drive_touch(session, 5, 4, good_arrival + 1 - 13);
    }
    {
        assert_eq!(
            hit_voice_count(&log_enabled, "hit_good"),
            1,
            "one GOOD voice, no duplicate: {:?}",
            log_enabled.lock().unwrap().triggered
        );
        assert_eq!(hit_voice_count(&log_enabled, "hit_just"), 2);
        assert_eq!(hit_voice_count(&log_enabled, "hit_great"), 1);
    }

    // 相同输入下，预发声不改变判定日志、哈希或计分状态。
    assert_eq!(
        enabled.playback.judgement_events(),
        control.playback.judgement_events(),
        "pre-voicing must not change the judgement log"
    );
    assert_eq!(enabled.playback.hash(), control.playback.hash());
    assert_eq!(
        enabled.state_json().unwrap(),
        control.state_json().unwrap(),
        "pre-voicing must not change the score/state snapshot"
    );
    let state = state_value(&enabled);
    assert_eq!(state["just"], 3, "chord x2 + long head: {state}");
    assert_eq!(state["great"], 1, "{state}");
    assert_eq!(
        state["good"],
        1,
        "events={:?} log={:?}",
        enabled.playback.judgement_events(),
        log_enabled.lock().unwrap().triggered
    );
    assert_eq!(state["miss"], 0, "{state}");
}

#[test]
fn prevoice_is_silent_for_air_replay_autoplay_disabled_and_outside_window() {
    // 空气触摸：几何上不命中任何对象，不预发声。
    let (mut air, air_log) = sfx_log_session(chart_with(120.0, note_json(0, 3)), AutoPlay::Off);
    air.set_sfx_config(SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.5,
    });
    air.play(0).unwrap();
    let index = air.first_local_note().unwrap();
    let arrival = arrival_frame_of(&air, index);
    advance_inside_step(&mut air, arrival);
    down_logical(
        &mut air,
        1,
        10,
        10,
        rbviewer_core::time_at_frame(arrival) + 0.5 / rbviewer_core::LOGIC_HZ,
    );
    assert!(
        hit_voices(&air_log).is_empty(),
        "an air touch must not pre-voice"
    );

    // 声音禁用：不预发声，判定步也不发声。
    let (mut muted, muted_log) = sfx_log_session(chart_with(120.0, note_json(0, 3)), AutoPlay::Off);
    muted.play(0).unwrap();
    let index = muted.first_local_note().unwrap();
    let (lx, ly) = muted.target_point(index).unwrap();
    let arrival = arrival_frame_of(&muted, index);
    advance_inside_step(&mut muted, arrival);
    let press_s = rbviewer_core::time_at_frame(arrival) + 0.5 / rbviewer_core::LOGIC_HZ;
    down_logical(&mut muted, 1, lx, ly, press_s);
    assert!(hit_voices(&muted_log).is_empty());
    advance_into_step(&mut muted, arrival + 1);
    assert_eq!(state_hits(&muted), (1, 0));
    assert!(
        hit_voices(&muted_log).is_empty(),
        "disabled sfx must stay silent through judgement: {:?}",
        muted_log.lock().unwrap().triggered
    );

    // AutoPlay：按预设时间表排程，不因 Down 预发声。
    let (mut auto, auto_log) = sfx_log_session(chart_with(120.0, note_json(0, 3)), AutoPlay::On);
    auto.set_sfx_config(SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.5,
    });
    auto.play(0).unwrap();
    let index = auto.first_local_note().unwrap();
    let (lx, ly) = auto.target_point(index).unwrap();
    let arrival = arrival_frame_of(&auto, index);
    advance_inside_step(&mut auto, arrival);
    down_logical(
        &mut auto,
        1,
        lx,
        ly,
        rbviewer_core::time_at_frame(arrival) + 0.5 / rbviewer_core::LOGIC_HZ,
    );
    assert!(
        hit_voices(&auto_log).is_empty(),
        "AutoPlay must never pre-voice on a touch: {:?}",
        auto_log.lock().unwrap().triggered
    );

    // 回放：live Down 被忽略，不预发声。
    let chart = chart_with(120.0, note_json(0, 3));
    let (mut replay, replay_log) = sfx_log_session(chart.clone(), AutoPlay::Off);
    replay.set_sfx_config(SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.5,
    });
    let trace = rbviewer_core::replay::InputTrace {
        schema_version: rbviewer_core::replay::TRACE_SCHEMA_VERSION,
        chart_hash: rbviewer_core::replay::chart_hash(&chart).unwrap(),
        difficulty: "m".to_owned(),
        player_side: 0,
        seed: rbviewer_core::DEFAULT_SEED,
        hi_speed: 1.0,
        gauge_mode: "standard".to_owned(),
        show_opponent: true,
        opponent_opacity_percent: 100,
        fall_mode: "arcade".to_owned(),
        judge_area_percent: 100,
        infinite_just_reflec: false,
        mods: Default::default(),
        opponent_level: 10,
        opponent_just_reflec: true,
        complete: true,
        events: Vec::new(),
    };
    replay.begin_replay(&trace).unwrap();
    replay.play(0).unwrap();
    let index = replay.first_local_note().unwrap();
    let (lx, ly) = replay.target_point(index).unwrap();
    let arrival = arrival_frame_of(&replay, index);
    advance_inside_step(&mut replay, arrival);
    let before = replay_log.lock().unwrap().triggered.len();
    down_logical(
        &mut replay,
        1,
        lx,
        ly,
        rbviewer_core::time_at_frame(arrival) + 0.5 / rbviewer_core::LOGIC_HZ,
    );
    assert_eq!(
        replay_log.lock().unwrap().triggered.len(),
        before,
        "replay must not pre-voice from a live touch: {:?}",
        replay_log.lock().unwrap().triggered
    );
    assert_eq!(replay.pending_touches(), 0);

    // 窗口外：TOP 对象在出生点几何可命中但时间远在合法窗口外，不得预发声；
    // 正常判定步仍会按真实判定发出 hit_good。
    let top_chart = chart_with(120.0, note_json(1, 0));
    let (mut top, top_log) = sfx_log_session(top_chart, AutoPlay::Off);
    top.set_sfx_config(SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    top.play(0).unwrap();
    // 推进到第 1 步（TOP 对象已在出生点，远未到达）。
    top.advance(chart_ns(
        &top,
        rbviewer_core::time_at_frame(1) + 0.5 / rbviewer_core::LOGIC_HZ,
    ))
    .unwrap();
    let actor_pos = {
        let scene = top.scene();
        let note = scene.notes.first().expect("top note actor");
        (note.x.round() as i32, note.y.round() as i32)
    };
    let touch_s = rbviewer_core::time_at_frame(1) + 0.5 / rbviewer_core::LOGIC_HZ;
    down_logical(&mut top, 1, actor_pos.0, actor_pos.1, touch_s);
    assert!(
        hit_voices(&top_log).is_empty(),
        "a touch far outside the note's timing window must not pre-voice"
    );
    // 真实判定步会按模拟自己的判定发声（证明几何确实可命中，拦截的是预发声窗口）。
    top.advance(chart_ns(
        &top,
        rbviewer_core::time_at_frame(2) + 0.5 / rbviewer_core::LOGIC_HZ,
    ))
    .unwrap();
    let log = top_log.lock().unwrap();
    assert_eq!(
        log.triggered
            .iter()
            .filter(|(key, _)| key == "hit_good")
            .count(),
        1,
        "the judgement step still sounds its GOOD hit: {:?}",
        log.triggered
    );
}

#[test]
fn session_switch_resets_prevoiced_state() {
    let (mut session, log) = sfx_log_session(chart_with(120.0, note_json(0, 3)), AutoPlay::Off);
    session.set_sfx_config(SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    let press_once = |session: &mut Session| {
        session.play(0).unwrap();
        let index = session.first_local_note().unwrap();
        let (lx, ly) = session.target_point(index).unwrap();
        let arrival = arrival_frame_of(session, index);
        advance_inside_step(session, arrival);
        let press_s = rbviewer_core::time_at_frame(arrival) + 0.5 / rbviewer_core::LOGIC_HZ;
        down_logical(session, 1, lx, ly, press_s);
        advance_into_step(session, arrival + 1);
    };
    press_once(&mut session);
    assert_eq!(
        hit_voice_count(&log, "hit_just"),
        1,
        "first run pre-voices once: {:?}",
        log.lock().unwrap().triggered
    );
    session.stop().unwrap();
    assert_eq!(session.pending_touches(), 0);
    press_once(&mut session);
    assert_eq!(
        hit_voice_count(&log, "hit_just"),
        2,
        "a restarted session must pre-voice again, not inherit the old dedupe/reservation"
    );
}

/// 可注入锚点的沉：`latest_anchor` 返回自上次读取以来最新的一条。
struct AnchorSink(std::sync::Arc<std::sync::Mutex<Vec<Anchor>>>);

impl AudioSink for AnchorSink {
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
        let mut guard = self.0.lock().unwrap();
        let last = guard.pop();
        guard.clear();
        last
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

#[test]
fn backward_clock_correction_never_rewinds_or_tampers_judgement() {
    let anchors = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink_anchors = std::sync::Arc::clone(&anchors);
    let mut first = note_json(0, 3);
    first["id"] = 0.into();
    first["chainid"] = 0.into();
    let mut second = note_json(0, 5);
    second["id"] = 1.into();
    second["chainid"] = 1.into();
    // 40 ms → start_frames = trunc(2.4) = 2 → arrival = 140，紧接第一音符。
    second["starttime"] = 40.into();
    let chart = chart_with_notes(vec![first, second]);
    let mut session = Session::with_setup(loaded(chart), setup(0, AutoPlay::Off), move |_| {
        Box::new(AnchorSink(sink_anchors))
    })
    .unwrap();
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let arrival0 = arrival_frame_of(&session, 0);
    let (x0, y0) = session.target_point(0).unwrap();
    advance_inside_step(&mut session, arrival0);
    let press_s = rbviewer_core::time_at_frame(arrival0) + 0.5 / rbviewer_core::LOGIC_HZ;
    down_logical(&mut session, 1, x0, y0, press_s);
    advance_into_step(&mut session, arrival0 + 1);
    assert_eq!(state_hits(&session), (1, 0));

    let frame_before = session.playback.logic_frame();
    let events_before = session.playback.judgement_events().to_vec();
    let hash_before = session.playback.hash();
    let chart_before = session.chart_time();

    // 注入一条把谱面时间向后推 12 ms 的 DAC 锚点（快校正后的典型回退）。
    let boundary_ns = chart_ns(&session, chart_before);
    let mono_back = boundary_ns + 8_000_000;
    let chart_back = chart_before - 0.012;
    let audio_s = chart_back + session.lead_s;
    anchors.lock().unwrap().push(Anchor {
        monotonic_ns: mono_back,
        audio_frames: (audio_s * 48_000.0).round() as u64,
    });
    session.advance(mono_back).unwrap();

    assert_eq!(
        session.playback.logic_frame(),
        frame_before,
        "a backward correction must not rewind or rebuild the engine"
    );
    assert_eq!(
        session.playback.judgement_events(),
        events_before.as_slice(),
        "the judgement log must be preserved"
    );
    assert_eq!(session.playback.hash(), hash_before);
    assert!(
        session.chart_time() >= chart_before - 1e-9,
        "presented chart time must not go backwards: {} < {chart_before}",
        session.chart_time()
    );

    // 校正后按真实时钟继续推进：待判的触摸仍在自己的到期步被消费。
    let arrival1 = arrival_frame_of(&session, 1);
    assert_eq!(arrival1, arrival0 + 2);
    let (x1, y1) = session.target_point(1).unwrap();
    let boundary1_delta = (rbviewer_core::time_at_frame(arrival1)
        - (session.clock.chart_time(mono_back).unwrap()))
        * 1e9;
    let touch_ns = mono_back + boundary1_delta.max(0.0).round() as u128;
    session.push_touch(RawTouch {
        pointer: 2,
        action: TouchAction::Down,
        x: {
            let [px, _] = session
                .playfield_projection()
                .logical_to_pixel(x1 as f32, y1 as f32)
                .unwrap();
            px
        },
        y: {
            let [_, py] = session
                .playfield_projection()
                .logical_to_pixel(x1 as f32, y1 as f32)
                .unwrap();
            py
        },
        event_time_ns: touch_ns as i64,
    });
    assert_eq!(session.pending_touches(), 1);
    // 时钟继续走 30 ms，越过第二音符的判定步。
    session.advance(touch_ns + 30_000_000).unwrap();
    assert!(session.playback.logic_frame() >= arrival1);
    let events = session.playback.judgement_events();
    assert!(
        events.len() >= 2,
        "the second touch is still judged: {events:?}"
    );
    assert_eq!(
        events[0], events_before[0],
        "the first judgement must survive the correction and catch-up"
    );
    assert_eq!(state_hits(&session), (2, 0));
}

#[test]
fn a_second_finger_before_the_step_changes_attribution_without_duplicate_voice() {
    let mut first = note_json(0, 3);
    first["id"] = 0.into();
    first["chainid"] = 0.into();
    let mut second = note_json(0, 5);
    second["id"] = 1.into();
    second["chainid"] = 1.into();
    let chart = chart_with_notes(vec![first, second]);
    let make = |enabled: bool| {
        let (mut session, log) = sfx_log_session(chart.clone(), AutoPlay::Off);
        session.set_sfx_config(SfxConfig {
            hit_gain: if enabled { 1.0 } else { 0.0 },
            correct_gain: 0.0,
        });
        session.play(0).unwrap();
        (session, log)
    };
    let (mut enabled, log) = make(true);
    let (mut control, _) = make(false);
    let arrival = arrival_frame_of(&enabled, 0);
    assert_eq!(arrival_frame_of(&enabled, 1), arrival);
    for session in [&mut enabled, &mut control] {
        advance_inside_step(session, arrival);
    }
    let press_s = rbviewer_core::time_at_frame(arrival) + 0.5 / rbviewer_core::LOGIC_HZ;

    // 第一次按下靠近音符 0：立刻预发声。
    let (x0, y0) = enabled.target_point(0).unwrap();
    down_logical(&mut enabled, 1, x0, y0, press_s);
    down_logical(&mut control, 1, x0, y0, press_s);
    assert_eq!(hit_voice_count(&log, "hit_just"), 1);

    // 步前再来一根更靠近对象中心的手指：真实判定会改由它认领音符 0，
    // 但同帧同声音仍只能响一次，且预留按 (frame, note) 匹配，判定步不复响。
    let actor = {
        let scene = enabled.scene();
        let note = scene
            .notes
            .iter()
            .find(|note| note.index == 0)
            .expect("chord note actor");
        (note.x.round() as i32, note.y.round() as i32)
    };
    down_logical(&mut enabled, 2, actor.0, actor.1, press_s);
    down_logical(&mut control, 2, actor.0, actor.1, press_s);
    assert_eq!(
        hit_voice_count(&log, "hit_just"),
        1,
        "attribution change must not repeat the pre-voiced voice: {:?}",
        log.lock().unwrap().triggered
    );
    for session in [&mut enabled, &mut control] {
        advance_into_step(session, arrival + 1);
        assert_eq!(session.pending_touches(), 0);
    }
    assert_eq!(hit_voice_count(&log, "hit_just"), 1);
    assert_eq!(
        enabled.playback.judgement_events(),
        control.playback.judgement_events(),
        "the extra finger must produce the same judgement log"
    );
    assert_eq!(state_value(&enabled)["just"], state_value(&control)["just"]);
    assert_eq!(state_value(&enabled)["just"], 1);
}

#[test]
fn next_step_wait_estimates_the_next_logic_boundary() {
    let mut session = Session::with_setup(
        loaded(chart_with(120.0, note_json(0, 3))),
        setup(0, AutoPlay::Off),
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    // 非 Playing 返回 0，提醒调用方重新检查状态。
    assert_eq!(session.next_step_wait(0), std::time::Duration::ZERO);
    session.play(0).unwrap();
    let t = rbviewer_core::time_at_frame(100) + 0.25 / rbviewer_core::LOGIC_HZ;
    session.advance(chart_ns(&session, t)).unwrap();
    let wait = session.next_step_wait(chart_ns(&session, t));
    let expected = rbviewer_core::time_at_frame(101) - t;
    assert!(
        (wait.as_secs_f64() - expected).abs() < 1e-6,
        "wait {wait:?} != {expected}s"
    );
    // 精确落在边界上时等待完整一步。
    let at_boundary = rbviewer_core::time_at_frame(101);
    let full = session.next_step_wait(chart_ns(&session, at_boundary));
    assert!(
        (full.as_secs_f64() - 1.0 / rbviewer_core::LOGIC_HZ).abs() < 1e-6,
        "boundary wait {full:?}"
    );
    session.pause();
    assert_eq!(
        session.next_step_wait(chart_ns(&session, t)),
        std::time::Duration::ZERO
    );

    // 变速：half-time 0.75 时同一谱面步边界需要更长的真实时间（按速率折算）。
    let mut options = setup(0, AutoPlay::Off);
    options.mods = rbsim::Mods {
        rate: Some(rbsim::RateConfig::half_time(0.75)),
        ..Default::default()
    };
    let mut half = Session::with_setup(loaded(chart_with(120.0, note_json(0, 3))), options, |_| {
        Box::new(SilentSink::new(48_000))
    })
    .unwrap();
    half.play(0).unwrap();
    let chart_s = rbviewer_core::time_at_frame(100) + 0.25 / rbviewer_core::LOGIC_HZ;
    let ns = (half.clock.stream_time_for_chart(chart_s) * 1e9).round() as u128;
    half.advance(ns).unwrap();
    let wait = half.next_step_wait(ns);
    let chart_delta = rbviewer_core::time_at_frame(101) - chart_s;
    let expected = chart_delta / 0.75;
    assert!(
        (wait.as_secs_f64() - expected).abs() < 1e-6,
        "half-time wait {wait:?} != {expected}s"
    );
}

/// 显示采样时刻只在当前逻辑步里取样：落在未来步或过去的步时退回当前时刻的分数，
/// 绝不跨步外插（长押生长与反射顶点都在步边界上变），也不动判定游标。
#[test]
fn display_step_fraction_never_leaves_the_current_logic_step() {
    let mut session = Session::with_setup(
        loaded(chart_with(120.0, note_json(0, 3))),
        setup(0, AutoPlay::Off),
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    session.play(0).unwrap();
    // 游标停在 100 步的中点（0.5 位置）。
    advance_inside_step(&mut session, 100);
    let now = chart_ns(
        &session,
        rbviewer_core::time_at_frame(100) + 0.5 / rbviewer_core::LOGIC_HZ,
    );
    let at = |offset: f64| {
        chart_ns(
            &session,
            rbviewer_core::time_at_frame(100) + offset / rbviewer_core::LOGIC_HZ,
        )
    };

    // 采样时刻在当前步内：用它自己的位置（0.75），与游标所在的 0.5 无关。
    let fraction = session
        .display_step_fraction(at(0.75), now)
        .expect("Playing 有采样分数");
    assert!(
        (fraction - 0.75).abs() < 0.001,
        "当前步内按采样时刻取分数，实际 {fraction}"
    );
    // 采样时刻在还没推进到的下一步：退回当前时刻（0.5），不外插到下一步。
    let next = chart_ns(
        &session,
        rbviewer_core::time_at_frame(101) + 0.25 / rbviewer_core::LOGIC_HZ,
    );
    let fraction = session
        .display_step_fraction(next, now)
        .expect("Playing 有采样分数");
    assert!(
        (fraction - 0.5).abs() < 0.001,
        "未来步不外插，实际 {fraction}"
    );
    // 采样时刻在已经过去的步：同样退回当前时刻。
    let past = chart_ns(
        &session,
        rbviewer_core::time_at_frame(99) + 0.9 / rbviewer_core::LOGIC_HZ,
    );
    let fraction = session
        .display_step_fraction(past, now)
        .expect("Playing 有采样分数");
    assert!(
        (fraction - 0.5).abs() < 0.001,
        "过去的步不回头采样，实际 {fraction}"
    );
    // 采样时刻正好压在步边界上（60 Hz 显示与逻辑步同相时的常态）时分数是 0：场景退到
    // 整像素那一路，与按步边界采样逐位一致。
    let mut aligned = Session::with_setup(
        loaded(chart_with(120.0, note_json(0, 3))),
        setup(0, AutoPlay::Off),
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    aligned.play(0).unwrap();
    let boundary = chart_ns(&aligned, rbviewer_core::time_at_frame(100));
    aligned.advance(boundary).unwrap();
    assert_eq!(aligned.playback.logic_frame(), 100);
    assert_eq!(aligned.display_step_fraction(boundary, boundary), Some(0.0));

    // 判定游标一步都没动：取分数不推进逻辑步。
    let target = at(0.75);
    assert_eq!(session.playback.logic_frame(), 100);
    assert_eq!(session.phase(), Phase::Playing);
    // 非 Playing 没有显示采样时刻，调用方回到步边界采样。
    session.pause();
    assert!(session.display_step_fraction(target, now).is_none());
}
