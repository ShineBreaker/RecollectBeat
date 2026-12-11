//! Host tests for the portable play session: a song directory becomes a session, the clock
//! drives the cursor to the end, touches map through the letterbox, and the HUD JSON keeps the
//! shape the Kotlin side parses. No real data: the committed synthetic chart stands in for a
//! song.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use rbtime::{MonotonicClock, MonotonicNs};
use recollectbeat_player::session::{self, Phase, Session, SilentSink};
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
    let dir = std::env::temp_dir().join(format!("rbandroid-session-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes_medium.json"), CHART).unwrap();
    std::fs::write(
        dir.join("song.json"),
        r#"{"format":1,"id":"synthetic","title":"Synthetic","artist":"Fixture","version":0,"version_name":"","levels":{"m":5},"charts":{"m":"notes_medium.json"},"cover":null,"audio":null}"#,
    )
    .unwrap();
    dir
}

fn state(session: &Session) -> serde_json::Value {
    serde_json::from_str(&session.state_json()).unwrap()
}

type SoundLog = std::sync::Arc<std::sync::Mutex<Vec<(String, f32)>>>;

/// A bank-backed sink without a device: every key the session asks for is answered from
/// `bank`, and the ones it provides are logged. Returns the log and the sink factory a session
/// takes.
fn recorder(bank: &[&'static str]) -> (SoundLog, impl FnOnce(f64) -> Box<dyn session::AudioSink>) {
    struct RecordingSink {
        bank: Vec<&'static str>,
        sounds: SoundLog,
    }
    impl session::AudioSink for RecordingSink {
        fn trigger_sfx(&self, key: &str, gain: f32) -> bool {
            if !self.bank.contains(&key) {
                return false;
            }
            self.sounds.lock().unwrap().push((key.to_owned(), gain));
            true
        }
        fn sample_rate(&self) -> u32 {
            48_000
        }
        fn begin(&mut self, now_ns: MonotonicNs) -> rbtime::Anchor {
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
    let sink = RecordingSink {
        bank: bank.to_vec(),
        sounds: std::sync::Arc::clone(&sounds),
    };
    (sounds, |_| Box::new(sink))
}

const LOCAL_BANK: [&str; 4] = ["hit_just", "hit_great", "hit_good", "hit_correct"];

#[test]
fn rival_hits_sound_whether_or_not_the_opponent_half_is_drawn() {
    let dir = write_song_dir("rival_hits_sound_whether_or_not_the_opponent_half_is_drawn");
    let mut bank = LOCAL_BANK.to_vec();
    bank.push("rival");
    let (sounds, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    // Game mode without input: the local half misses everything, so only the rival half hits.
    // The opponent half is hidden (`show_opponent` false) and must still be heard.
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        false,
        false,
        100,
        30,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 1.0,
    });
    session.play(0);
    session.advance(12_000_000_000);
    let sounds = sounds.lock().unwrap().clone();
    // The fixture's rival half holds nine objects, all landed on time by the CPU.
    assert!(
        sounds.iter().all(|(key, _)| key == "rival"),
        "the hidden rival half still sounds, and nothing else does: {sounds:?}"
    );
    assert!(sounds.len() >= 9, "every rival object sounds: {sounds:?}");
    assert!(
        sounds.iter().all(|(_, gain)| (gain - 0.6).abs() < 1.0e-6),
        "the rival voice rides at RIVAL_GAIN: {sounds:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rival_hits_fall_back_to_the_graded_tap_without_a_rival_voice() {
    let dir = write_song_dir("rival_hits_fall_back_to_the_graded_tap_without_a_rival_voice");
    let (sounds, sink) = recorder(&LOCAL_BANK);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        false,
        false,
        100,
        30,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 1.0,
    });
    session.play(0);
    session.advance(12_000_000_000);
    let sounds = sounds.lock().unwrap().clone();
    // The CPU lands on time, so the graded tap is the JUST one; no accent for the rival half.
    assert!(
        sounds.iter().all(|(key, _)| key == "hit_just"),
        "no rival voice means the graded tap: {sounds:?}"
    );
    assert!(sounds.len() >= 9, "every rival object sounds: {sounds:?}");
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
    let (sounds, sink) = recorder(&bank);
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::with_audio_gauge(
        loaded,
        0,
        1.0,
        rbsim::GaugeMode::Standard,
        false,
        true,
        100,
        30,
        sink,
    )
    .unwrap();
    session.set_sfx_config(session::SfxConfig {
        hit_gain: 1.0,
        correct_gain: 1.0,
    });
    session.play(0);
    session.advance(12_000_000_000);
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

#[test]
fn ready_plays_before_the_chart_clock_and_resumes_at_the_same_tick() {
    let dir = write_song_dir("ready-motion");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session =
        Session::with_ready(loaded, 0, 1.0, Box::new(SilentSink::new(48_000)), 30).unwrap();
    assert_eq!(session.scene().ready_tick, None, "settings panel");
    assert_eq!(session.scene().judge_line_center_percent, 100);
    session.play(0);
    session.advance(250_000_000);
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
    session.advance(6_250_000_000);
    assert_eq!(session.scene().judge_line_center_percent, 32);
    session.resume(6_250_000_000);
    session.advance(6_820_000_000);
    assert_eq!(session.scene().judge_line_center_percent, 100);
    assert_eq!(session.scene().ready_tick, None);
    session.advance(7_500_000_000);
    assert_eq!(session.scene().ready_tick, Some(16));
    session.advance(7_735_000_000);
    assert_eq!(session.scene().ready_tick, None);
    assert_eq!(session.scene().frame, -150);
    session.advance(10_233_333_333);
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
        false,
        false,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    assert!(!hidden.shows_opponent());
    hidden.play(0);
    hidden.advance(12_000_000_000);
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
        false,
        false,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    assert!(
        dual.shows_opponent(),
        "dual play forces the opponent half on"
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
    session.play(clock.now_ns());
    assert_eq!(session.phase(), Phase::Playing);
    session.advance(clock.now_ns());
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
        session.advance(now);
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
    session.play(ended + 3_000_000_000);
    assert!(session.result_animation(ended + 3_000_000_000).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pause_freezes_the_chart_and_resume_continues_from_the_same_time() {
    let dir = write_song_dir("pause_freezes_the_chart_and_resume_continues_from_the_same_time");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 1, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    let clock = FakeClock(AtomicU64::new(0));
    session.play(clock.now_ns());
    let now = clock.advance_ns(((session::LEAD_S + 1.0) * 1e9).round() as u64);
    session.advance(now);
    let t = session.chart_time();
    assert!((t - 1.0).abs() < 1e-6, "one second into the chart: {t}");
    session.pause();
    let later = clock.advance_ns(10_000_000_000);
    session.advance(later);
    assert!(
        (session.chart_time() - t).abs() < 1e-6,
        "paused time does not move"
    );
    session.resume(later);
    let resumed = clock.advance_ns(500_000_000);
    session.advance(resumed);
    assert!(
        (session.chart_time() - (t + 0.5)).abs() < 1e-6,
        "resumes from the paused time"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn touches_are_mapped_through_the_width_first_fit_and_judged_in_their_step() {
    let dir =
        write_song_dir("touches_are_mapped_through_the_width_first_fit_and_judged_in_their_step");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 1, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    // A 1536x1360 surface (wider than the field aspect): the width-first fit scales by width
    // (2x) and keeps the logical bottom row flush with the surface bottom, so the field is
    // x = 0..1536 and logical y appears at 2y - 1483 physical.
    session.set_surface(1536, 1360);
    let clock = FakeClock(AtomicU64::new(0));
    session.play(clock.now_ns());

    // Width-first fills the exact width, so no point is outside horizontally; the mapping
    // itself is verified by the hit below. A release outside the field is still kept so
    // nothing stays held — covered by the same path since the crop zone is logical-inside.
    let _ = session.pending_touches();

    let index = session.first_local_note().expect("a local object");
    let (tx, ty) = session.target_point(index);
    let arrival = session.arrival_time_s(index);
    // Play started at monotonic 0, so chart time `arrival` is monotonic LEAD_S + arrival.
    let event_time_ns = ((session::LEAD_S + arrival) * 1e9) as i64;
    let scale = 1536.0f32 / 768.0;
    let oy = 1360.0 - 1360.0 * scale;
    session.push_touch(input::RawTouch {
        pointer: 1,
        action: input::TouchAction::Down,
        x: tx as f32 * scale,
        y: ty as f32 * scale + oy,
        event_time_ns,
    });
    assert_eq!(session.pending_touches(), 1);

    // The render thread reads the event well after the fact; it is still applied in its own step.
    let now = clock.advance_ns(event_time_ns as u64 + 100_000_000);
    session.advance(now);
    assert_eq!(session.pending_touches(), 0);
    let judged = state(&session);
    let hits = judged["just"].as_u64().unwrap()
        + judged["great"].as_u64().unwrap()
        + judged["good"].as_u64().unwrap();
    assert!(hits >= 1, "the on-time press hit: {judged}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clock_correction_during_a_hold_preserves_contact_and_animation() {
    let dir = write_song_dir("hold_clock_correction");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 0, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    session.set_surface(768, 1360);
    session.play(0);
    let arrival_ns = ((session::LEAD_S + session.arrival_time_s(2)) * 1e9).round() as i64;
    let (x, y) = session.target_point(2);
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
    session.advance(now);
    let held = contact_age(&session).expect("hold was hit");
    let frame = session.scene().frame;
    // A live calibration change feeds the same backwards chart clock sample
    // as a delayed DAC anchor. The next display callback is 6 ms later.
    session.set_user_offset_ms(40);
    session.advance(now + 6_000_000);
    assert_eq!(session.scene().frame, frame);
    assert_eq!(contact_age(&session), Some(held));
    session.advance(now + 80_000_000);
    assert!(contact_age(&session).unwrap() > held);

    session.advance(now + 30_000_000_000);
    assert_eq!(session.phase(), Phase::Ended);
    session.play(now + 31_000_000_000);
    session.advance(now + 31_000_000_000);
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
    session.play(0);
    let mut head_frame = None;
    for offset in [13, 17] {
        let time = session::LEAD_S + arrival + f64::from(offset) / 60.0;
        session.advance((time * 1e9).round() as u128);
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
            &session.state_json_for_hud(true, |grade| grade == rbsim::Grade::Miss),
        )
        .unwrap();
        assert!(skinned["judgements"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["grade"] != "MISS"));
        assert_eq!(hud["miss"], skinned["miss"]);
        assert_eq!(hud["counts_in_field"], false);
        assert_eq!(skinned["counts_in_field"], true);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stop_returns_to_ready() {
    let dir = write_song_dir("stop_returns_to_ready");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 1, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    let clock = FakeClock(AtomicU64::new(0));
    session.play(clock.now_ns());
    let now = clock.advance_ns(Duration::from_secs(3).as_nanos() as u64);
    session.advance(now);
    session.stop();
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
        stage.load_collection(paths[idx].clone(), Some(&paths[other]), false);
        stage.play(0);
        let note = stage.first_local_note().unwrap();
        let (x, y) = stage.target_point(note);
        let event_time_ns = ((session::LEAD_S + stage.arrival_time_s(note)) * 1e9).round() as i64;
        stage.push_touch(input::RawTouch {
            pointer: 1,
            action: input::TouchAction::Down,
            x: x as f32,
            y: y as f32,
            event_time_ns,
        });
        stage.advance(event_time_ns as u128 + 16_666_667);
        stage.advance(120_000_000_000);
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
        r#"{"format":1,"id":"long","title":"Long","artist":"Fixture","version":0,"version_name":"","levels":{"m":5},"charts":{"m":"notes_medium.json"},"cover":null,"audio":null}"#,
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
        true,
        false,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    session.play(0);
    let mut step = 0u128;
    while session.phase() != Phase::Ended && step < 3000 {
        step += 1;
        session.advance(step * 16_666_667);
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
        true,
        false,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    let debug: serde_json::Value = serde_json::from_str(&session.debug_json()).unwrap();
    assert_eq!(debug["gauge"], "hard");
    assert_eq!(session.scene().gauge_mode, rbsim::GaugeMode::Hard);
    session.play(0);
    let mut previous = session.scene().life[0].current;
    for step in 1..=300u128 {
        session.advance(step * 16_666_667);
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
        false,
        true,
        100,
        30,
        |_| Box::new(SilentSink::new(48_000)),
    )
    .unwrap();
    // The HUD advertises the mode so the Kotlin side can skip the score/skill records.
    let state: serde_json::Value = serde_json::from_str(&session.state_json()).unwrap();
    assert_eq!(state["autoplay"], true);
    session.play(0);
    // Drive the cursor past the end of the chart without a single touch: AutoPlay must not
    // register any MISS and the finished result must exist (for the result screen) while the
    // collection write is skipped.
    for step in 1..=3000u128 {
        session.advance(step * 16_666_667);
        if matches!(session.phase(), Phase::Ended) {
            break;
        }
    }
    assert!(
        matches!(session.phase(), Phase::Ended),
        "autoplay run reaches the result phase"
    );
    let state: serde_json::Value = serde_json::from_str(&session.state_json()).unwrap();
    assert_eq!(state["miss"], 0, "machine play never misses");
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
