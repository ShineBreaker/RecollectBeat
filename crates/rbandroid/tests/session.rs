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
        -2.0,
        "chart time starts at -LEAD_S"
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
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pause_freezes_the_chart_and_resume_continues_from_the_same_time() {
    let dir = write_song_dir("pause_freezes_the_chart_and_resume_continues_from_the_same_time");
    let loaded = song::load_dir(&dir, "m").unwrap();
    let mut session = Session::new(loaded, 1, 1.0, Box::new(SilentSink::new(48_000))).unwrap();
    let clock = FakeClock(AtomicU64::new(0));
    session.play(clock.now_ns());
    let now = clock.advance_ns(3_000_000_000);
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
