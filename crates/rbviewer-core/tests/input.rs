//! Pointer input through the playback cursor: timing semantics, determinism and frame-rate
//! independence (contract F17) on a synthetic two-note chart. No real data is needed.

use rbchart::{BpmChange, Chart, Note};
use rbsim::Grade;
use rbviewer_core::{
    time_at_frame, Mode, Options, Playback, PointerAction, PointerEvent, PointerTracker,
};

const ARRIVAL_FRAME: i32 = 120; // 1000 ms start + 1000 ms fly at 120 BPM

#[allow(clippy::too_many_arguments)]
fn note(id: u16, side: u8, start_ms: i32, fly_ms: i32, magic: u8) -> Note {
    Note {
        starttime: start_ms,
        flytime: fly_ms,
        id,
        source: -1,
        numreflectnotes: 0,
        reflectnotes: Vec::new(),
        numalsoreflectednotes: 0,
        side,
        istop: 0,
        kind: 0,
        lolength: 0,
        position: 0,
        isset: 0,
        magicnumber: magic,
        param36: 0,
        chainlastid: -1,
        chainnextid: -1,
        chainid: 0,
        chaindeltatime: 0,
    }
}

fn tap_chart() -> Chart {
    let notes = vec![note(0, 0, 1000, 1000, 0x10), note(1, 1, 1000, 1000, 0x10)];
    Chart {
        header: rbchart::HEADER_MAGIC,
        format_type: rbchart::FORMAT_VERSION_CURRENT,
        startbpm: 120.0,
        length: 60_000,
        numnotes: notes.len() as u32,
        numbpmchanges: 0,
        numgeneratednotes: notes.iter().filter(|n| n.magicnumber & 0x10 != 0).count() as u32,
        numsopoints: 0,
        notes,
        bpmchanges: Vec::<BpmChange>::new(),
        sopoints: Vec::new(),
    }
}

fn game(player_side: u8) -> Options {
    Options {
        player_side,
        mode: Mode::Game,
        ..Options::default()
    }
}

fn press_at_local_target(playback: &Playback, time_s: f64) -> PointerEvent {
    let (x, y) = playback.runtime().note(0).target_point();
    PointerEvent {
        pointer: 1,
        action: PointerAction::Down,
        x,
        y,
        time_s,
    }
}

fn local_grade(playback: &Playback, note_index: usize) -> Option<Grade> {
    playback
        .judgement_events()
        .iter()
        .find(|event| event.player == 0 && event.note_index == note_index)
        .map(|event| event.grade)
}

fn run_with_press(chunk: f64, time_s: f64) -> (u64, Option<Grade>, u64) {
    let mut playback = Playback::new(tap_chart(), game(0)).unwrap();
    let mut tracker = PointerTracker::new();
    tracker.push(press_at_local_target(&playback, time_s));
    let end = playback.end_time().min(4.0);
    let mut t = playback.time_s();
    while t < end {
        t = (t + chunk).min(end);
        playback.advance_to_with_input(t, Some(&mut tracker));
    }
    (
        playback.hash().unwrap(),
        local_grade(&playback, 0),
        playback.hash().unwrap_or(0) ^ playback.hash().unwrap_or(0),
    )
}

#[test]
fn without_input_the_local_object_misses() {
    let mut playback = Playback::new(tap_chart(), game(0)).unwrap();
    let hash = playback.run_to_end().unwrap();
    let grade = local_grade(&playback, 0).expect("judged");
    assert_eq!(grade, Grade::Miss);
    // The opponent still hits its half on time.
    assert_eq!(
        local_grade(&playback, 1),
        None,
        "opponent half is not player 0"
    );
    assert!(playback.judgement_events().iter().any(|e| e.player == 1));
    assert_ne!(hash, 0);
}

#[test]
fn press_on_the_arrival_step_is_just() {
    let mut playback = Playback::new(tap_chart(), game(0)).unwrap();
    let mut tracker = PointerTracker::new();
    tracker.push(press_at_local_target(
        &playback,
        time_at_frame(ARRIVAL_FRAME),
    ));
    playback.advance_to_with_input(2.0, Some(&mut tracker));
    assert_eq!(
        local_grade(&playback, 0),
        Some(Grade::Just),
        "a press exactly on the arrival step is the on-time press of rbsim's own tests"
    );
    assert_eq!(playback.frame(), ARRIVAL_FRAME);
}

#[test]
fn same_input_same_log_regardless_of_how_the_cursor_is_chunked() {
    let per_frame = run_with_press(1.0 / 60.0, time_at_frame(ARRIVAL_FRAME));
    let per_60hz = run_with_press(1.0 / 60.0, time_at_frame(ARRIVAL_FRAME));
    let per_120hz = run_with_press(1.0 / 120.0, time_at_frame(ARRIVAL_FRAME));
    let per_165hz = run_with_press(1.0 / 165.0, time_at_frame(ARRIVAL_FRAME));
    let in_one_jump = run_with_press(10.0, time_at_frame(ARRIVAL_FRAME));
    assert_eq!(per_frame.0, per_60hz.0);
    assert_eq!(per_frame.0, per_120hz.0);
    assert_eq!(per_frame.0, per_165hz.0);
    assert_eq!(per_frame.0, in_one_jump.0);
    assert_eq!(per_frame.1, Some(Grade::Just));
    assert_eq!(per_165hz.1, Some(Grade::Just));
}

#[test]
fn presses_inside_the_window_hit_and_beyond_it_miss() {
    // The judgement is positional as well as temporal: the object keeps moving after it reaches
    // its target, so these presses use the target point and only small offsets.
    let (late_just_hash, grade, _) = run_with_press(1.0 / 60.0, time_at_frame(ARRIVAL_FRAME + 2));
    assert_eq!(
        grade,
        Some(Grade::Just),
        "two steps late is still inside the JUST window"
    );
    let (on_time_hash, _, _) = run_with_press(1.0 / 60.0, time_at_frame(ARRIVAL_FRAME));
    // The log records the offset of every judgement, so the two JUST presses hash differently.
    assert_ne!(late_just_hash, on_time_hash);
    let (miss_hash, grade, _) = run_with_press(1.0 / 60.0, time_at_frame(ARRIVAL_FRAME + 6));
    assert_eq!(
        grade,
        Some(Grade::Miss),
        "six steps late is outside every window"
    );
    assert_ne!(miss_hash, on_time_hash);
}

#[test]
fn autoplay_ignores_input() {
    let auto = Options {
        mode: Mode::Auto,
        player_side: 0,
        ..Options::default()
    };
    let mut plain = Playback::new(tap_chart(), auto).unwrap();
    let plain_hash = plain.run_to_end().unwrap();

    let mut with_input = Playback::new(tap_chart(), auto).unwrap();
    let mut tracker = PointerTracker::new();
    tracker.push(press_at_local_target(
        &with_input,
        time_at_frame(ARRIVAL_FRAME),
    ));
    let end = with_input.end_time().min(4.0);
    with_input.advance_to_with_input(end, Some(&mut tracker));
    assert_eq!(with_input.hash(), Some(plain_hash));
}

#[test]
fn seeking_backwards_resets_the_tracker() {
    let mut playback = Playback::new(tap_chart(), game(0)).unwrap();
    let mut tracker = PointerTracker::new();
    tracker.push(press_at_local_target(
        &playback,
        time_at_frame(ARRIVAL_FRAME),
    ));
    playback.advance_to_with_input(2.0, Some(&mut tracker));
    assert_eq!(tracker.pending_len(), 0);
    playback.advance_to_with_input(0.0, Some(&mut tracker));
    assert_eq!(playback.frame(), playback.first_frame().max(0));
    // The press was consumed by the first run; the second run has no input and the object
    // misses once it has left the window.
    playback.advance_to_with_input(4.0, Some(&mut tracker));
    assert_eq!(local_grade(&playback, 0), Some(Grade::Miss));
}
