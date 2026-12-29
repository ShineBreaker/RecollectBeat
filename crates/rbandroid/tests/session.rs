//! Host tests for the portable play session: a song directory becomes a session, the clock
//! drives the cursor to the end, touches map through the letterbox, and the HUD JSON keeps the
//! shape the Kotlin side parses. No real data: the committed synthetic chart stands in for a
//! song.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rbtime::{MonotonicClock, MonotonicNs};
use recollectbeat_player::session::{
    self, AutoPlay, OpponentVisibility, Phase, Session, SessionSetup, SilentSink,
};
use recollectbeat_player::{input, song};

const CHART: &str = include_str!("../../../viewer/tests/fixtures/synthetic.json");

struct FakeClock(AtomicU64);

impl MonotonicClock for FakeClock {
    fn now_ns(&self) -> MonotonicNs {
        u128::from(self.0.load(Ordering::SeqCst))
    }
}

impl FakeClock {
    fn advance_ns(&self, ns: u64) -> MonotonicNs {
        u128::from(self.0.fetch_add(ns, Ordering::SeqCst) + ns)
    }
}

fn write_song_dir(tag: &str) -> PathBuf {
    write_song_dir_with_chart(tag, CHART)
}

fn write_song_dir_with_chart(tag: &str, chart: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rbandroid-session-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes_medium.json"), chart).unwrap();
    std::fs::write(
        dir.join("song.json"),
        r#"{"format":1,"id":"synthetic","title":"Synthetic","artist":"Fixture","version":0,"levels":{"m":5},"charts":{"m":"notes_medium.json"},"cover":null,"audio":null}"#,
    )
    .unwrap();
    dir
}

fn test_note(id: u8, starttime: i32, flytime: i32, side: u8, position: i16) -> serde_json::Value {
    serde_json::json!({
        "starttime": starttime,
        "flytime": flytime,
        "id": id,
        "source": -1,
        "numreflectnotes": 0,
        "reflectnotes": [],
        "numalsoreflectednotes": 0,
        "side": side,
        "istop": 0,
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

fn chart_with_test_notes(
    notes: Vec<serde_json::Value>,
    sopoints: Vec<serde_json::Value>,
) -> String {
    let generated = notes
        .iter()
        .filter(|note| note["magicnumber"].as_u64().unwrap_or(0) & 0x10 != 0)
        .count();
    serde_json::json!({
        "header": 1179009618,
        "type": 20,
        "startbpm": 120.0,
        "length": 6000,
        "numnotes": notes.len(),
        "numbpmchanges": 0,
        "numgeneratednotes": generated,
        "numsopoints": sopoints.len(),
        "notes": notes,
        "bpmchanges": [],
        "sopoints": sopoints
    })
    .to_string()
}

fn chart_with_rival_offset(local_starttime: i32, rival_starttime: i32) -> String {
    chart_with_rival_offset_at(local_starttime, rival_starttime, 3, 3)
}

fn chart_with_rival_offset_at(
    local_starttime: i32,
    rival_starttime: i32,
    local_position: i32,
    rival_position: i32,
) -> String {
    let note = |id: i32, starttime: i32, side: i32, position: i32| {
        serde_json::json!({
            "starttime": starttime,
            "flytime": 2300,
            "id": id,
            "source": -1,
            "numreflectnotes": 0,
            "reflectnotes": [],
            "numalsoreflectednotes": 0,
            "side": side,
            "istop": 0,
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
    };
    serde_json::json!({
        "header": 1179009618,
        "type": 20,
        "startbpm": 120.0,
        "length": 6000,
        "numnotes": 2,
        "numbpmchanges": 0,
        "numgeneratednotes": 2,
        "numsopoints": 0,
        "notes": [
            note(0, local_starttime, 0, local_position),
            note(1, rival_starttime, 1, rival_position)
        ],
        "bpmchanges": [],
        "sopoints": []
    })
    .to_string()
}

fn chart_with_local_pair() -> String {
    let note = |id: i32, position: i32| {
        serde_json::json!({
            "starttime": 0,
            "flytime": 2300,
            "id": id,
            "source": -1,
            "numreflectnotes": 0,
            "reflectnotes": [],
            "numalsoreflectednotes": 0,
            "side": 0,
            "istop": 0,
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
    };
    serde_json::json!({
        "header": 1179009618,
        "type": 20,
        "startbpm": 120.0,
        "length": 6000,
        "numnotes": 2,
        "numbpmchanges": 0,
        "numgeneratednotes": 2,
        "numsopoints": 0,
        "notes": [note(0, 3), note(1, 4)],
        "bpmchanges": [],
        "sopoints": []
    })
    .to_string()
}

fn chart_with_random_lane_pair() -> String {
    let note = |id: i32, starttime: i32, flytime: i32, side: i32| {
        serde_json::json!({
            "starttime": starttime,
            "flytime": flytime,
            "id": id,
            "source": -1,
            "numreflectnotes": 0,
            "reflectnotes": [],
            "numalsoreflectednotes": 0,
            "side": side,
            "istop": 0,
            "type": 0,
            "lolength": 0,
            "position": -1,
            "isset": 0,
            "magicnumber": 16,
            "chainlastid": -1,
            "chainnextid": -1,
            "chainid": 0,
            "chaindeltatime": 0
        })
    };
    serde_json::json!({
        "header": 1179009618,
        "type": 20,
        "startbpm": 120.0,
        "length": 6000,
        "numnotes": 3,
        "numbpmchanges": 0,
        "numgeneratednotes": 3,
        "numsopoints": 0,
        "notes": [
            note(0, 0, 1000, 0),
            note(1, 3000, 2300, 0),
            note(2, 3000, 2300, 1)
        ],
        "bpmchanges": [],
        "sopoints": []
    })
    .to_string()
}

fn state(session: &Session) -> serde_json::Value {
    serde_json::from_str(&session.state_json().unwrap()).unwrap()
}

#[test]
fn render_scene_reuses_buffers_without_changing_the_snapshot() {
    let dir = write_song_dir("render-scene-buffer-reuse");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::On,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();

    let expected = session.scene();
    assert_eq!(session.render_scene(), &expected);
    session.play(0).unwrap();
    for now_ns in [0, 100_000_000, 1_000_000_000, 5_000_000_000, 11_000_000_000] {
        session.advance(now_ns).unwrap();
        let expected = session.scene();
        assert_eq!(session.render_scene(), &expected, "at {now_ns}ns");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

type SoundLog = std::sync::Arc<std::sync::Mutex<Vec<(String, f32)>>>;
type ScheduleLog = std::sync::Arc<std::sync::Mutex<Vec<(String, f32, u64)>>>;
type SoundSnapshot = Vec<(String, f32)>;
type ScheduleSnapshot = Vec<(String, f32, u64)>;

/// A bank-backed sink without a device: every key the session asks for is answered from
/// `bank`, and the ones it provides are logged. Returns the log and the sink factory a session
/// takes.
fn recorder(
    bank: &[&'static str],
) -> (
    SoundLog,
    ScheduleLog,
    impl FnOnce(f64) -> Box<dyn session::AudioSink>,
) {
    struct RecordingSink {
        bank: Vec<&'static str>,
        sounds: SoundLog,
        scheduled: ScheduleLog,
    }
    impl session::AudioSink for RecordingSink {
        fn trigger_sfx(&self, key: &str, gain: f32) -> bool {
            if !self.bank.contains(&key) {
                return false;
            }
            self.sounds.lock().unwrap().push((key.to_owned(), gain));
            true
        }
        fn schedule_sfx(&self, key: &str, gain: f32, stream_frame: u64) -> bool {
            if !self.trigger_sfx(key, gain) {
                return false;
            }
            self.scheduled
                .lock()
                .unwrap()
                .push((key.to_owned(), gain, stream_frame));
            true
        }
        fn schedule_loop_sfx(&self, loop_id: &str, key: &str, gain: f32, stream_frame: u64) {
            self.scheduled
                .lock()
                .unwrap()
                .push((format!("{loop_id}:{key}"), gain, stream_frame));
        }
        fn release_sfx_loop_at(&self, loop_id: &str, stream_frame: u64) {
            self.scheduled
                .lock()
                .unwrap()
                .push((format!("{loop_id}:release"), 0.0, stream_frame));
        }
        fn sample_rate(&self) -> u32 {
            48_000
        }
        fn prepare(&mut self) {}
        fn start(&mut self, now_ns: MonotonicNs) -> rbtime::Anchor {
            rbtime::Anchor {
                monotonic_ns: now_ns,
                audio_frames: 0,
            }
        }
        fn latest_anchor(&self) -> Option<rbtime::Anchor> {
            None
        }
        fn pause(&mut self) {}
        fn resume(&mut self, now_ns: MonotonicNs, chart_frames: u64) -> rbtime::Anchor {
            rbtime::Anchor {
                monotonic_ns: now_ns,
                audio_frames: chart_frames,
            }
        }
        fn stop(&mut self) {}
    }
    let sounds: SoundLog = Default::default();
    let scheduled: ScheduleLog = Default::default();
    let sink = RecordingSink {
        bank: bank.to_vec(),
        sounds: std::sync::Arc::clone(&sounds),
        scheduled: std::sync::Arc::clone(&scheduled),
    };
    (sounds, scheduled, |_| Box::new(sink))
}

const LOCAL_BANK: [&str; 4] = ["hit_just", "hit_great", "hit_good", "hit_correct"];

fn top_note(id: u8, starttime: i32, flytime: i32, side: u8, position: i16) -> serde_json::Value {
    let mut note = test_note(id, starttime, flytime, side, position);
    note["istop"] = 1.into();
    note
}

fn long_note(
    id: u8,
    starttime: i32,
    flytime: i32,
    side: u8,
    position: i16,
    lolength: u16,
) -> serde_json::Value {
    let mut note = test_note(id, starttime, flytime, side, position);
    note["type"] = 1.into();
    note["lolength"] = lolength.into();
    note
}

fn manual_session(
    tag: &str,
    chart: &str,
    bank: &[&'static str],
) -> (PathBuf, SoundLog, ScheduleLog, Session) {
    let dir = write_song_dir_with_chart(tag, chart);
    let (sounds, scheduled, sink) = recorder(bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    (dir, sounds, scheduled, session)
}

fn wide_pair() -> String {
    let mut local = test_note(0, 0, 2300, 0, 3);
    let mut rival = test_note(1, 900, 2300, 1, 3);
    local["type"] = 3.into();
    rival["type"] = 3.into();
    chart_with_test_notes(vec![local, rival], vec![])
}

#[test]
fn skin_sfx_wide_hits_milestones_and_misses_are_independent() {
    let bank = [
        "hit_just",
        "rival",
        "bigbang",
        "bigbang_rival",
        "damage",
        "fc",
        "exc",
    ];
    let (dir, sounds, scheduled, mut session) = manual_session("skin-wide", &wide_pair(), &bank);
    session.play(0).unwrap();
    assert_eq!(scheduled.lock().unwrap()[0].0, "bigbang_rival");
    let (x, y) = session.target_point(0).unwrap();
    let ns = ((session::LEAD_S + session.arrival_time_s(0)) * 1e9).round() as i64;
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: ns,
    });
    session.advance(ns as u128 + 100_000_000).unwrap();
    session.advance(12_000_000_000).unwrap();
    let keys = || {
        sounds
            .lock()
            .unwrap()
            .iter()
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>()
    };
    let mut played = keys();
    played.sort();
    assert_eq!(played, ["bigbang", "bigbang_rival", "exc"]);

    session.stop().unwrap();
    sounds.lock().unwrap().clear();
    session.play(0).unwrap();
    session.advance(12_000_000_000).unwrap();
    assert_eq!(keys(), ["bigbang_rival", "damage"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn skin_sfx_autoplay_wide_fallback_and_exc_fallback() {
    // Mixed chords must still use one attack per side when the wide samples are absent.
    let mut notes = vec![
        test_note(0, 0, 2300, 0, 1),
        test_note(1, 0, 2300, 0, 5),
        test_note(2, 900, 2300, 1, 1),
        test_note(3, 900, 2300, 1, 5),
    ];
    notes[0]["type"] = 3.into();
    notes[3]["type"] = 3.into();
    let chart = chart_with_test_notes(notes, vec![]);
    let dir = write_song_dir_with_chart("skin-wide-auto", &chart);
    let (sounds, scheduled, sink) = recorder(&["hit_just", "rival", "fc"]);
    let mut session = Session::with_audio_gauge(
        song::load_dir(&dir, "m").unwrap(),
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        OpponentVisibility::Shown,
        AutoPlay::On,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 0.5,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();
    assert_eq!(scheduled.lock().unwrap().len(), 2);
    session.advance(12_000_000_000).unwrap();
    assert_eq!(
        *sounds.lock().unwrap(),
        [
            ("hit_just".into(), 0.5),
            ("rival".into(), 0.3),
            ("fc".into(), 1.0)
        ]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rival_hits_sound_whether_or_not_the_opponent_half_is_drawn() {
    let dir = write_song_dir_with_chart(
        "rival_hits_sound_whether_or_not_the_opponent_half_is_drawn",
        &chart_with_rival_offset(0, 600),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (sounds, _, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    // Game mode without input: the local half misses, so only the independent rival hit sounds.
    // The opponent half is hidden (`show_opponent` false) and must still be heard.
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::Off,
        100,
        30,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 1.0,
    });
    session.play(0).unwrap();
    session.advance(12_000_000_000).unwrap();
    let sounds = sounds.lock().unwrap().clone();
    assert!(
        sounds.iter().all(|(key, _)| key == "rival"),
        "the hidden rival half still sounds, and nothing else does: {sounds:?}"
    );
    assert_eq!(
        sounds.len(),
        1,
        "the independent rival object sounds: {sounds:?}"
    );
    assert!(
        sounds.iter().all(|(_, gain)| (gain - 0.6).abs() < 1.0e-6),
        "the rival voice rides at RIVAL_GAIN: {sounds:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rival_hits_fall_back_to_the_graded_tap_without_a_rival_voice() {
    let dir = write_song_dir_with_chart(
        "rival_hits_fall_back_to_the_graded_tap_without_a_rival_voice",
        &chart_with_rival_offset(0, 600),
    );
    let (sounds, _, sink) = recorder(&LOCAL_BANK);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::Off,
        100,
        30,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 1.0,
    });
    session.play(0).unwrap();
    session.advance(12_000_000_000).unwrap();
    let sounds = sounds.lock().unwrap().clone();
    // The CPU lands on time, so the graded tap is the JUST one; no accent for the rival half.
    assert!(
        sounds.iter().all(|(key, _)| key == "hit_just"),
        "no rival voice means the graded tap: {sounds:?}"
    );
    assert_eq!(
        sounds.len(),
        1,
        "the independent rival object sounds: {sounds:?}"
    );
    assert!(
        sounds.iter().all(|(_, gain)| (gain - 0.6).abs() < 1.0e-6),
        "the fallback keeps the rival gain: {sounds:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn autoplay_sounds_both_halves_and_keeps_the_just_accent_local() {
    let dir = write_song_dir("autoplay_sounds_both_halves_and_keeps_the_just_accent_local");
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (sounds, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let chart = loaded.chart.clone();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::On,
        100,
        30,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 1.0,
    });
    let start_time = session.chart_time();
    session.play(0).unwrap();
    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        !scheduled.is_empty(),
        "AutoPlay schedules hit audio before advancing"
    );
    assert!(scheduled.windows(2).all(|pair| pair[0].2 <= pair[1].2));
    let mut reference = rbviewer_core::Playback::new(
        chart,
        rbviewer_core::Options {
            mode: rbviewer_core::Mode::Auto,
            ..Default::default()
        },
    )
    .unwrap();
    reference
        .advance_to(rbviewer_core::time_at_frame(reference.end_frame()))
        .unwrap();
    for event in reference.judgement_events() {
        if !matches!(
            event.kind,
            rbsim::EventKind::Hit | rbsim::EventKind::PointKeep
        ) {
            continue;
        }
        let rival = event.player != 0;
        let key = if rival { "rival" } else { "hit_just" };
        let gain = if rival { 0.6 } else { 1.0 };
        let stream_frame =
            ((rbviewer_core::time_at_frame(event.frame) - start_time) * 48_000.0).round() as u64;
        assert!(
            scheduled
                .iter()
                .any(|(scheduled_key, scheduled_gain, frame)| {
                    scheduled_key == key
                        && (*scheduled_gain - gain).abs() < 1.0e-6
                        && *frame == stream_frame
                }),
            "{key} is scheduled at the judgement's exact output frame {stream_frame}"
        );
        if !rival {
            assert!(scheduled.iter().any(|(scheduled_key, _, frame)| {
                scheduled_key == "hit_correct" && *frame == stream_frame
            }));
        }
    }
    session.advance(12_000_000_000).unwrap();
    let sounds = sounds.lock().unwrap().clone();
    let count = |name: &str| sounds.iter().filter(|(key, _)| key == name).count();
    assert!(count("hit_just") > 0, "the local half sounds: {sounds:?}");
    assert!(
        count("rival") >= 9,
        "the rival half sounds beside the local one: {sounds:?}"
    );
    // Every local JUST (taps and switch points alike) layers the accent; rival JUSTs do not.
    assert_eq!(
        count("hit_just"),
        count("hit_correct"),
        "only the local half gets the accent: {sounds:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[derive(Default)]
struct AudioLog {
    loops: Vec<String>,
    hits: Vec<String>,
    released_all: usize,
    events: Vec<&'static str>,
}

struct AudioLogSink(Arc<Mutex<AudioLog>>);

impl session::AudioSink for AudioLogSink {
    fn schedule_sfx(&self, key: &str, _gain: f32, stream_frame: u64) -> bool {
        let mut log = self.0.lock().unwrap();
        log.hits.push(format!("{key}@{stream_frame}"));
        log.events.push("schedule");
        true
    }
    fn loop_sfx(&self, loop_id: &str, key: &str, _gain: f32) {
        self.0
            .lock()
            .unwrap()
            .loops
            .push(format!("{loop_id}:{key}"));
    }
    fn schedule_loop_sfx(&self, loop_id: &str, key: &str, _gain: f32, _stream_frame: u64) {
        self.loop_sfx(loop_id, key, 0.0);
        self.0.lock().unwrap().events.push("schedule");
    }
    fn release_sfx_loop(&self, loop_id: &str) {
        self.0
            .lock()
            .unwrap()
            .loops
            .push(format!("{loop_id}:release"));
    }
    fn release_sfx_loop_at(&self, loop_id: &str, _stream_frame: u64) {
        self.release_sfx_loop(loop_id);
    }
    fn release_all_sfx_loops(&self) {
        let mut log = self.0.lock().unwrap();
        log.loops.clear();
        log.released_all += 1;
    }
    fn sample_rate(&self) -> u32 {
        48_000
    }
    fn prepare(&mut self) {
        self.0.lock().unwrap().events.push("prepare");
    }
    fn start(&mut self, now_ns: MonotonicNs) -> rbtime::Anchor {
        self.0.lock().unwrap().events.push("start");
        rbtime::Anchor {
            monotonic_ns: now_ns,
            audio_frames: 0,
        }
    }
    fn latest_anchor(&self) -> Option<rbtime::Anchor> {
        None
    }
    fn pause(&mut self) {}
    fn resume(&mut self, now_ns: MonotonicNs, chart_frames: u64) -> rbtime::Anchor {
        rbtime::Anchor {
            monotonic_ns: now_ns,
            audio_frames: chart_frames,
        }
    }
    fn stop(&mut self) {}
}

#[test]
fn autoplay_queues_all_audio_before_starting_the_stream() {
    let dir = write_song_dir("autoplay-queues-before-start");
    let audio_log: Arc<Mutex<AudioLog>> = Default::default();
    let sink_log = Arc::clone(&audio_log);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::On,
        100,
        30,
        move |_| Box::new(AudioLogSink(sink_log)),
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 1.0,
    });

    session.play(0).unwrap();

    let log = audio_log.lock().unwrap();
    let start = log
        .events
        .iter()
        .position(|event| *event == "start")
        .expect("the stream starts once play is requested");
    assert_eq!(log.events[0], "prepare");
    assert!(
        log.events[1..start]
            .iter()
            .filter(|event| **event == "schedule")
            .count()
            > 0,
        "the precomputed schedule is non-empty: {:?}",
        log.events
    );
    assert!(
        log.events[1..start]
            .iter()
            .all(|event| *event == "schedule"),
        "every precomputed event is queued before the write head can advance: {:?}",
        log.events
    );
    assert!(
        log.events[start + 1..].is_empty(),
        "nothing is queued after starting: {:?}",
        log.events
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pause_keeps_scheduled_autoplay_audio_for_resume() {
    let dir = write_song_dir("pause-keeps-autoplay-audio");
    let audio_log: Arc<Mutex<AudioLog>> = Default::default();
    let sink_log = Arc::clone(&audio_log);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::On,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        move |_| Box::new(AudioLogSink(sink_log)),
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();
    let (loops_before, hits_before) = {
        let log = audio_log.lock().unwrap();
        (log.loops.clone(), log.hits.clone())
    };
    assert!(
        loops_before
            .iter()
            .any(|event| event.ends_with(":long_loop")),
        "AutoPlay schedules long loops before play starts: {loops_before:?}"
    );
    assert!(
        hits_before.iter().any(|event| event.starts_with("rival@")),
        "AutoPlay pre-schedules opponent one-shots: {hits_before:?}"
    );
    assert!(
        hits_before
            .iter()
            .any(|event| event.starts_with("hit_just@")),
        "AutoPlay pre-schedules local one-shots: {hits_before:?}"
    );

    session.pause();
    {
        let log = audio_log.lock().unwrap();
        assert_eq!(log.released_all, 0);
        assert_eq!(log.loops, loops_before);
        assert_eq!(log.hits, hits_before);
    }
    session.resume(1_000_000_000);
    {
        let log = audio_log.lock().unwrap();
        assert_eq!(log.released_all, 0);
        assert_eq!(log.loops, loops_before);
        assert_eq!(log.hits, hits_before);
    }

    session.stop().unwrap();
    let log = audio_log.lock().unwrap();
    assert_eq!(log.released_all, 1);
    assert!(log.loops.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pause_keeps_manual_rival_preschedule_for_resume() {
    let dir = write_song_dir_with_chart(
        "pause-keeps-manual-rival-schedule",
        &chart_with_rival_offset(0, 600),
    );
    let audio_log: Arc<Mutex<AudioLog>> = Default::default();
    let sink_log = Arc::clone(&audio_log);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        move |_| Box::new(AudioLogSink(sink_log)),
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();
    let hits_before = audio_log.lock().unwrap().hits.clone();
    assert!(
        hits_before.iter().any(|event| event.starts_with("rival@")),
        "manual play pre-schedules an independent opponent hit: {hits_before:?}"
    );

    session.pause();
    session.resume(1_000_000_000);
    let log = audio_log.lock().unwrap();
    assert_eq!(log.released_all, 0);
    assert_eq!(
        log.hits, hits_before,
        "resume retains the opponent schedule without duplicating it"
    );
    drop(log);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pause_keeps_a_manual_hold_loop_for_resume() {
    let dir = write_song_dir("pause-keeps-manual-hold-loop");
    let audio_log: Arc<Mutex<AudioLog>> = Default::default();
    let sink_log = Arc::clone(&audio_log);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        move |_| Box::new(AudioLogSink(sink_log)),
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(2)) * 1e9).round() as i64;
    let (x, y) = session.target_point(2).unwrap();
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns + 33_333_333,
    });
    session.advance(arrival_ns as u128 + 150_000_000).unwrap();
    assert!(
        audio_log
            .lock()
            .unwrap()
            .loops
            .iter()
            .any(|event| event == "keep2:long_loop"),
        "the hold head opens its keyed loop"
    );

    let held = session.hud_frame(7);
    assert_eq!(held.words()[0], 7);
    assert_eq!(
        held.words()[23],
        (session.chart_time() * 1000.0).round() as i32
    );
    let keeps = |scene: &rbviewer_core::Scene| {
        scene
            .captions
            .iter()
            .filter(|c| c.note == 2 && c.grade == rbsim::Grade::Keep)
            .count()
    };
    assert_eq!(keeps(&session.scene()), 1);
    assert_eq!(keeps(session.render_scene()), 1);
    let presented: serde_json::Value =
        serde_json::from_str(&session.state_json_with_captions(|_| true).unwrap()).unwrap();
    assert_eq!(presented["keeps"], serde_json::json!([]));
    session.pause();
    session.advance(arrival_ns as u128 + 190_000_000).unwrap();
    assert_eq!(session.hud_frame(7), held);
    assert_eq!(keeps(session.render_scene()), 1);
    {
        let log = audio_log.lock().unwrap();
        assert_eq!(log.released_all, 0);
        assert!(log.loops.iter().any(|event| event == "keep2:long_loop"));
        assert!(!log.loops.iter().any(|event| event == "keep2:release"));
    }
    session.resume(arrival_ns as u128 + 200_000_000);
    session.advance(arrival_ns as u128 + 1_000_000_000).unwrap();
    assert!(
        audio_log
            .lock()
            .unwrap()
            .loops
            .iter()
            .any(|event| event == "keep2:release"),
        "the hold tail still releases its loop after resume"
    );
    session.stop().unwrap();
    let fresh = session.hud_frame(8).words();
    assert_eq!(fresh[0], 8);
    assert_eq!(&fresh[3..9], &[0; 6]);
    assert_eq!(fresh[22], -1);
    assert_eq!(&fresh[26..49], &[0; 23]);
    assert_eq!(keeps(session.render_scene()), 0);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Keyed loops opened and never released, in open order.
fn unreleased_loops(log: &AudioLog) -> Vec<String> {
    let mut open: Vec<String> = Vec::new();
    for event in &log.loops {
        let (id, action) = event.rsplit_once(':').unwrap();
        if action == "long_loop" {
            open.push(id.to_owned());
        } else if let Some(index) = open.iter().rposition(|open| open == id) {
            open.remove(index);
        }
    }
    open
}

/// Step the session in one-frame increments until chart time reaches `chart_s`.
fn run_chart_until(session: &mut Session, chart_s: f64) {
    let target = ((session::LEAD_S + chart_s) * 1e9).round() as u128;
    let mut now = ((session::LEAD_S + session.chart_time()) * 1e9).round() as u128;
    while now < target {
        now = (now + 16_666_667).min(target);
        session.advance(now).unwrap();
    }
}

#[test]
fn autoplay_releases_a_switch_long_loop_at_its_last_point() {
    let dir = write_song_dir("autoplay-switch-long-loop");
    let audio_log: Arc<Mutex<AudioLog>> = Default::default();
    let sink_log = Arc::clone(&audio_log);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::On,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        move |_| Box::new(AudioLogSink(sink_log)),
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });

    session.play(0).unwrap();

    // Fixture note 4 is a switch long: it completes on its last switch point and
    // records no tail event, so a tail-only release leaves its loop running forever.
    let log = audio_log.lock().unwrap();
    assert!(
        log.loops.iter().any(|event| event == "keep4:long_loop"),
        "the switch-long head opens its keyed loop: {:?}",
        log.loops
    );
    assert!(
        log.loops.iter().any(|event| event == "keep4:release"),
        "the switch long releases its loop once it is complete: {:?}",
        log.loops
    );
    assert!(
        unreleased_loops(&log).is_empty(),
        "every AutoPlay loop is released: {:?}",
        log.loops
    );
    drop(log);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manual_play_releases_a_switch_long_loop_after_its_last_point() {
    let dir = write_song_dir("manual-switch-long-loop");
    let audio_log: Arc<Mutex<AudioLog>> = Default::default();
    let sink_log = Arc::clone(&audio_log);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        move |_| Box::new(AudioLogSink(sink_log)),
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(4)) * 1e9).round() as i64;
    let (x, y) = session.target_point(4).unwrap();
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns,
    });
    run_chart_until(&mut session, 6.0);

    let log = audio_log.lock().unwrap();
    assert!(
        log.loops.iter().any(|event| event == "keep4:long_loop"),
        "the switch-long head opens its keyed loop: {:?}",
        log.loops
    );
    assert!(
        unreleased_loops(&log).is_empty(),
        "the switch long releases its loop after its last point: {:?}",
        log.loops
    );
    drop(log);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_hard_failure_releases_the_hold_loop_at_the_result() {
    // A long hold kept through a run whose later taps all miss: HARD life runs out
    // while the hold is still down, so no tail event ever releases its loop.
    let mut notes: Vec<_> = (0..3)
        .map(|i| test_note(i, 500 + 300 * i32::from(i), 600, 0, i as i16))
        .collect();
    notes.push(long_note(3, 1000, 600, 0, 3, 20_000));
    notes.extend(
        (0..40u8).map(|i| test_note(4 + i, 2000 + 300 * i32::from(i), 600, 0, (i % 8) as i16)),
    );
    let dir = write_song_dir_with_chart(
        "hard-failure-hold-loop",
        &chart_with_test_notes(notes, vec![]),
    );
    let audio_log: Arc<Mutex<AudioLog>> = Default::default();
    let sink_log = Arc::clone(&audio_log);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Hard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        move |_| Box::new(AudioLogSink(sink_log)),
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(3)) * 1e9).round() as i64;
    let (x, y) = session.target_point(3).unwrap();
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns + 33_333_333,
    });
    run_chart_until(&mut session, 5.0);
    assert!(
        audio_log
            .lock()
            .unwrap()
            .loops
            .iter()
            .any(|event| event == "keep3:long_loop"),
        "the hold head opens its keyed loop"
    );

    run_chart_until(&mut session, 30.0);
    assert_eq!(session.phase(), Phase::Ended, "the failed play ends");
    assert!(
        session.scene().failed_age.is_some(),
        "the run ended on the HARD gauge"
    );
    let log = audio_log.lock().unwrap();
    assert_eq!(
        log.released_all, 1,
        "the result screen drops every keyed loop"
    );
    assert!(
        unreleased_loops(&log).is_empty(),
        "no keep loop may ring on the result screen: {:?}",
        log.loops
    );
    drop(log);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ready_plays_before_the_chart_clock_and_resumes_at_the_same_tick() {
    let dir = write_song_dir("ready-motion");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session =
        Session::with_ready(loaded, 0, 1.0, Box::new(SilentSink::new(48_000)), 30).unwrap();
    assert_eq!(session.scene().ready_tick, None, "settings panel");
    assert_eq!(session.scene().judge_line_center_percent, 100);
    session.play(0).unwrap();
    session.advance(250_000_000).unwrap();
    let scene = session.scene();
    assert_eq!((scene.ready_tick, scene.frame), (None, -150));
    assert_eq!(
        (
            scene.judge_line_center_percent,
            scene.judge_line_glow_percent
        ),
        (32, 32)
    );
    assert!(scene.notes.is_empty());
    session.pause();
    session.advance(6_250_000_000).unwrap();
    assert_eq!(session.scene().judge_line_center_percent, 32);
    session.resume(6_250_000_000);
    session.advance(6_820_000_000).unwrap();
    assert_eq!(session.scene().judge_line_center_percent, 100);
    assert_eq!(session.scene().ready_tick, None);
    session.advance(7_500_000_000).unwrap();
    assert_eq!(session.scene().ready_tick, Some(16));
    session.advance(7_735_000_000).unwrap();
    assert_eq!(session.scene().ready_tick, None);
    assert_eq!(session.scene().frame, -150);
    session.advance(10_233_333_333).unwrap();
    assert!(session.chart_time().abs() < 1e-6);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn load_dir_reads_the_manifest_and_the_chart() {
    let dir = write_song_dir("load_dir_reads_the_manifest_and_the_chart");
    let loaded = song::load_dir(&dir, "m").unwrap();
    assert_eq!(loaded.summary.title, "Synthetic");
    assert_eq!(loaded.summary.level, Some(5));
    assert!(loaded.audio_path.is_none());
    assert!(song::load_dir(&dir, "h").is_err(), "no hard chart");
    assert!(song::load_dir(&dir, "x").is_err(), "unknown key");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn single_play_keeps_the_arcade_opponent_half() {
    let dir = write_song_dir("single_play_keeps_the_arcade_opponent_half");
    for player_side in [0, 1, 2] {
        let loaded = song::load_dir(&dir, "m").unwrap();
        let session =
            Session::new(loaded, player_side, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
        assert!(
            session.shows_opponent(),
            "normal play side {player_side} must retain the upper half"
        );
        let scene = session.scene();
        if player_side < 2 {
            assert!(
                scene.score_readouts[1].is_some(),
                "the synthetic chart has an upper side, so the rival HUD stays visible"
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_show_opponent_setting_hides_the_upper_half_in_single_play_only() {
    let dir = write_song_dir("the_show_opponent_setting_hides_the_upper_half_in_single_play_only");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut hidden = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::Off,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    assert!(!hidden.shows_opponent());
    hidden.play(0).unwrap();
    hidden.advance(12_000_000_000).unwrap();
    let scene = hidden.scene();
    assert!(
        scene.notes.iter().all(|note| note.local),
        "no opponent-half object enters the scene"
    );

    // Dual play drives both halves from touch, so the toggle is ignored there.
    let loaded = song::load_dir(&dir, "m").unwrap();
    let dual = Session::with_audio_gauge(
        loaded,
        2,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::Off,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    assert!(
        dual.shows_opponent(),
        "dual play forces the opponent half on"
    );

    // AutoPlay respects the solo display toggle: the machine judges both halves either
    // way, but a hidden opponent half stays hidden in the demo too.
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut autoplay = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::On,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    assert!(
        !autoplay.shows_opponent(),
        "autoplay must not force the opponent half on"
    );
    autoplay.play(0).unwrap();
    autoplay.advance(12_000_000_000).unwrap();
    let scene = autoplay.scene();
    assert!(
        scene.notes.iter().all(|note| note.local),
        "no opponent-half object enters the autoplay scene"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn session_runs_from_the_lead_in_to_the_end_on_the_monotonic_clock() {
    let dir = write_song_dir("session_runs_from_the_lead_in_to_the_end_on_the_monotonic_clock");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 1, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    session.set_surface(768, 1360);
    assert_eq!(session.phase(), Phase::Ready);
    assert_eq!(state(&session)["phase"], "ready");

    let clock = FakeClock(AtomicU64::new(1_000_000_000));
    session.play(clock.now_ns()).unwrap();
    assert_eq!(session.phase(), Phase::Playing);
    session.advance(clock.now_ns()).unwrap();
    let early = state(&session);
    assert_eq!(
        early["t"].as_f64().unwrap(),
        -5.917,
        "serialized transport starts at step -355, rounded to milliseconds"
    );
    assert_eq!(early["gauge_max"], 500);
    for key in [
        "score",
        "combo",
        "max_combo",
        "gauge",
        "just",
        "great",
        "good",
        "miss",
        "objects",
        "total",
        "frame",
    ] {
        assert!(early.get(key).is_some(), "state lacks {key}");
    }

    // Run well past the end in 4 ms ticks (faster than any real frame loop).
    for _ in 0..60_000 {
        let now = clock.advance_ns(4_000_000);
        session.advance(now).unwrap();
        if session.phase() == Phase::Ended {
            break;
        }
    }
    assert_eq!(session.phase(), Phase::Ended);
    let end = state(&session);
    assert!(end["ended"].as_bool().unwrap());
    assert!(!end["playing"].as_bool().unwrap());
    assert_eq!(end["result_rate"], 0);
    assert_eq!(end["result_rank"], "C");
    let ended = clock.now_ns();
    assert_eq!(session.result_animation(ended), Some((0, 0)));
    assert_eq!(session.result_animation(ended + 16_666_666), Some((0, 0)));
    assert_eq!(session.result_animation(ended + 16_666_667), Some((0, 1)));
    assert_eq!(
        session.result_animation(ended + 2_000_000_000),
        Some((0, 120))
    );
    // The full-screen entrance holds frame zero during the transition. A
    // short custom movie also finishes on its own final root frame.
    assert_eq!(session.result_entrance_tick(99, 3), 0);
    assert_eq!(session.result_entrance_tick(100, 3), 0);
    assert_eq!(session.result_entrance_tick(101, 3), 1);
    assert_eq!(session.result_entrance_tick(220, 3), 2);
    session.skip_result_entrance(ended + 1_666_666_666);
    assert_eq!(session.result_entrance_tick(100, 120), 0);
    session.skip_result_entrance(ended + 1_666_666_667);
    assert_eq!(session.result_entrance_tick(100, 120), 119);
    assert_eq!(session.result_entrance_tick(100, 3), 2);
    let (objects, total, miss) = (
        end["objects"].as_u64().unwrap(),
        end["total"].as_u64().unwrap(),
        end["miss"].as_u64().unwrap(),
    );
    assert!(
        objects >= total,
        "every chart object is judged by the end: {objects} >= {total}"
    );
    // Objects the opponent bounces back also arrive on the local side, so without input the
    // local player misses the chart's objects plus every reflection.
    assert!(
        miss >= total,
        "no input: every local object missed: {miss} >= {total}"
    );
    session.play(ended + 3_000_000_000).unwrap();
    assert!(session.result_animation(ended + 3_000_000_000).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pause_freezes_the_chart_and_resume_continues_from_the_same_time() {
    let dir = write_song_dir("pause_freezes_the_chart_and_resume_continues_from_the_same_time");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 1, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    let clock = FakeClock(AtomicU64::new(0));
    session.play(clock.now_ns()).unwrap();
    let now = clock.advance_ns(((session::LEAD_S + 1.0) * 1e9).round() as u64);
    session.advance(now).unwrap();
    let t = session.chart_time();
    assert!((t - 1.0).abs() < 1e-6, "one second into the chart: {t}");
    session.pause();
    let later = clock.advance_ns(10_000_000_000);
    session.advance(later).unwrap();
    assert!(
        (session.chart_time() - t).abs() < 1e-6,
        "paused time does not move"
    );
    session.resume(later);
    let resumed = clock.advance_ns(500_000_000);
    session.advance(resumed).unwrap();
    assert!(
        (session.chart_time() - (t + 0.5)).abs() < 1e-6,
        "resumes from the paused time"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn resume_rebases_the_clock_on_the_first_measured_anchor() {
    use std::collections::VecDeque;

    struct AnchorSink {
        anchors: Arc<Mutex<VecDeque<rbtime::Anchor>>>,
        resumed: Arc<Mutex<Option<rbtime::Anchor>>>,
    }
    impl session::AudioSink for AnchorSink {
        fn sample_rate(&self) -> u32 {
            48_000
        }
        fn prepare(&mut self) {}
        fn start(&mut self, now_ns: MonotonicNs) -> rbtime::Anchor {
            rbtime::Anchor {
                monotonic_ns: now_ns,
                audio_frames: 0,
            }
        }
        fn latest_anchor(&self) -> Option<rbtime::Anchor> {
            self.anchors.lock().unwrap().pop_front()
        }
        fn pause(&mut self) {}
        fn resume(&mut self, now_ns: MonotonicNs, chart_frames: u64) -> rbtime::Anchor {
            let anchor = rbtime::Anchor {
                monotonic_ns: now_ns,
                audio_frames: chart_frames,
            };
            *self.resumed.lock().unwrap() = Some(anchor);
            anchor
        }
        fn stop(&mut self) {}
    }

    let dir = write_song_dir("resume_rebases_the_clock_on_the_first_measured_anchor");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let anchors: Arc<Mutex<VecDeque<rbtime::Anchor>>> = Default::default();
    let resumed: Arc<Mutex<Option<rbtime::Anchor>>> = Default::default();
    let sink_anchors = Arc::clone(&anchors);
    let sink_resumed = Arc::clone(&resumed);
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        30,
        move |_| {
            Box::new(AnchorSink {
                anchors: sink_anchors,
                resumed: sink_resumed,
            })
        },
    )
    .unwrap();

    session.play(0).unwrap();
    session.advance(0).unwrap();
    let lead_s = -state(&session)["t"].as_f64().unwrap();
    session.advance(1_000_000_000).unwrap();
    session.pause();

    session.resume(2_000_000_000);
    let nominal = resumed.lock().unwrap().expect("resume anchor");
    // The measured DAC anchor advances 10 ms of monotonic time but 20 ms of song frames.
    // Rebuilding the clock from it must land exactly; EMA would leave a ~9 ms residual.
    let measured = rbtime::Anchor {
        monotonic_ns: nominal.monotonic_ns + 10_000_000,
        audio_frames: nominal.audio_frames + 960,
    };
    anchors.lock().unwrap().push_back(measured);
    session.advance(measured.monotonic_ns).unwrap();

    let expected = measured.audio_frames as f64 / 48_000.0 - lead_s;
    let actual = state(&session)["t"].as_f64().unwrap();
    assert!(
        (actual - expected).abs() < 0.001,
        "first measured anchor must rebase: actual {actual:.6}s, expected {expected:.6}s"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn touches_are_mapped_through_the_landscape_letterbox_and_judged_in_their_step() {
    let dir = write_song_dir(
        "touches_are_mapped_through_the_landscape_letterbox_and_judged_in_their_step",
    );
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 1, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    // A 1536x1360 surface is landscape, where WidthFirst resolves to Letterbox (scale 1,
    // x = 384..1152 centred, y = logical y). Touch inverse mapping follows the same projection.
    session.set_surface(1536, 1360);
    let clock = FakeClock(AtomicU64::new(0));
    session.play(clock.now_ns()).unwrap();
    let _ = session.pending_touches();

    let proj = rbviewer_core::layout::PlayfieldView {
        width: 1536,
        height: 1360,
        fit: rbviewer_core::layout::Fit::WidthFirst,
        perspective: rbviewer_core::layout::PlayfieldPerspective::default(),
    }
    .projection();
    assert!(!proj.is_perspective);

    let index = session.first_local_note().expect("a local object");
    let (tx, ty) = session.target_point(index).unwrap();
    let arrival = session.arrival_time_s(index);
    // Play started at monotonic 0, so chart time `arrival` is monotonic LEAD_S + arrival.
    let event_time_ns = ((session::LEAD_S + arrival) * 1e9) as i64;
    let [px, py] = proj.logical_to_pixel(tx as f32, ty as f32).unwrap();
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: px,
        y: py,
        event_time_ns,
    });
    assert_eq!(session.pending_touches(), 1);

    // The render thread reads the event well after the fact; it is still applied in its own step.
    let now = clock.advance_ns(event_time_ns as u64 + 100_000_000);
    session.advance(now).unwrap();
    assert_eq!(session.pending_touches(), 0);
    let judged = state(&session);
    let hits = judged["just"].as_u64().unwrap()
        + judged["great"].as_u64().unwrap()
        + judged["good"].as_u64().unwrap();
    assert!(hits >= 1, "the on-time press hit: {judged}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dual_play_tap_requests_one_hit_sound_when_correct_layer_is_muted() {
    let dir = write_song_dir("dual_play_tap_requests_one_hit_sound");
    let (sounds, _, sink) = recorder(&LOCAL_BANK);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        2,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    let clock = FakeClock(AtomicU64::new(0));
    session.play(clock.now_ns()).unwrap();
    let index = session.first_local_note().unwrap();
    let (x, y) = session.target_point(index).unwrap();
    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(index)) * 1e9).round() as i64;
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns,
    });
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Up,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns + 8_000_000,
    });
    session.advance(arrival_ns as u128 + 100_000_000).unwrap();
    let sounds = sounds.lock().unwrap().clone();
    let hit_sounds: Vec<_> = sounds
        .iter()
        .filter(|(key, _)| key.starts_with("hit_"))
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(state(&session)["just"], 1, "the tap judges exactly once");
    assert_eq!(hit_sounds, ["hit_just"], "one tap requests one hit sample");
    let _ = std::fs::remove_dir_all(dir);
}

fn tap_mirrored_manual_chart(offset_ms: i64) -> (SoundSnapshot, ScheduleSnapshot) {
    let dir =
        write_song_dir_with_chart("manual-tap-mirrored-chart", &chart_with_rival_offset(0, 0));
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (sounds, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let index = session.first_local_note().expect("a local object");
    let (x, y) = session.target_point(index).unwrap();
    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(index)) * 1e9).round() as i64;
    let event_ns = arrival_ns + offset_ms * 1_000_000;
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: event_ns,
    });
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Up,
        x: x as f32,
        y: y as f32,
        event_time_ns: event_ns + 8_000_000,
    });
    session.advance(event_ns as u128 + 100_000_000).unwrap();

    let state = state(&session);
    let hits = ["just", "great", "good"]
        .iter()
        .map(|grade| state[*grade].as_u64().unwrap())
        .sum::<u64>();
    assert_eq!(hits, 1, "the intentionally off-time tap judges once");

    let sounds = sounds.lock().unwrap().clone();
    let scheduled = scheduled.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(dir);
    (sounds, scheduled)
}

#[test]
fn manual_mirrored_tap_keeps_one_local_attack_instead_of_a_rival_flam() {
    for offset_ms in [-35, 35] {
        let (sounds, scheduled) = tap_mirrored_manual_chart(offset_ms);
        assert!(
            scheduled.iter().all(|(key, _, _)| key != "rival"),
            "the mirrored rival hit is silent for offset {offset_ms}ms: {scheduled:?}"
        );
        let hit_sounds: Vec<_> = sounds
            .iter()
            .filter(|(key, _)| key.starts_with("hit_"))
            .map(|(key, _)| key.as_str())
            .collect();
        assert_eq!(
            hit_sounds.len(),
            1,
            "one touch requests one local attack at offset {offset_ms}ms: {sounds:?}"
        );
    }
}

#[test]
fn manual_late_good_tap_keeps_one_local_attack_instead_of_a_rival_flam() {
    let dir = write_song_dir_with_chart(
        "manual-late-good-rival-flam",
        &chart_with_rival_offset(0, 250),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (sounds, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let index = session.first_local_note().expect("a local object");
    let (x, y) = session.target_point(index).unwrap();
    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(index)) * 1e9).round() as i64;
    let event_ns = arrival_ns + 216_666_667;
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: event_ns,
    });
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Up,
        x: x as f32,
        y: y as f32,
        event_time_ns: event_ns + 8_000_000,
    });
    session.advance(event_ns as u128 + 100_000_000).unwrap();

    let state = state(&session);
    let hits = ["just", "great", "good"]
        .iter()
        .map(|grade| state[*grade].as_u64().unwrap())
        .sum::<u64>();
    assert_eq!(hits, 1, "the late touch judges the local object once");
    assert_eq!(state["good"], 1, "the touch is a late GOOD");

    let sounds = sounds.lock().unwrap().clone();
    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().all(|(key, _, _)| key != "rival"),
        "a rival hit inside the late-GOOD touch window must stay silent: {scheduled:?}"
    );
    let hit_sounds: Vec<_> = sounds
        .iter()
        .filter(|(key, _)| key.starts_with("hit_"))
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(
        hit_sounds,
        ["hit_good"],
        "one late touch requests one local attack: {sounds:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_early_good_tap_keeps_one_local_attack_instead_of_a_rival_flam() {
    let dir = write_song_dir_with_chart(
        "manual-early-good-rival-flam",
        &chart_with_rival_offset(250, 0),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (sounds, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let index = session.first_local_note().expect("a local object");
    let (x, y) = session.target_point(index).unwrap();
    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(index)) * 1e9).round() as i64;
    let event_ns = arrival_ns - 233_000_000;
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: event_ns,
    });
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Up,
        x: x as f32,
        y: y as f32,
        event_time_ns: event_ns + 8_000_000,
    });
    session.advance(event_ns as u128 + 100_000_000).unwrap();

    let state = state(&session);
    assert_eq!(state["good"], 1, "the early touch is a GOOD");
    let sounds = sounds.lock().unwrap().clone();
    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().all(|(key, _, _)| key != "rival"),
        "a rival hit inside the early-GOOD touch window must stay silent: {scheduled:?}"
    );
    let hit_sounds: Vec<_> = sounds
        .iter()
        .filter(|(key, _)| key.starts_with("hit_"))
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(
        hit_sounds,
        ["hit_good"],
        "one early touch requests one local attack: {sounds:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_play_silences_a_rival_hit_just_inside_the_local_touch_window() {
    let dir = write_song_dir_with_chart(
        "manual-rival-inside-flam-guard-window",
        &chart_with_rival_offset(0, 300),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().all(|(key, _, _)| key != "rival"),
        "an 18-frame rival is still inside the local touch plus audio-pad window: {scheduled:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_play_keeps_a_rival_between_distinct_local_touch_windows() {
    let chart = chart_with_test_notes(
        vec![
            test_note(0, 0, 2300, 0, 3),
            test_note(1, 500, 2300, 1, 3),
            test_note(2, 1000, 2300, 0, 3),
        ],
        vec![],
    );
    let dir = write_song_dir_with_chart("manual-rival-between-local-windows", &chart);
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().any(|(key, _, _)| key == "rival"),
        "a rival between two distant local touch windows is independent: {scheduled:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_chord_dedupes_one_shot_voices_within_a_judgement_frame() {
    let dir = write_song_dir_with_chart("manual-chord-dedup", &chart_with_local_pair());
    let (sounds, _, sink) = recorder(&LOCAL_BANK);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(0)) * 1e9).round() as i64;
    for (pointer, index) in [(1, 0), (2, 1)] {
        let (x, y) = session.target_point(index).unwrap();
        session.push_touch(input::RawTouch {
            pointer,
            action: input::TouchAction::Down,
            x: x as f32,
            y: y as f32,
            event_time_ns: arrival_ns,
        });
        session.push_touch(input::RawTouch {
            pointer,
            action: input::TouchAction::Up,
            x: x as f32,
            y: y as f32,
            event_time_ns: arrival_ns + 8_000_000,
        });
    }
    session.advance(arrival_ns as u128 + 100_000_000).unwrap();

    assert_eq!(state(&session)["just"], 2, "both chord objects are judged");
    let sounds = sounds.lock().unwrap().clone();
    assert_eq!(
        sounds.iter().filter(|(key, _)| key == "hit_just").count(),
        1,
        "a chord shares one local one-shot voice: {sounds:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn autoplay_schedule_dedupes_one_shot_voices_within_a_frame() {
    let dir = write_song_dir_with_chart("autoplay-chord-schedule-dedup", &chart_with_local_pair());
    let (_, scheduled, sink) = recorder(&LOCAL_BANK);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::On,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    assert_eq!(
        scheduled
            .iter()
            .filter(|(key, _, _)| key == "hit_just")
            .count(),
        1,
        "AutoPlay schedules one voice per frame and key: {scheduled:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manual_play_keeps_rival_hits_without_a_local_counterpart() {
    let dir = write_song_dir_with_chart(
        "manual-rival-without-local-counterpart",
        &chart_with_rival_offset(0, 600),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().any(|(key, _, _)| key == "rival"),
        "a rival object without a local counterpart still sounds: {scheduled:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_play_silences_a_mirrored_rival_hit_one_logic_frame_off() {
    let dir = write_song_dir_with_chart(
        "manual-rival-one-frame-apart",
        &chart_with_rival_offset(0, 17),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().all(|(key, _, _)| key != "rival"),
        "adjacent-frame rounding must not produce a second attack: {scheduled:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_play_silences_a_same_frame_rival_hit_in_a_different_lane() {
    let dir = write_song_dir_with_chart(
        "manual-rival-same-frame-different-lane",
        &chart_with_rival_offset_at(0, 0, 3, 4),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().all(|(key, _, _)| key != "rival"),
        "a rival attack at the same arrival must not layer onto the local tap: {scheduled:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_play_silences_a_same_frame_random_lane_rival_hit() {
    let chart = chart_with_random_lane_pair();
    let parsed: rbchart::Chart = serde_json::from_str(&chart).unwrap();
    let runtime = rbsim::Runtime::build(&parsed, 0, 0).unwrap();
    assert_ne!(
        runtime.notes()[1].final_slot,
        runtime.notes()[2].final_slot,
        "the fixture must reproduce per-side random lanes"
    );

    let dir = write_song_dir_with_chart("manual-rival-same-frame-random-lane", &chart);
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().all(|(key, _, _)| key != "rival"),
        "random-lane resolution must not leave a same-arrival rival attack: {scheduled:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_play_keeps_a_rival_hit_outside_the_flam_guard_window() {
    let dir = write_song_dir_with_chart(
        "manual-rival-outside-flam-guard-window",
        &chart_with_rival_offset(0, 350),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().any(|(key, _, _)| key == "rival"),
        "a rival hit 21 frames away is outside the local touch plus audio-pad window: {scheduled:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_top_late_good_tap_keeps_one_local_attack_instead_of_a_rival_flam() {
    let chart = chart_with_test_notes(
        vec![top_note(0, 0, 2300, 0, 0), test_note(1, 233, 2300, 1, 3)],
        vec![],
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (dir, sounds, scheduled, mut session) =
        manual_session("manual-top-late-good-rival-flam", &chart, &bank);
    session.play(0).unwrap();

    let index = session.first_local_note().expect("a local top object");
    let (x, y) = session.target_point(index).unwrap();
    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(index)) * 1e9).round() as i64;
    let event_ns = arrival_ns + 216_666_667;
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: event_ns,
    });
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Up,
        x: x as f32,
        y: y as f32,
        event_time_ns: event_ns + 8_000_000,
    });
    session.advance(event_ns as u128 + 100_000_000).unwrap();

    let state = state(&session);
    assert_eq!(
        state["good"], 1,
        "the late ring touch judges the top object"
    );
    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().all(|(key, _, _)| key != "rival"),
        "a rival hit inside the top touch window must stay silent: {scheduled:?}"
    );
    let sounds = sounds.lock().unwrap().clone();
    let hit_sounds: Vec<_> = sounds
        .iter()
        .filter(|(key, _)| key.starts_with("hit_"))
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(
        hit_sounds,
        ["hit_good"],
        "one late touch requests one local attack: {sounds:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn manual_top_tap_guard_window_uses_the_half_height_reach() {
    for (rival_ms, expect_rival) in [(384, false), (400, true)] {
        let chart = chart_with_test_notes(
            vec![
                top_note(0, 0, 2300, 0, 0),
                test_note(1, rival_ms, 2300, 1, 3),
            ],
            vec![],
        );
        let mut bank = LOCAL_BANK.to_vec();
        bank.push("rival");
        let tag = format!("manual-top-guard-{rival_ms}");
        let (dir, _, scheduled, mut session) = manual_session(&tag, &chart, &bank);
        session.play(0).unwrap();

        let scheduled = scheduled.lock().unwrap().clone();
        let sounded = scheduled.iter().any(|(key, _, _)| key == "rival");
        assert_eq!(
            sounded, expect_rival,
            "rival at {rival_ms}ms must match the half-height plus audio-pad window: {scheduled:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn manual_top_high_bpm_short_flight_does_not_clamp_the_guard_window() {
    for (rival_ms, expect_rival) in [(133, false), (250, true)] {
        let notes = vec![top_note(0, 0, 500, 0, 0), test_note(1, rival_ms, 500, 1, 3)];
        let mut chart: serde_json::Value =
            serde_json::from_str(&chart_with_test_notes(notes, vec![])).unwrap();
        chart["startbpm"] = 600.0.into();
        let chart = chart.to_string();
        let mut bank = LOCAL_BANK.to_vec();
        bank.push("rival");
        let tag = format!("manual-top-high-bpm-{rival_ms}");
        let (dir, _, scheduled, mut session) = manual_session(&tag, &chart, &bank);
        session.play(0).unwrap();

        let scheduled = scheduled.lock().unwrap().clone();
        let sounded = scheduled.iter().any(|(key, _, _)| key == "rival");
        assert_eq!(
            sounded, expect_rival,
            "a short high-BPM top flight must not widen the guard to the 60-frame cap: {scheduled:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn manual_long_head_late_window_ends_at_the_last_hittable_frame() {
    for (rival_ms, expect_rival) in [(250, false), (267, true)] {
        let chart = chart_with_test_notes(
            vec![
                long_note(0, 0, 2300, 0, 3, 1000),
                test_note(1, rival_ms, 2300, 1, 3),
            ],
            vec![],
        );
        let mut bank = LOCAL_BANK.to_vec();
        bank.push("rival");
        let tag = format!("manual-long-head-window-{rival_ms}");
        let (dir, _, scheduled, mut session) = manual_session(&tag, &chart, &bank);
        session.play(0).unwrap();

        let scheduled = scheduled.lock().unwrap().clone();
        let sounded = scheduled.iter().any(|(key, _, _)| key == "rival");
        assert_eq!(
            sounded, expect_rival,
            "a long head can only be hit 10 frames late, plus the audio pad: {scheduled:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn manual_long_head_is_hittable_ten_frames_late_and_missed_eleven() {
    for (offset_ns, expect_hit) in [(158_333_333_i64, true), (175_000_000_i64, false)] {
        let chart = chart_with_test_notes(vec![long_note(0, 0, 2300, 0, 3, 1000)], vec![]);
        let tag = format!("manual-long-head-boundary-{offset_ns}");
        let (dir, sounds, _, mut session) = manual_session(&tag, &chart, &LOCAL_BANK);
        session.play(0).unwrap();

        let index = session.first_local_note().expect("a local long object");
        let (x, y) = session.target_point(index).unwrap();
        let arrival_ns = ((session::LEAD_S + session.arrival_time_s(index)) * 1e9).round() as i64;
        let event_ns = arrival_ns + offset_ns;
        session.push_touch(input::RawTouch {
            pointer: 1,
            action: input::TouchAction::Down,
            x: x as f32,
            y: y as f32,
            event_time_ns: event_ns,
        });
        session.push_touch(input::RawTouch {
            pointer: 1,
            action: input::TouchAction::Up,
            x: x as f32,
            y: y as f32,
            event_time_ns: event_ns + 8_000_000,
        });
        session.advance(event_ns as u128 + 50_000_000).unwrap();

        let state = state(&session);
        let sounds = sounds.lock().unwrap().clone();
        let hit_sounds: Vec<_> = sounds
            .iter()
            .filter(|(key, _)| key.starts_with("hit_"))
            .map(|(key, _)| key.as_str())
            .collect();
        if expect_hit {
            assert_eq!(state["good"], 1, "a 10-frame late touch is a GOOD");
            assert_eq!(state["miss"], 0, "the long head is still hittable");
            assert_eq!(hit_sounds, ["hit_good"]);
        } else {
            assert_eq!(state["good"], 0, "an 11-frame late touch cannot hit");
            assert_eq!(
                state["miss"], 1,
                "the long head is missed on the eleventh frame"
            );
            assert!(
                hit_sounds.is_empty(),
                "a missed head stays silent: {sounds:?}"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn autoplay_keeps_both_halves_of_a_mirrored_chart() {
    let dir = write_song_dir_with_chart(
        "autoplay-mirrored-both-halves",
        &chart_with_rival_offset(0, 0),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::On,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    let local_frames: Vec<_> = scheduled
        .iter()
        .filter(|(key, _, _)| key == "hit_just")
        .map(|(_, _, frame)| *frame)
        .collect();
    let rival_frames: Vec<_> = scheduled
        .iter()
        .filter(|(key, _, _)| key == "rival")
        .map(|(_, _, frame)| *frame)
        .collect();
    assert_eq!(local_frames.len(), 1, "local mirrored hit is scheduled");
    assert_eq!(
        rival_frames, local_frames,
        "AutoPlay keeps the rival hit at the same stream frame"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn single_play_tap_near_a_guarded_rival_hit_requests_one_local_hit_sound() {
    let dir = write_song_dir_with_chart(
        "single_play_tap_near_guarded_rival_hit",
        &chart_with_rival_offset(0, 0),
    );
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (sounds, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        1,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    let clock = FakeClock(AtomicU64::new(0));
    session.play(clock.now_ns()).unwrap();

    let first_local_note = session.first_local_note().unwrap();
    let local_time_ns =
        ((session::LEAD_S + session.arrival_time_s(first_local_note)) * 1e9).round() as i64;
    let rival_frames: Vec<_> = scheduled
        .lock()
        .unwrap()
        .iter()
        .filter(|(key, _, _)| key == "rival")
        .map(|(_, _, frame)| *frame)
        .collect();
    assert!(
        rival_frames.is_empty(),
        "a mirror-paired CPU hit inside the flam guard window is silent: {rival_frames:?}"
    );

    // Pre-scheduled entries are logged during play setup; isolate live touch-triggered requests.
    sounds.lock().unwrap().clear();
    let (x, y) = session.target_point(first_local_note).unwrap();
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: local_time_ns,
    });
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Up,
        x: x as f32,
        y: y as f32,
        event_time_ns: local_time_ns + 8_000_000,
    });
    session.advance(local_time_ns as u128 + 20_000_000).unwrap();

    let sounds = sounds.lock().unwrap().clone();
    let hit_sounds: Vec<_> = sounds
        .iter()
        .filter(|(key, _)| key.starts_with("hit_"))
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(state(&session)["just"], 1, "the local tap judges once");
    assert_eq!(
        hit_sounds,
        ["hit_just"],
        "the touch requests one local hit sample"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manual_play_sounds_an_unpaired_rival_reflection_dynamically() {
    let mut source = test_note(0, 0, 600, 0, 3);
    source["numreflectnotes"] = serde_json::json!(1);
    source["reflectnotes"] = serde_json::json!([1]);
    let mut target = test_note(1, 600, 600, 1, 4);
    target["source"] = serde_json::json!(0);
    target["magicnumber"] = serde_json::json!(0);
    let chart = chart_with_test_notes(vec![source, target], vec![]);
    let dir = write_song_dir_with_chart("manual-unpaired-rival-reflection", &chart);
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();
    let initial_schedule = scheduled.lock().unwrap().clone();
    assert!(
        initial_schedule.iter().all(|(key, _, _)| key != "rival"),
        "manual reflections are not part of the static schedule: {:?}",
        initial_schedule
    );

    let source_index = session.first_local_note().unwrap();
    let arrival_ns =
        ((session::LEAD_S + session.arrival_time_s(source_index)) * 1e9).round() as i64;
    let (x, y) = session.target_point(source_index).unwrap();
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns,
    });
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Up,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns + 8_000_000,
    });
    session.advance(arrival_ns as u128 + 2_000_000_000).unwrap();

    assert_eq!(state(&session)["just"], 1, "the local source is judged");
    let scheduled = scheduled.lock().unwrap().clone();
    let rival: Vec<_> = scheduled
        .iter()
        .filter(|(key, _, _)| key == "rival")
        .collect();
    assert_eq!(
        rival.len(),
        1,
        "the unpaired rival reflection sounds once: {scheduled:?}"
    );
    assert!((rival[0].1 - 0.6).abs() < 1.0e-6, "rival gain: {rival:?}");
    let expected_frame =
        ((session::LEAD_S + rbviewer_core::time_at_frame(72)) * 48_000.0).round() as u64;
    assert_eq!(
        rival[0].2, expected_frame,
        "the live reflection uses the judged output frame"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manual_play_silences_a_paired_rival_reflection() {
    let mut source = test_note(0, 0, 600, 0, 3);
    source["numreflectnotes"] = serde_json::json!(1);
    source["reflectnotes"] = serde_json::json!([1]);
    let mut target = test_note(1, 600, 600, 1, 4);
    target["source"] = serde_json::json!(0);
    target["magicnumber"] = serde_json::json!(0);
    let local_guard = test_note(2, 600, 600, 0, 5);
    let chart = chart_with_test_notes(vec![source, target, local_guard], vec![]);
    let dir = write_song_dir_with_chart("manual-paired-rival-reflection", &chart);
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let source_index = session.first_local_note().unwrap();
    let arrival_ns =
        ((session::LEAD_S + session.arrival_time_s(source_index)) * 1e9).round() as i64;
    let (x, y) = session.target_point(source_index).unwrap();
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns,
    });
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Up,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns + 8_000_000,
    });
    session.advance(arrival_ns as u128 + 2_000_000_000).unwrap();

    assert_eq!(state(&session)["just"], 1, "the local source is judged");
    let scheduled = scheduled.lock().unwrap().clone();
    assert!(
        scheduled.iter().all(|(key, _, _)| key != "rival"),
        "a reflection near a local attack must not add a rival flam: {scheduled:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manual_play_dedupes_same_frame_rival_reflections() {
    let mut source_a = test_note(0, 0, 600, 0, 3);
    source_a["numreflectnotes"] = serde_json::json!(1);
    source_a["reflectnotes"] = serde_json::json!([2]);
    let mut source_b = test_note(1, 0, 600, 0, 4);
    source_b["numreflectnotes"] = serde_json::json!(1);
    source_b["reflectnotes"] = serde_json::json!([3]);
    let mut target_a = test_note(2, 600, 600, 1, 3);
    target_a["source"] = serde_json::json!(0);
    target_a["magicnumber"] = serde_json::json!(0);
    let mut target_b = test_note(3, 600, 600, 1, 4);
    target_b["source"] = serde_json::json!(1);
    target_b["magicnumber"] = serde_json::json!(0);
    let chart = chart_with_test_notes(vec![source_a, source_b, target_a, target_b], vec![]);
    let dir = write_song_dir_with_chart("manual-deduped-rival-reflections", &chart);
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.set_surface(768, 1360);
    session.play(0).unwrap();

    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(0)) * 1e9).round() as i64;
    for (pointer, index) in [(1, 0), (2, 1)] {
        let (x, y) = session.target_point(index).unwrap();
        session.push_touch(input::RawTouch {
            pointer,
            action: input::TouchAction::Down,
            x: x as f32,
            y: y as f32,
            event_time_ns: arrival_ns,
        });
        session.push_touch(input::RawTouch {
            pointer,
            action: input::TouchAction::Up,
            x: x as f32,
            y: y as f32,
            event_time_ns: arrival_ns + 8_000_000,
        });
    }
    session.advance(arrival_ns as u128 + 2_000_000_000).unwrap();

    assert_eq!(state(&session)["just"], 2, "both local sources are judged");
    let scheduled = scheduled.lock().unwrap().clone();
    assert_eq!(
        scheduled
            .iter()
            .filter(|(key, _, _)| key == "rival")
            .count(),
        1,
        "same-frame rival reflections share one attack: {scheduled:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manual_play_schedules_rival_switch_long_points() {
    let mut head = test_note(0, 0, 600, 1, 3);
    head["type"] = serde_json::json!(4);
    let point = serde_json::json!({
        "noteid": 0,
        "id": 0,
        "starttime": 600,
        "flytime": 600,
        "position": 1
    });
    let chart = chart_with_test_notes(vec![head], vec![point]);
    let dir = write_song_dir_with_chart("manual-rival-switch-long-point", &chart);
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (_, scheduled, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        rbviewer_core::playback::BUILTIN_READY_FRAMES,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 0.0,
    });
    session.play(0).unwrap();

    let scheduled = scheduled.lock().unwrap().clone();
    let rival_frames: Vec<_> = scheduled
        .iter()
        .filter(|(key, _, _)| key == "rival")
        .map(|(_, _, frame)| *frame)
        .collect();
    let head_frame =
        ((session::LEAD_S + rbviewer_core::time_at_frame(36)) * 48_000.0).round() as u64;
    let point_frame =
        ((session::LEAD_S + rbviewer_core::time_at_frame(72)) * 48_000.0).round() as u64;
    assert_eq!(
        rival_frames,
        vec![head_frame, point_frame],
        "the rival switch head and point both sound: {scheduled:?}"
    );
    assert!(
        scheduled
            .iter()
            .filter(|(key, _, _)| key == "rival")
            .all(|(_, gain, _)| (gain - 0.6).abs() < 1.0e-6),
        "rival switch points keep the rival gain: {scheduled:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn clock_correction_during_a_hold_preserves_contact_and_animation() {
    let dir = write_song_dir("hold_clock_correction");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 0, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    session.set_surface(768, 1360);
    session.play(0).unwrap();
    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(2)) * 1e9).round() as i64;
    let (x, y) = session.target_point(2).unwrap();
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: arrival_ns + 33_333_333,
    });
    let now = arrival_ns as u128 + 150_000_000;
    let contact_age = |session: &Session| {
        session
            .scene()
            .notes
            .iter()
            .find(|n| n.index == 2)
            .unwrap()
            .light_age
    };
    session.advance(now).unwrap();
    let held = contact_age(&session).expect("hold was hit");
    let frame = session.scene().frame;
    // A live calibration change feeds the same backwards chart clock sample
    // as a delayed DAC anchor. The next display callback is 6 ms later.
    session.set_user_offset_ms(40);
    session.advance(now + 6_000_000).unwrap();
    assert_eq!(session.scene().frame, frame);
    assert_eq!(contact_age(&session), Some(held));
    session.advance(now + 80_000_000).unwrap();
    assert!(contact_age(&session).unwrap() > held);

    session.advance(now + 30_000_000_000).unwrap();
    assert_eq!(session.phase(), Phase::Ended);
    session.play(now + 31_000_000_000).unwrap();
    session.advance(now + 31_000_000_000).unwrap();
    assert_eq!(session.phase(), Phase::Playing);
    assert!(session.chart_time() < 0.0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missed_hold_ticks_refresh_the_hud_until_the_skin_draws_that_grade() {
    let dir = write_song_dir("missed_hold_hud");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 0, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    // Fixture note 2 is a 600 ms ordinary hold on chart side 0.
    let arrival = session.arrival_time_s(2);
    session.play(0).unwrap();
    let mut head_frame = None;
    for offset in [13, 17] {
        let time = session::LEAD_S + arrival + f64::from(offset) / 60.0;
        session.advance((time * 1e9).round() as u128).unwrap();
        let hud = state(&session);
        let caption = hud["judgements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["note"] == 2)
            .expect("an ordinary hold MISS is visible in the fallback HUD");
        assert_eq!(caption["grade"], "MISS");
        let frame = caption["frame"].as_i64().unwrap();
        if let Some(head) = head_frame {
            assert!(frame > head, "the middle tick restarts the head caption");
        }
        head_frame = Some(frame);
        let skinned: serde_json::Value = serde_json::from_str(
            &session
                .state_json_with_captions(|grade| grade == rbsim::Grade::Miss)
                .unwrap(),
        )
        .unwrap();
        assert!(skinned["judgements"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["grade"] != "MISS"));
        assert_eq!(hud["miss"], skinned["miss"]);
        for key in ["counts_in_field", "score_in_field", "combo_in_field"] {
            assert!(hud.get(key).is_none() && skinned.get(key).is_none());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stop_returns_to_ready() {
    let dir = write_song_dir("stop_returns_to_ready");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 1, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    let clock = FakeClock(AtomicU64::new(0));
    session.play(clock.now_ns()).unwrap();
    let now = clock.advance_ns(Duration::from_secs(3).as_nanos() as u64);
    session.advance(now).unwrap();
    session.stop().unwrap();
    assert_eq!(session.phase(), Phase::Ready);
    assert_eq!(session.chart_time(), -session::LEAD_S);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn single_player_collection_reads_both_histories_and_retry_preserves_gains() {
    let dir = write_song_dir("both-collection-records");
    let paths = [dir.join("red.json"), dir.join("blue.json")];
    let mut previous = [0; 2];
    for side in [0u8, 1, 0, 1] {
        let other = 1 - usize::from(side);
        let idx = usize::from(side);
        let mut stage = Session::new(
            song::load_dir(&dir, "m").unwrap(),
            side,
            1.,
            Box::new(SilentSink::new(48_000)),
        )
        .unwrap();
        stage.set_surface(768, 1360);
        stage.load_collection(
            paths[idx].clone(),
            Some(&paths[other]),
            rbviewer_core::playback::CollectionDisplay::Hide,
        );
        stage.play(0).unwrap();
        let note = stage.first_local_note().unwrap();
        let (x, y) = stage.target_point(note).unwrap();
        let event_time_ns = ((session::LEAD_S + stage.arrival_time_s(note)) * 1e9).round() as i64;
        stage.push_touch(input::RawTouch {
            pointer: 1,
            action: input::TouchAction::Down,
            x: x as f32,
            y: y as f32,
            event_time_ns,
        });
        stage.advance(event_time_ns as u128 + 16_666_667).unwrap();
        stage.advance(120_000_000_000).unwrap();
        let hud = state(&stage);
        let result = &hud["collection"];
        assert_eq!(result["just"][idx], 1, "{hud}");
        assert_eq!(result["just"][other], previous[other]);
        assert_eq!(result["gained"], 1 - previous[idx]);
        assert_eq!(
            result["show_gain"],
            previous[idx] == 0 && previous[other] > 0
        );
        previous[idx] = 1;
    }
    std::fs::remove_dir_all(dir).unwrap();
}

fn long_chart_json() -> String {
    let notes: Vec<String> = (0..40)
        .map(|i| {
            format!(
                r#"{{"starttime":{},"flytime":500,"id":{},"source":-1,"numreflectnotes":0,"reflectnotes":[],"numalsoreflectednotes":0,"side":0,"istop":0,"type":0,"lolength":0,"position":0,"isset":0,"magicnumber":0,"chainlastid":-1,"chainnextid":-1,"chainid":0,"chaindeltatime":0}}"#,
                1000 + 400 * i,
                i
            )
        })
        .collect();
    format!(
        r#"{{"header":1179009618,"type":20,"startbpm":120.0,"length":30000,"numnotes":40,"numbpmchanges":0,"numgeneratednotes":0,"numsopoints":0,"bpmchanges":[],"sopoints":[],"notes":[{}]}}"#,
        notes.join(",")
    )
}

fn write_long_song_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rbandroid-session-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes_medium.json"), long_chart_json()).unwrap();
    std::fs::write(
        dir.join("song.json"),
        r#"{"format":1,"id":"long","title":"Long","artist":"Fixture","version":0,"levels":{"m":5},"charts":{"m":"notes_medium.json"},"cover":null,"audio":null}"#,
    )
    .unwrap();
    dir
}

#[test]
fn a_hard_failure_ends_the_session_after_the_shutter() {
    let dir = write_long_song_dir("gauge-fail");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Hard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    session.play(0).unwrap();
    let mut step = 0u128;
    while session.phase() != Phase::Ended && step < 3000 {
        step += 1;
        session.advance(step * 16_666_667).unwrap();
    }
    assert_eq!(session.phase(), Phase::Ended, "the failed play ends");
    assert!(
        session.scene().failed_age.is_some(),
        "the shutter keeps its age at the end"
    );
    assert!(
        !session.result_is_clear(),
        "an HP failure is a FAILED result"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn hard_gauge_is_a_play_option_and_misses_drain_the_local_life() {
    let dir = write_song_dir("gauge-hard");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Hard,
        session::OpponentVisibility::Shown,
        session::AutoPlay::Off,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    let debug: serde_json::Value = serde_json::from_str(&session.debug_json().unwrap()).unwrap();
    assert_eq!(debug["gauge"], "hard");
    assert_eq!(session.scene().gauge_mode, rbsim::GaugeMode::Hard);
    session.play(0).unwrap();
    let mut previous = session.scene().life[0].current;
    for step in 1..=300u128 {
        session.advance(step * 16_666_667).unwrap();
        let life = session.scene().life[0].current;
        assert!(life <= previous, "HP never rises without local hits");
        previous = life;
    }
    assert!(previous < 1300, "unplayed local notes cost HP");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn autoplay_never_misses_and_never_persists_results() {
    let dir = write_song_dir("autoplay");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        session::OpponentVisibility::Hidden,
        session::AutoPlay::On,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    // The HUD advertises the mode so the Kotlin side can skip the score/skill records.
    let state: serde_json::Value = serde_json::from_str(&session.state_json().unwrap()).unwrap();
    assert_eq!(state["autoplay"], true);
    session.play(0).unwrap();
    // Drive the cursor past the end of the chart without a single touch: AutoPlay must not
    // register any MISS and the finished result must exist (for the result screen) while the
    // collection write is skipped.
    for step in 1..=3000u128 {
        session.advance(step * 16_666_667).unwrap();
        if matches!(session.phase(), Phase::Ended) {
            break;
        }
    }
    assert!(
        matches!(session.phase(), Phase::Ended),
        "autoplay run reaches the result phase"
    );
    let state: serde_json::Value = serde_json::from_str(&session.state_json().unwrap()).unwrap();
    assert_eq!(state["miss"], 0, "machine play never misses");
    let start = state["result_start_ns"].as_u64().unwrap();
    assert!(session.finished_report(start + 1).is_err());
    let report: serde_json::Value =
        serde_json::from_str(&session.finished_report(start).unwrap()).unwrap();
    assert_eq!(report["autoplay"], true);
    assert_eq!(report["achievementBasisPoints"], state["result_rate"]);
    assert_eq!(report["score"], state["score"]);
    assert_eq!(report["counters"]["just"], state["just"]);
    assert_eq!(report["losses"], serde_json::json!([]));
    assert!(
        state["result_rate"].as_i64().is_some_and(|r| r > 0),
        "the result screen still has numbers to show"
    );
    assert_eq!(
        state["collection"],
        serde_json::Value::Null,
        "the Just Collection record is never written in autoplay"
    );
    let _ = std::fs::remove_dir_all(dir);
}

struct ClockDrivenSink;

impl session::AudioSink for ClockDrivenSink {
    fn drives_clock(&self) -> bool {
        true
    }

    fn sample_rate(&self) -> u32 {
        48_000
    }

    fn prepare(&mut self) {}

    fn start(&mut self, now_ns: MonotonicNs) -> rbtime::Anchor {
        rbtime::Anchor {
            monotonic_ns: now_ns,
            audio_frames: 0,
        }
    }

    fn latest_anchor(&self) -> Option<rbtime::Anchor> {
        None
    }

    fn pause(&mut self) {}

    fn resume(&mut self, now_ns: MonotonicNs, chart_frames: u64) -> rbtime::Anchor {
        rbtime::Anchor {
            monotonic_ns: now_ns,
            audio_frames: chart_frames,
        }
    }

    fn stop(&mut self) {}
}

fn session_setup(offset_ms: i32, autoplay: AutoPlay, ready_frames: i32) -> SessionSetup {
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
        ready_frames,
        mods: rbsim::Mods::default(),
    }
}

fn tap_at(session: &mut Session, pointer: i32, position: (i32, i32), down_ns: i64, up_ns: i64) {
    let (x, y) = position;
    session.push_touch(input::RawTouch {
        pointer,
        action: input::TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: down_ns,
    });
    session.push_touch(input::RawTouch {
        pointer,
        action: input::TouchAction::Up,
        x: x as f32,
        y: y as f32,
        event_time_ns: up_ns,
    });
}

fn timed_chart() -> String {
    let notes: Vec<_> = (0..60u8)
        .map(|i| test_note(i, 2500 * i32::from(i), 2300, 0, (i % 8) as i16))
        .collect();
    chart_with_test_notes(notes, vec![])
}

#[test]
fn silent_sink_keeps_timing_samples_but_reports_no_audio_calibration() {
    let dir = write_song_dir("silent-no-audio-calibration");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_setup(
        loaded,
        session_setup(
            0,
            AutoPlay::Off,
            rbviewer_core::playback::BUILTIN_READY_FRAMES,
        ),
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    session.set_surface(768, 1360);
    session.play(0).unwrap();
    let index = session.first_local_note().expect("a local object");
    let target = session.target_point(index).unwrap();
    let lead = -session.chart_time();
    let arrival_ns = ((lead + session.arrival_time_s(index)) * 1e9).round() as i64;
    tap_at(&mut session, 1, target, arrival_ns, arrival_ns + 8_000_000);
    session.advance(arrival_ns as u128 + 100_000_000).unwrap();

    let state = state(&session);
    assert_eq!(state["timing"]["samples"], 1);
    assert_eq!(state["timing"]["last_ms"], 0.0);
    assert_eq!(state["calibration"]["status"], "no_audio");
    assert!(state["calibration"].get("delta_ms").is_none());
    assert_eq!(state["audio_driven"], false);
    assert_eq!(state["timing_contaminated"], false);
    assert_eq!(state["run_offset_ms"], 0);
    for key in [
        "timing",
        "calibration",
        "audio_driven",
        "timing_contaminated",
        "run_offset_ms",
    ] {
        assert!(state.get(key).is_some(), "state lacks {key}");
    }
    assert!(!session.state_json().unwrap().contains("dev_ms"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn clock_driven_session_reaches_ready_after_fifty_late_taps() {
    let dir = write_song_dir_with_chart("clock-driven-fifty-taps", &timed_chart());
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_setup(
        loaded,
        session_setup(
            0,
            AutoPlay::Off,
            rbviewer_core::playback::BUILTIN_READY_FRAMES,
        ),
        |_| Box::new(ClockDrivenSink),
    )
    .unwrap();
    session.set_surface(768, 1360);
    session.play(0).unwrap();
    let lead = -session.chart_time();
    // A touch 1 ms after the arrival step starts is applied in the next logic step:
    // c0 collapses from 1 to 0, deviation = 1 - c0 = +1 step = +16.67 ms -> 17 ms.
    let late = 0.001;
    for index in 0..60 {
        let target = session.target_point(index).unwrap();
        let arrival = session.arrival_time_s(index);
        let down_ns = ((lead + arrival + late) * 1e9).round() as i64;
        tap_at(&mut session, 1, target, down_ns, down_ns + 15_000_000);
        session.advance(down_ns as u128 + 40_000_000).unwrap();
    }
    let state = state(&session);
    assert_eq!(state["audio_driven"], true);
    assert_eq!(state["timing"]["samples"], 60, "{state}");
    assert_eq!(state["timing"]["late"], 60, "{state}");
    assert_eq!(state["timing"]["early"], 0, "{state}");
    assert_eq!(state["calibration"]["status"], "ready", "{state}");
    assert_eq!(state["calibration"]["delta_ms"], 17, "{state}");
    assert_eq!(state["run_offset_ms"], 0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn offset_changes_contaminate_only_live_runs_and_stop_clears_the_run() {
    let dir = write_song_dir("calibration-contamination");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_setup(
        loaded,
        session_setup(
            0,
            AutoPlay::Off,
            rbviewer_core::playback::BUILTIN_READY_FRAMES,
        ),
        |_| Box::new(ClockDrivenSink),
    )
    .unwrap();
    session.play(0).unwrap();
    assert_eq!(state(&session)["run_offset_ms"], 0);
    assert_eq!(state(&session)["timing_contaminated"], false);
    assert_eq!(state(&session)["calibration"]["status"], "insufficient");

    // Playing change contaminates the run.
    session.set_user_offset_ms(40);
    let live = state(&session);
    assert_eq!(live["timing_contaminated"], true);
    assert_eq!(live["calibration"]["status"], "mixed_offset");
    assert!(live["calibration"].get("delta_ms").is_none());
    assert_eq!(
        live["run_offset_ms"], 0,
        "the baseline stays at the run start offset"
    );

    // stop() clears the run state; the next play captures the new offset.
    session.stop().unwrap();
    let stopped = state(&session);
    assert_eq!(stopped["run_offset_ms"], serde_json::Value::Null);
    assert_eq!(stopped["timing_contaminated"], false);
    assert_eq!(stopped["phase"], "ready");

    session.play(0).unwrap();
    let second = state(&session);
    assert_eq!(second["run_offset_ms"], 40);
    assert_eq!(second["timing_contaminated"], false);
    assert_eq!(second["calibration"]["status"], "insufficient");

    // Reach Ended cleanly, then change the offset: an ended run is not contaminated.
    session.advance(150_000_000_000).unwrap();
    assert_eq!(session.phase(), Phase::Ended);
    session.set_user_offset_ms(80);
    let ended = state(&session);
    assert_eq!(ended["timing_contaminated"], false);
    assert_eq!(ended["run_offset_ms"], 40);
    assert_ne!(ended["calibration"]["status"], "mixed_offset");

    // A new run from Ended resets the baseline and contamination.
    session.play(150_000_000_000).unwrap();
    let restarted = state(&session);
    assert_eq!(restarted["run_offset_ms"], 80);
    assert_eq!(restarted["timing_contaminated"], false);

    // Paused changes contaminate too.
    session.pause();
    session.set_user_offset_ms(120);
    let paused = state(&session);
    assert_eq!(paused["phase"], "paused");
    assert_eq!(paused["timing_contaminated"], true);
    assert_eq!(paused["calibration"]["status"], "mixed_offset");
    assert_eq!(paused["run_offset_ms"], 80);

    session.stop().unwrap();
    // Out-of-range offsets clamp to the shared ±300 ms range and become the next baseline.
    session.set_user_offset_ms(9999);
    session.play(0).unwrap();
    assert_eq!(state(&session)["run_offset_ms"], 300);
    session.stop().unwrap();
    session.set_user_offset_ms(-9999);
    session.play(0).unwrap();
    assert_eq!(state(&session)["run_offset_ms"], -300);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn silent_pause_and_resume_keep_chart_time_continuous_with_a_nonzero_offset() {
    let dir = write_song_dir("silent-offset-pause");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_setup(
        loaded,
        session_setup(
            40,
            AutoPlay::Off,
            rbviewer_core::playback::BUILTIN_READY_FRAMES,
        ),
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    session.play(0).unwrap();
    session.advance(1_000_000_000).unwrap();
    let t = session.chart_time();
    assert!(
        (t - (1.0 - session::LEAD_S - 0.04)).abs() < 1e-6,
        "chart time honors the offset: {t}"
    );
    session.pause();
    session.advance(5_000_000_000).unwrap();
    assert!(
        (session.chart_time() - t).abs() < 1e-6,
        "paused time does not move"
    );
    session.resume(5_000_000_000);
    session.advance(5_500_000_000).unwrap();
    assert!(
        (session.chart_time() - (t + 0.5)).abs() < 1e-6,
        "resume continues from the same chart time without a jump: {} vs {}",
        session.chart_time(),
        t + 0.5
    );
    std::fs::remove_dir_all(dir).unwrap();
}
