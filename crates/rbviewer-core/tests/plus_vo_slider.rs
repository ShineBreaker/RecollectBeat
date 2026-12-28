//! End-to-end regression on the synthetic RBFF v14 VO + Slider fixture.
//!
//! The chart is 100% hand-authored test data (no third-party chart bytes). Both chart halves
//! carry a VO tap, a cross-side Gold VO reflection pair, a VO long, and a three-segment slider
//! whose route covers Left, Right, and Up, alongside random and wide notes and a BPM change.

use rbchart::{Chart, Kind, Side};
use rbsim::{EventKind, Grade};
use rbviewer_core::{
    frame_at_time, time_at_frame, Mode, Options, Playback, PointerAction, PointerEvent,
    PointerTracker, SceneGeo, SceneNote, SliderDir,
};

const FIXTURE: &str = include_str!("../../../viewer/tests/fixtures/synthetic_plus.json");

fn preview() -> Playback {
    Playback::from_json(
        FIXTURE,
        Options {
            mode: Mode::Preview,
            player_side: 0,
            show_opponent: true,
            ..Options::default()
        },
    )
    .unwrap()
}

fn at(playback: &mut Playback, frame: i32) -> Vec<SceneNote> {
    playback.advance_to(time_at_frame(frame)).unwrap();
    playback.scene().notes
}

fn by_index(notes: &[SceneNote], index: u32) -> &SceneNote {
    notes.iter().find(|n| n.index == index).unwrap()
}

fn dirs_of(note: &SceneNote) -> Vec<Option<SliderDir>> {
    note.slider_chain.iter().map(|v| v.dir).collect()
}

#[test]
fn v14_chart_loads_valid_and_cross_side_gold_links_resolve() {
    let chart = Chart::from_json(FIXTURE).expect("synthetic v14 chart is valid");
    assert!(chart.validate().is_empty(), "{}", chart.validate());
    assert_eq!(chart.format_type, 14);
    assert_eq!(chart.startbpm, 120.0);
    assert_eq!(chart.length, 10000);
    assert_eq!(chart.notes.len(), 17);
    assert_eq!(chart.numnotes as usize, chart.notes.len());
    assert_eq!(chart.sopoints.len(), 6);
    assert_eq!(chart.numsopoints as usize, chart.sopoints.len());
    assert_eq!(chart.bpmchanges.len(), 1);
    assert_eq!(chart.numbpmchanges as usize, chart.bpmchanges.len());
    assert_eq!(chart.bpmchanges[0].kind, 3);
    assert_eq!(chart.bpmchanges[0].time, 6000);
    assert_eq!(chart.bpmchanges[0].event, 150.0);
    let generated = chart.notes.iter().filter(|n| n.is_source()).count() as u32;
    assert_eq!(generated, 15);
    assert_eq!(chart.numgeneratednotes, generated);

    // Pink Gold (id 1, side 0) reflects a side-1 child; Blue Gold (id 5, side 1) a side-0 child.
    assert_eq!(chart.notes[1].side, 0);
    assert_eq!(chart.notes[1].reflectnotes, vec![8]);
    assert_eq!(chart.notes[8].source, 1);
    assert_eq!(chart.notes[8].side, 1);
    assert_eq!(chart.notes[5].side, 1);
    assert_eq!(chart.notes[5].reflectnotes, vec![9]);
    assert_eq!(chart.notes[9].source, 5);
    assert_eq!(chart.notes[9].side, 0);

    let views = chart.ordered_views().unwrap();
    assert_eq!(views.len(), chart.notes.len());
    let by_id = |id: u16| views.iter().find(|v| v.id == id).unwrap();
    for id in [0, 4] {
        assert!(by_id(id).vertical, "VO tap {id} is vertical");
    }
    for id in [1, 5] {
        assert!(by_id(id).vertical, "Gold VO {id} is vertical");
    }
    for id in [2, 6] {
        assert!(by_id(id).vertical, "VO long {id} is vertical");
        assert_eq!(by_id(id).hold_ms, 750);
    }
    assert_eq!(by_id(0).side, Side::Zero);
    assert_eq!(by_id(4).side, Side::One);
    assert!(!by_id(3).vertical && by_id(3).kind == Kind::Slider);
    assert!(!by_id(7).vertical && by_id(7).kind == Kind::Slider);
    assert!(!by_id(10).vertical, "random landing position -1");
    assert!(
        !by_id(12).vertical && !by_id(16).vertical,
        "post-BPM random taps"
    );
    assert!(
        !by_id(13).vertical && !by_id(14).vertical,
        "wide isset == 2"
    );
    assert!(
        !by_id(8).vertical && !by_id(9).vertical,
        "reflected children are not VO"
    );
    for (id, side) in [(11, Side::One), (13, Side::One), (15, Side::One)] {
        assert_eq!(by_id(id).side, side);
    }
}

#[test]
fn autoplay_clears_with_zero_miss_and_bit_identical_log() {
    let options = Options {
        mode: Mode::Auto,
        player_side: 0,
        show_opponent: true,
        ..Options::default()
    };
    let mut first = Playback::from_json(FIXTURE, options).unwrap();
    let hash = first
        .run_to_end()
        .unwrap()
        .expect("autoplay has a judgement hash");
    let state = first.game_state().unwrap();
    for player in state.counters {
        assert_eq!(player[Grade::Miss.index()], 0);
    }
    assert_eq!(state.achievement, 1.0);
    assert_eq!(state.opponent_achievement, 1.0);
    assert!(first
        .judgement_events()
        .iter()
        .any(|e| e.kind == EventKind::PointKeep));

    let mut second = Playback::from_json(FIXTURE, options).unwrap();
    assert_eq!(second.run_to_end().unwrap(), Some(hash));
    assert_eq!(second.judgement_events(), first.judgement_events());
}

#[test]
fn flight_scene_emits_pink_and_blue_vo_and_all_slider_directions() {
    let mut playback = preview();
    assert_eq!(playback.runtime().note(0).route_side, 1);
    assert_eq!(playback.runtime().note(4).route_side, 0);
    assert!(playback.runtime().note(3).is_local());
    assert!(!playback.runtime().note(7).is_local());
    assert!(
        playback.runtime().bpm_at(frame_at_time(6.5)) > 149.0,
        "BPM change at 6000 ms applies"
    );

    // 3.8 s (frame 228): all 8 main showcase notes are in flight, before reflected children spawn.
    let notes = at(&mut playback, frame_at_time(3.8));
    assert_eq!(
        notes.len(),
        8,
        "the eight main showcase objects fly together"
    );

    let pink_tap = by_index(&notes, 0);
    assert!(pink_tap.vertical && !pink_tap.gold && pink_tap.head_kind == Kind::Tap);
    assert!(pink_tap.red && pink_tap.local && !pink_tap.is_slider());

    let pink_gold = by_index(&notes, 1);
    assert!(pink_gold.gold && pink_gold.vertical && pink_gold.red && pink_gold.local);

    let pink_long = by_index(&notes, 2);
    assert_eq!(pink_long.head_kind, Kind::Long);
    assert!(pink_long.vertical && pink_long.red && pink_long.local);

    let blue_tap = by_index(&notes, 4);
    assert!(blue_tap.vertical && !blue_tap.gold && blue_tap.head_kind == Kind::Tap);
    assert!(!blue_tap.red && !blue_tap.local);

    let blue_gold = by_index(&notes, 5);
    assert!(blue_gold.gold && blue_gold.vertical && !blue_gold.red && !blue_gold.local);

    let blue_long = by_index(&notes, 6);
    assert_eq!(blue_long.head_kind, Kind::Long);
    assert!(blue_long.vertical && !blue_long.red && !blue_long.local);

    let pink_slider = by_index(&notes, 3);
    assert!(pink_slider.is_slider() && pink_slider.local && pink_slider.red);
    assert_eq!(pink_slider.route_side, 1);
    assert_eq!(dirs_of(pink_slider).first(), Some(&Some(SliderDir::Right)));

    let blue_slider = by_index(&notes, 7);
    assert!(blue_slider.is_slider() && !blue_slider.local && !blue_slider.red);
    assert_eq!(blue_slider.route_side, 0);
    assert_eq!(dirs_of(blue_slider).first(), Some(&Some(SliderDir::Left)));
    // The opponent track emerges through the entry-line fade band instead of popping in.
    let opponent_entry_y = playback.runtime().note(7).entry.1 as f32;
    assert_eq!(blue_slider.slider_entry_y, Some(opponent_entry_y));
    assert_eq!(blue_slider.slider_entry_alpha(opponent_entry_y), 0.0);
    assert!(blue_slider.slider_chain.iter().any(|v| {
        let alpha = blue_slider.slider_entry_alpha(v.y);
        alpha > 0.0 && alpha < 1.0
    }));
    assert_eq!(
        blue_slider.slider_entry_alpha(
            SceneGeo::from(playback.runtime().notes()[0].geo).line_opponent as f32
        ),
        1.0
    );

    // Segment interpolation on both judge lines, sampled mid-segment from runtime offsets.
    let geo = SceneGeo::from(playback.runtime().notes()[0].geo);
    for (index, line_y, expected) in [
        (
            3u32,
            geo.line_local as f32,
            [SliderDir::Right, SliderDir::Up, SliderDir::Left],
        ),
        (
            7u32,
            geo.line_opponent as f32,
            [SliderDir::Left, SliderDir::Up, SliderDir::Right],
        ),
    ] {
        let note = playback.runtime().note(index as usize);
        let t0 = note.arrival() as f32;
        let offsets: Vec<f32> = note.slider_points.iter().map(|p| p.offset as f32).collect();
        let head_x = note.target_point().unwrap().0 as f32;
        let xs: Vec<f32> = (0..note.slider_points.len())
            .map(|k| note.slider_point_x(note.slider_points[k].slot).unwrap() as f32)
            .collect();
        let bounds = [0.0, offsets[0], offsets[1]];
        for (seg, dir) in expected.into_iter().enumerate() {
            let elapsed = (bounds[seg] + offsets[seg]) * 0.5;
            let sample_frame = (t0 + elapsed).round() as i32;
            let time_s = time_at_frame(sample_frame);
            playback.advance_to(time_s).unwrap();
            let frame_notes = playback.scene().notes;
            let mid = by_index(&frame_notes, index);
            assert!((mid.y - line_y).abs() < 1e-3, "note {index} pinned to line");
            assert_eq!(
                mid.slider_chain[0].dir,
                Some(dir),
                "note {index} segment {seg}"
            );
            let u = (sample_frame as f32 - t0 - bounds[seg]) / (offsets[seg] - bounds[seg]);
            let expected_x = if seg == 0 {
                head_x + (xs[0] - head_x) * u
            } else {
                xs[seg - 1] + (xs[seg] - xs[seg - 1]) * u
            };
            assert!(
                (mid.x - expected_x).abs() < 1.0,
                "note {index} head x interpolates"
            );
        }
    }

    // Across each slider's flight, both sides emit all three arrow directions and a final cap.
    for (index, first_dir) in [(3u32, SliderDir::Right), (7u32, SliderDir::Left)] {
        let mut seen = Vec::new();
        let mut max_len = 0;
        for frame in frame_at_time(3.8)..=frame_at_time(5.8) {
            let frame_notes = at(&mut playback, frame);
            let Some(slider) = frame_notes.iter().find(|n| n.index == index) else {
                continue;
            };
            max_len = max_len.max(slider.slider_chain.len());
            for dir in dirs_of(slider).into_iter().flatten() {
                if !seen.contains(&dir) {
                    seen.push(dir);
                }
            }
            assert_eq!(slider.slider_chain.last().unwrap().dir, None);
        }
        assert!(
            max_len >= 3,
            "note {index} projects multi-node slider chains"
        );
        assert!(seen.contains(&first_dir));
        assert!(seen.contains(&SliderDir::Left));
        assert!(seen.contains(&SliderDir::Right));
        assert!(seen.contains(&SliderDir::Up));
    }
}

#[test]
fn game_mode_pointer_drag_keeps_pink_slider_head_ticks_and_points() {
    let mut playback = Playback::from_json(
        FIXTURE,
        Options {
            mode: Mode::Game,
            player_side: 0,
            show_opponent: true,
            ..Options::default()
        },
    )
    .unwrap();
    let note = playback
        .runtime()
        .notes()
        .iter()
        .find(|n| n.is_slider() && n.is_local())
        .expect("pink slider is local for player_side 0");
    assert_eq!(note.index, 3);
    let slider_index = note.index;
    let arrival = note.arrival();
    let offsets: Vec<i32> = note.slider_points.iter().map(|p| p.offset).collect();
    assert_eq!(offsets, vec![36, 72, 108]);
    let end = arrival + offsets.last().copied().unwrap();
    let (hx, hy) = note.target_point().unwrap();
    let x_at = |elapsed: i32| note.slider_x_at(elapsed as f32).unwrap().round() as i32;

    let pointer = |action: PointerAction, x: i32, frame: i32| PointerEvent {
        pointer: 1,
        action,
        x,
        y: hy,
        time_s: time_at_frame(frame),
    };
    let mut tracker = PointerTracker::new();
    tracker.push(pointer(PointerAction::Down, hx, arrival));
    for frame in arrival + 1..=end + 2 {
        tracker.push(pointer(PointerAction::Move, x_at(frame - arrival), frame));
    }
    tracker.push(pointer(PointerAction::Up, x_at(end - arrival), end + 3));
    playback
        .advance_to_with_input(time_at_frame(end + 12), Some(&mut tracker))
        .unwrap();

    let events: Vec<_> = playback
        .judgement_events()
        .iter()
        .filter(|e| e.note_index == slider_index)
        .collect();
    assert!(
        events
            .iter()
            .any(|e| e.kind == EventKind::Hit && e.player == 0),
        "slider head Hit expected: {events:?}"
    );
    let tick_keeps = events
        .iter()
        .filter(|e| e.kind == EventKind::TickKeep)
        .count();
    assert!(tick_keeps > 0, "TickKeep events expected: {events:?}");
    assert_eq!(
        events
            .iter()
            .filter(|e| e.kind == EventKind::PointKeep)
            .count(),
        offsets.len(),
        "all 3 PointKeeps expected: {events:?}"
    );
    assert!(
        !events.iter().any(|e| e.grade == Grade::Miss
            || matches!(e.kind, EventKind::PointMiss | EventKind::TickMiss)),
        "no misses on the dragged slider: {events:?}"
    );
}

#[test]
fn rbrender_emits_instances_for_plus_scene() {
    let mut playback = preview();
    let notes = at(&mut playback, frame_at_time(3.8));
    assert!(notes.iter().any(|n| n.vertical && n.gold && n.red));
    assert!(notes.iter().any(|n| n.vertical && n.gold && !n.red));
    assert!(notes
        .iter()
        .any(|n| n.head_kind == Kind::Long && n.vertical && n.red));
    assert!(notes
        .iter()
        .any(|n| n.head_kind == Kind::Long && n.vertical && !n.red));
    assert_eq!(
        notes.iter().filter(|n| n.is_slider()).count(),
        2,
        "both pink and blue slider instances are projected"
    );
    for slider in notes.iter().filter(|n| n.is_slider()) {
        assert!(!slider.slider_chain.is_empty());
        assert!(slider.slider_chain.iter().any(|v| v.dir.is_some()));
        assert_eq!(slider.slider_chain.last().unwrap().dir, None);
    }
    let geo = SceneGeo::from(playback.runtime().notes()[0].geo);
    assert!(geo.line_local > geo.line_opponent);
}
