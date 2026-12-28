//! End-to-end regression on the synthetic RBFF v14 VO + Slider fixture.
//!
//! The chart is 100% hand-authored test data (no third-party chart bytes). It puts native
//! vertical objects, a gold reflection source, a long VO, two multi-segment sliders, random
//! and diagonal notes, and a BPM change inside one compact window so scene projection and
//! instance emission can be checked together.

use rbchart::{Chart, Kind, Side};
use rbsim::Grade;
use rbviewer_core::{
    frame_at_time, time_at_frame, Mode, Options, Playback, SceneGeo, SceneNote, SliderDir,
};

const FIXTURE: &str = include_str!("../../../viewer/tests/fixtures/synthetic_plus.json");

fn preview() -> Playback {
    Playback::from_json(
        FIXTURE,
        Options {
            mode: Mode::Preview,
            player_side: 1,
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

#[test]
fn v14_chart_loads_and_views_distinguish_vertical_objects() {
    let chart = Chart::from_json(FIXTURE).expect("synthetic v14 chart is valid");
    assert_eq!(chart.format_type, 14);
    assert_eq!(chart.notes.len(), 14);
    assert_eq!(chart.sopoints.len(), 5);
    assert_eq!(chart.bpmchanges.len(), 1);
    assert_eq!(chart.bpmchanges[0].kind, 3);
    assert_eq!(chart.bpmchanges[0].event, 150.0);

    let views = chart.ordered_views().unwrap();
    assert_eq!(views.len(), chart.notes.len());
    assert_eq!(views[0].side, Side::One);
    assert_eq!(views[2].side, Side::One);
    let by_id = |id: u16| views.iter().find(|v| v.id == id).unwrap();
    assert!(by_id(0).vertical, "native VO tap (position 1)");
    assert!(by_id(1).vertical, "native gold VO tap (position 3)");
    assert!(
        by_id(3).vertical,
        "native VO long (position 5, lolength 800)"
    );
    assert!(!by_id(4).vertical, "type-2 slider is not vertical");
    assert!(!by_id(5).vertical, "opponent slider is not vertical");
    assert!(!by_id(6).vertical, "random landing position -1");
    assert!(!by_id(7).vertical, "fixed landing but diagonal isset == 2");
    assert_eq!(by_id(4).kind, Kind::Slider);
    assert_eq!(by_id(5).kind, Kind::Slider);
    assert_eq!(by_id(3).hold_ms, 800);
}

#[test]
fn autoplay_clears_with_zero_miss_and_bit_identical_log() {
    let options = Options {
        mode: Mode::Auto,
        player_side: 1,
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
        .any(|e| e.kind == rbsim::EventKind::PointKeep));

    let mut second = Playback::from_json(FIXTURE, options).unwrap();
    assert_eq!(second.run_to_end().unwrap(), Some(hash));
    assert_eq!(second.judgement_events(), first.judgement_events());
}

#[test]
fn flight_scene_exposes_vo_flags_and_three_slider_directions() {
    let mut playback = preview();
    let line_local = playback.scene().geo.line_local as f32;
    let line_opponent = playback.scene().geo.line_opponent as f32;
    assert!(
        playback.runtime().bpm_at(frame_at_time(6.5)) > 149.0,
        "BPM change at 6000 ms applies"
    );

    // All notes share one arrival window (4.0..4.8 s) and fly together at frame 240 (4.0 s).
    let notes = at(&mut playback, 240);
    assert!(notes.len() >= 8, "the representative window is populated");
    assert!(by_index(&notes, 0).vertical && !by_index(&notes, 0).gold);
    assert!(by_index(&notes, 1).vertical && by_index(&notes, 1).gold);
    assert!(by_index(&notes, 3).vertical, "VO long head");
    assert!(!by_index(&notes, 6).vertical, "random position -1");
    assert!(!by_index(&notes, 7).vertical, "diagonal isset == 2");

    let local = by_index(&notes, 4);
    assert!(local.is_slider());
    assert_eq!(local.route_side, 1);
    let dirs: Vec<Option<SliderDir>> = local.slider_chain.iter().map(|v| v.dir).collect();
    assert!(dirs.contains(&Some(SliderDir::Right)));
    assert!(dirs.contains(&Some(SliderDir::Up)));
    assert!(dirs.contains(&Some(SliderDir::Left)));
    assert_eq!(local.slider_chain.last().unwrap().dir, None);
    assert_eq!(local.slider_chain[0].x, local.x);
    assert_eq!(local.slider_chain[0].y, local.y);

    let opp = by_index(&notes, 5);
    assert!(opp.is_slider());
    assert!(!opp.local);
    assert_eq!(opp.route_side, 0);
    let opp_dirs: Vec<Option<SliderDir>> = opp.slider_chain.iter().map(|v| v.dir).collect();
    assert!(opp_dirs.contains(&Some(SliderDir::Left)));
    assert!(opp_dirs.contains(&Some(SliderDir::Right)));
    assert_eq!(opp_dirs.last(), Some(&None));

    let rt = playback.runtime();
    let local_note = rt.note(4);
    let head_x = local_note.target_point().unwrap().0 as f32;
    let xs: Vec<f32> = (0..=2)
        .map(|k| {
            local_note
                .slider_point_x(local_note.slider_points[k].slot)
                .unwrap() as f32
        })
        .collect();
    let t0 = local_note.arrival() as f32;
    let offsets: Vec<f32> = local_note
        .slider_points
        .iter()
        .map(|p| p.offset as f32)
        .collect();
    // 4.25 s: the Right segment head slides horizontally along the local judge line.
    let frame = at(&mut playback, frame_at_time(4.25));
    let local_mid = by_index(&frame, 4);
    assert!((local_mid.y - line_local).abs() < 1e-3);
    assert!((local_mid.slider_chain[0].y - line_local).abs() < 1e-3);
    let u = ((4.25 * 60.0 - t0) / offsets[0]).clamp(0.0, 1.0);
    let expected_x = head_x + (xs[0] - head_x) * u;
    assert!(
        (local_mid.x - expected_x).abs() < 1.0,
        "head interpolates horizontally"
    );
    assert_eq!(local_mid.slider_chain[0].x, local_mid.x);

    // 4.4 s: the third segment (Left) head moves from xs[1] to xs[2] on the same line.
    let left_frame = at(&mut playback, frame_at_time(4.4));
    let left_mid = by_index(&left_frame, 4);
    let u = ((4.4 * 60.0 - t0 - offsets[1]) / (offsets[2] - offsets[1])).clamp(0.0, 1.0);
    let expected_left_x = xs[1] + (xs[2] - xs[1]) * u;
    assert!((left_mid.x - expected_left_x).abs() < 1.0);
    assert_eq!(left_mid.slider_chain[0].dir, Some(SliderDir::Left));

    let opp_note = playback.runtime().note(5);
    let opp_xs: Vec<f32> = (0..=1)
        .map(|k| {
            opp_note
                .slider_point_x(opp_note.slider_points[k].slot)
                .unwrap() as f32
        })
        .collect();
    let opp_span = opp_note.slider_points[0].offset as f32;
    let opp_head_x = opp_note.target_point().unwrap().0 as f32;
    let opp_u = ((4.25 * 60.0 - t0) / opp_span).clamp(0.0, 1.0);
    let opp_expected = opp_head_x + (opp_xs[0] - opp_head_x) * opp_u;
    let opp_mid = by_index(&frame, 5);
    assert!(
        (opp_mid.y - line_opponent).abs() < 1e-3,
        "opponent slider head pinned to the upper judge line"
    );
    assert!((opp_mid.slider_chain[0].y - line_opponent).abs() < 1e-3);
    assert!(
        (opp_mid.x - opp_expected).abs() < 1.0,
        "opponent slider mirrors projection"
    );
}

#[test]
fn rbrender_emits_instances_for_plus_scene() {
    let mut playback = preview();
    let _ = at(&mut playback, 240);
    let scene = playback.scene();
    assert!(scene.notes.iter().any(|n| n.vertical && n.gold));
    assert!(scene
        .notes
        .iter()
        .any(|n| n.is_slider() && n.slider_chain.len() >= 3));
    assert_eq!(
        scene.notes.len(),
        8,
        "all flight-window objects are projected"
    );
    let geo = SceneGeo::from(playback.runtime().notes()[0].geo);
    assert!(geo.line_local > geo.line_opponent);
}
