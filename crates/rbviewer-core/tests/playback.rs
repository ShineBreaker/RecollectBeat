//! Playback tests on the committed synthetic chart.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rbchart::Chart;
use rbviewer_core::{
    frame_at_time, time_at_frame, CollectionDisplay, Mode, Options, Playback, SceneJudgeZone,
    LOGIC_HZ,
};

const FIXTURE: &str = include_str!("../../../viewer/tests/fixtures/synthetic.json");
const PINNED: &str = include_str!("../../../viewer/tests/fixtures/synthetic.game-hash.txt");
const PINNED_HISPEED2: &str =
    include_str!("../../../viewer/tests/fixtures/synthetic.game-hash-hispeed2.txt");

#[test]
fn fixture_hash_matches_the_pinned_native_value() {
    let pinned: serde_json::Value = serde_json::from_str(PINNED).unwrap();
    let mut playback = Playback::new(chart(), Options::default()).unwrap();
    let hash = playback.run_to_end().unwrap().expect("game mode hash");
    assert_eq!(
        format!("0x{hash:016x}"),
        pinned["hash"].as_str().unwrap(),
        "regenerate tests/fixtures/synthetic.game-hash.json only for an intended rule change"
    );
    assert_eq!(playback.frame(), pinned["frame"].as_i64().unwrap() as i32);
    assert_eq!(
        playback.game_state().unwrap().events,
        pinned["events"].as_u64().unwrap() as usize
    );
}

#[test]
fn hi_speed2_hash_matches_the_pinned_native_value() {
    let pinned: serde_json::Value = serde_json::from_str(PINNED_HISPEED2).unwrap();
    let mut playback = Playback::new(
        chart(),
        Options {
            hi_speed: 2.0,
            gauge_mode: Default::default(),
            ..Options::default()
        },
    )
    .unwrap();
    let hash = playback.run_to_end().unwrap().expect("game mode hash");
    assert_eq!(
        format!("0x{hash:016x}"),
        pinned["hash"].as_str().unwrap(),
        "regenerate tests/fixtures/synthetic.game-hash-hispeed2.txt only for an intended rule change"
    );
    assert_eq!(playback.frame(), pinned["frame"].as_i64().unwrap() as i32);
    assert_eq!(
        playback.game_state().unwrap().events,
        pinned["events"].as_u64().unwrap() as usize,
        "the event count is speed-independent (same objects, same schedule)"
    );
}

#[test]
fn hi_speed2_recedes_the_opponent_half_and_scales_the_runway() {
    let playback = Playback::new(
        chart(),
        Options {
            hi_speed: 2.0,
            gauge_mode: Default::default(),
            ..Options::default()
        },
    )
    .unwrap();
    let geo = playback.scene().geo;
    assert_eq!(geo.hi_speed, 2.0);
    assert_eq!(geo.caption_inset, 140);
    // The local half never moves: the aux/judgement spacing stays the arcade 227 at every
    // factor.
    assert_eq!(geo.line_local, 1098);
    assert_eq!(geo.aux_local, 871);
    assert_eq!(geo.line_local - geo.aux_local, 227);
    // x2.0 is raw level 10: e4c = 894. The opponent half keeps its own 227 spacing.
    assert_eq!(geo.line_opponent, 204 - 894);
    assert_eq!(geo.aux_opponent, 431 - 894);
    assert_eq!(geo.line_opponent - geo.aux_opponent, -227);
    // The local entry line follows the receded opposing line (inset 72); the opponent entry
    // stays on the fixed local line.
    assert_eq!(geo.entry_local, 276 - 894);
    assert_eq!(geo.entry_opponent, 1026);
    assert_eq!(geo.border_local, 1222 + 124);
    assert_eq!(geo.border_opponent, 80 - 894);
    // hi_speed 1 is the arcade geometry.
    let arcade = Playback::new(chart(), Options::default())
        .unwrap()
        .scene()
        .geo;
    assert_eq!(arcade.line_local, 1098);
    assert_eq!(arcade.line_opponent, 204);
    assert_eq!(arcade.entry_local, 276);
    assert_eq!(arcade.entry_opponent, 1026);
    assert_eq!((arcade.caption_inset, arcade.border_local), (0, 1222));
    assert_eq!(arcade.border_opponent, 80);
}

#[test]
fn invalid_hi_speed_is_rejected() {
    assert!(Playback::new(
        chart(),
        Options {
            hi_speed: 0.5,
            gauge_mode: Default::default(),
            ..Options::default()
        }
    )
    .is_err());
    assert!(Playback::new(
        chart(),
        Options {
            hi_speed: f32::NAN,
            gauge_mode: Default::default(),
            ..Options::default()
        }
    )
    .is_err());
    assert!(Playback::new(
        chart(),
        Options {
            hi_speed: 3.1,
            gauge_mode: Default::default(),
            ..Options::default()
        }
    )
    .is_err());
    assert!(Playback::new(
        chart(),
        Options {
            hi_speed: 1.23,
            gauge_mode: Default::default(),
            ..Options::default()
        }
    )
    .is_err());
}

fn chart() -> Chart {
    Chart::from_json(FIXTURE).expect("synthetic fixture must validate")
}

fn options(mode: Mode, show_opponent: bool) -> Options {
    Options {
        mode,
        show_opponent,
        gauge_mode: Default::default(),
        ..Options::default()
    }
}

fn scene_positions(playback: &Playback) -> BTreeMap<u32, (i32, i32)> {
    playback
        .scene()
        .notes
        .iter()
        .map(|n| (n.index, (n.x as i32, n.y as i32)))
        .collect()
}

#[test]
fn fixture_is_valid_and_complete() {
    let chart = chart();
    assert_eq!(chart.notes.len(), 20);
    assert_eq!(chart.sopoints.len(), 4);
    assert_eq!(chart.numgeneratednotes, 19);
    let info = rbviewer_core::ChartInfo::from_chart(&chart).unwrap();
    assert_eq!(info.kinds.tap, 11);
    assert_eq!(info.kinds.long, 4);
    assert_eq!(info.kinds.slide, 3);
    assert_eq!(info.kinds.switch_long, 2);
    assert_eq!(info.sides, [11, 9]);
    assert!(info.has_switch_long);
    assert_eq!(info.time_markers, 1);
    assert_eq!(info.bpm_changes, 1);
}

#[test]
fn scene_preserves_wide_note_width_flags() {
    let mut chart = chart();
    chart.notes[2].isset = 1;
    chart.notes[4].isset = 2;
    let mut playback = Playback::new(chart, options(Mode::Preview, true)).unwrap();
    playback
        .advance_to(time_at_frame(playback.runtime().note(4).start_frames))
        .unwrap();
    let notes = playback.scene().notes;
    assert_eq!(notes.iter().find(|note| note.index == 2).unwrap().isset, 1);
    assert_eq!(notes.iter().find(|note| note.index == 4).unwrap().isset, 2);
}

#[test]
fn bounds_cover_the_pre_roll_and_the_tail() {
    let playback = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    // Note 11 starts at -100 ms and the loader truncates to -6 steps.
    assert_eq!(playback.first_frame(), -6);
    assert!((playback.first_time() - (-0.1)).abs() < 1e-9);
    // The chart is 6 s; the last switch point ends at 5.8 s and the viewer keeps a 2 s tail.
    assert_eq!(playback.end_frame(), 540);
    assert!((playback.end_time() - 9.0).abs() < 1e-9);
}

#[test]
fn judge_line_fades_before_ready_then_displays_the_completed_clock_step() {
    let mut chart = chart();
    chart.startbpm = 112.5;
    chart.bpmchanges = vec![rbchart::BpmChange {
        kind: 3,
        id: 0,
        time: 1067,
        event: 225.0,
    }];
    chart.numbpmchanges = 1;
    let mut p = Playback::new(chart, options(Mode::Game, false)).unwrap();
    p.set_ready_frames(2).unwrap();
    for (time, frame, ready, center, band) in [
        (-226, -150, None, 2, 2),
        (-202, -150, None, 50, 50),
        (-177, -150, None, 100, 100),
        (-152, -150, Some(0), 100, 100),
        (-151, -150, Some(1), 100, 100),
        (1, 1, None, 100, 100),
        (64, 64, None, 100, 100),
        (65, 65, None, 100, 32),
        (66, 66, None, 100, 93),
        (-202, -150, None, 50, 50),
    ] {
        p.advance_to(time_at_frame(time)).unwrap();
        let s = p.scene();
        assert_eq!(s.stage_tick, time + 226);
        assert_eq!(s.background_alpha_percent, (time + 227).min(100) as u8);
        assert_eq!(
            (
                s.frame,
                s.ready_tick,
                s.judge_line_center_percent,
                s.judge_line_glow_percent
            ),
            (frame, ready, center, band),
            "transport step {time}"
        );
    }
}

#[test]
fn stage_clock_reaches_205_updates_when_the_chart_starts_at_minus_150() {
    // : the ordinary stage runs 74 entry updates and the 131-frame READY
    // movie before the song clock leaves -150. The TOP-ring movie advances on
    // this same stage clock, so its phase at chart frame -150 is 205 mod 60.
    let mut p = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    p.set_ready_frames(rbviewer_core::playback::BUILTIN_READY_FRAMES)
        .unwrap();
    // The song clock is parked at -150 through entry and READY; only the stage
    // clock advances. The reported scene frame therefore stays -150 until the
    // movie finishes.
    for (time, frame, tick) in [
        (time_at_frame(-355), -150, 0),
        (time_at_frame(-150), -150, 205),
        (time_at_frame(-149), -149, 206),
    ] {
        p.advance_to(time).unwrap();
        let scene = p.scene();
        assert_eq!(scene.frame, frame);
        assert_eq!(scene.stage_tick, tick, "transport time {time}");
    }
}

#[test]
fn judge_line_preserves_the_layer_percent_after_a_pre_roll_slowdown() {
    let mut chart = chart();
    chart.startbpm = 180.0;
    chart.bpmchanges = vec![rbchart::BpmChange {
        kind: 3,
        id: 0,
        time: -1000,
        event: 90.0,
    }];
    chart.numbpmchanges = 1;
    let mut p = Playback::new(chart, options(Mode::Game, false)).unwrap();
    p.set_ready_frames(2).unwrap();
    // The line updates before the clock, so clock step 1 is displayed at 2.
    for (frame, expected) in [(1, 100), (2, 135), (17, 108), (64, 96), (2, 135)] {
        p.advance_to(time_at_frame(frame)).unwrap();
        let scene = p.scene();
        assert_eq!(scene.judge_line_center_percent, 100);
        assert_eq!(scene.judge_line_glow_percent, expected, "frame {frame}");
    }
}

#[test]
fn source_hold_starts_moving_after_the_rounded_entry_beat() {
    let mut chart = chart();
    chart.notes.truncate(1);
    let note = &mut chart.notes[0];
    note.starttime = 100_000;
    note.flytime = 1_000;
    note.kind = 1;
    note.lolength = 500;
    note.numreflectnotes = 0;
    note.reflectnotes.clear();
    chart.length = 104_000;
    chart.startbpm = 179.99998;
    chart.numnotes = 1;
    chart.numgeneratednotes = 1;
    chart.sopoints.clear();
    chart.numsopoints = 0;
    chart.bpmchanges.clear();
    chart.numbpmchanges = 0;
    for mode in [Mode::Game, Mode::Preview] {
        let mut play = Playback::new(chart.clone(), options(mode, true)).unwrap();
        play.advance_to(time_at_frame(6019)).unwrap();
        let waiting = play.scene().notes.remove(0);
        assert!(waiting.waiting);
        assert_eq!(waiting.entry_alpha(), 0.95);
        play.advance_to(time_at_frame(6020)).unwrap();
        let ready = play.scene().notes.remove(0);
        assert!(!ready.waiting);
        assert_eq!((ready.x, ready.y), (waiting.x, waiting.y));
        play.advance_to(time_at_frame(6021)).unwrap();
        let moving = play.scene().notes.remove(0);
        assert_ne!((moving.x, moving.y), (waiting.x, waiting.y));
    }
}

#[test]
fn judgement_events_are_exposed_for_sound() {
    let mut playback = Playback::new(chart(), options(Mode::Auto, true)).unwrap();
    playback.run_to_end().unwrap();
    let events = playback.judgement_events();
    assert!(!events.is_empty());
    assert!(events.iter().any(|event| event.kind.as_str() == "hit"));
    assert!(events
        .iter()
        .all(|event| event.frame >= playback.first_frame()));
}

#[test]
fn bigbang_hit_age_counts_from_the_latest_local_slide_hit() {
    // `player` is the judge's own side marker (0 = local), independent of the scene rule.
    let slide_hits = |playback: &Playback, player: u8| -> Vec<i32> {
        playback
            .judgement_events()
            .iter()
            .filter(|event| {
                event.player == player
                    && event.kind == rbsim::EventKind::Hit
                    && playback.runtime().note(event.note_index).kind == rbchart::Kind::Slide
            })
            .map(|event| event.frame)
            .collect()
    };
    // AutoPlay lands everything on both halves, and an AutoPlay run always shows the rival
    // half (as `Session::new` requests it), so the rival slide does reach the impact pool.
    // The fixture has two local slides and one rival slide: only the local ones start the
    // counter, and each restarts it.
    let mut playback = Playback::new(chart(), options(Mode::Auto, true)).unwrap();
    assert_eq!(playback.scene().bigbang_hit_age, None);
    playback.run_to_end().unwrap();
    let hits = slide_hits(&playback, 0);
    assert_eq!(hits.len(), 2);
    let rival_hits = slide_hits(&playback, 1);
    assert_eq!(rival_hits.len(), 1);
    // The rival hit lands between the two local ones, i.e. while a shake is running.
    assert!(hits[0] < rival_hits[0] && rival_hits[0] < hits[1]);
    let mut playback = Playback::new(chart(), options(Mode::Auto, true)).unwrap();
    while playback.time_s() < playback.end_time() {
        playback
            .advance_to(time_at_frame(playback.frame() + 1))
            .unwrap();
        let frame = playback.frame();
        let expected = hits
            .iter()
            .rev()
            .find(|&&hit| hit <= frame)
            .map(|hit| frame - hit);
        assert_eq!(playback.scene().bigbang_hit_age, expected, "frame {frame}");
        let words = rbviewer_core::hud::HudFrame::capture(&playback, 1).words();
        assert_eq!(words[22], expected.unwrap_or(-1));
        assert_eq!(&words[26..46], &[0; 20], "autoplay has no timing samples");
    }
    // An untouched chart never shakes: misses are not hits.
    let mut playback = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    playback.run_to_end().unwrap();
    assert!(slide_hits(&playback, 0).is_empty());
    assert_eq!(playback.scene().bigbang_hit_age, None);
}

#[test]
fn timeline_density_covers_every_runtime_note() {
    let playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    for bins in [1, 7, 64, 512] {
        let density = playback.note_density(bins);
        assert_eq!(density.len(), bins);
        assert_eq!(
            density.iter().copied().sum::<u32>() as usize,
            playback.runtime().len(),
            "every runtime note must land in exactly one bin"
        );
    }
    assert!(playback.note_density(64).iter().any(|&count| count > 0));
}

#[test]
fn preview_object_reaches_its_target_pixel() {
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    let note = playback.runtime().note(1).clone();
    let (tx, ty) = note.target_point().expect("valid chart target");
    // The arcade tests input before advancing the actor. A reflected tap
    // reaches its target at c0=1 and moves past it on the next step.
    playback
        .advance_to(time_at_frame(note.arrival() - 1))
        .unwrap();
    let scene = playback.scene();
    let seen = scene
        .notes
        .iter()
        .find(|n| n.index == 1)
        .expect("note 1 must be visible at its arrival");
    assert!(
        (seen.x - tx as f32).abs() <= 2.0 && (seen.y - ty as f32).abs() <= 2.0,
        "note 1 at ({}, {}), target ({tx}, {ty})",
        seen.x,
        seen.y
    );
    assert_eq!(seen.kind, 0);
    assert!(!seen.local);
}

#[test]
fn sampling_rate_does_not_change_the_result() {
    let reference = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    let end = reference.end_time();
    let mut hashes = Vec::new();

    for hz in [60.0_f64, 90.0, 120.0, 144.0, 165.0] {
        let mut playback = Playback::new(chart(), options(Mode::Game, false)).unwrap();
        let mut t = playback.first_time();
        while t < end {
            playback.advance_to(t).unwrap();
            t += 1.0 / hz;
        }
        playback.advance_to(end).unwrap();
        let hash = playback.hash().expect("game mode has a hash");
        assert_eq!(playback.frame(), playback.end_frame());
        hashes.push((hz, hash));
    }
    let first = hashes[0].1;
    for (hz, hash) in &hashes {
        assert_eq!(
            *hash, first,
            "sampling at {hz} Hz produced a different hash"
        );
    }

    let mut one_go = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    assert_eq!(one_go.run_to_end().unwrap(), Some(first));
}

#[test]
fn seeking_back_rebuilds_the_same_state() {
    let mut playback = Playback::new(chart(), options(Mode::Game, true)).unwrap();
    playback.advance_to(2.0).unwrap();
    let frame = playback.frame();
    let hash = playback.hash();
    let positions = scene_positions(&playback);
    assert!(!positions.is_empty());

    playback.advance_to(5.0).unwrap();
    playback.advance_to(2.0).unwrap();
    assert_eq!(playback.frame(), frame);
    assert_eq!(playback.hash(), hash);
    assert_eq!(scene_positions(&playback), positions);
}

#[test]
fn preview_shows_both_halves_and_game_hides_the_opponent() {
    let mut preview = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    // 2.4 s: note 7 (local) is in flight and note 8 (opponent) just spawned.
    preview.advance_to(2.4).unwrap();
    let scene = preview.scene();
    assert!(scene.notes.iter().any(|n| n.local));
    assert!(scene.notes.iter().any(|n| !n.local));

    let mut game = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    game.advance_to(2.4).unwrap();
    assert!(game.scene().notes.iter().all(|n| n.local));

    let mut both = Playback::new(chart(), options(Mode::Game, true)).unwrap();
    both.advance_to(2.4).unwrap();
    assert!(both.scene().notes.iter().any(|n| !n.local));
}

#[test]
fn ordinary_hold_retracts_towards_the_pinned_head() {
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    // A short source hold in the synthetic chart.
    let note = playback.runtime().note(19).clone();
    assert_eq!(note.kind, rbchart::Kind::Long);
    let arrival = note.arrival();
    let lol = note.lol_frames.max(1);
    let target = note.target_point().expect("valid chart target");
    let at = |pb: &mut Playback, frame: i32| {
        pb.advance_to(time_at_frame(frame)).unwrap();
        pb.scene()
            .notes
            .iter()
            .find(|n| n.index == 19)
            .map(|n| (n.body_visible_px, n.tail_pos, n.x, n.y))
    };

    // Arrival: the head pins at the target and the body is at its width.
    let (w_arr, tail_arr, x_arr, y_arr) = at(&mut playback, arrival).expect("note 19 at arrival");
    assert!(w_arr > 1.0, "body visible at arrival: {w_arr}");
    assert!(tail_arr.is_some());
    assert_eq!(
        (x_arr as i32, y_arr as i32),
        target,
        "head pinned at the target"
    );

    // The measured head-to-tail vector shrinks as the remaining duration falls.
    let mut widths = Vec::new();
    for step in [(lol * 3) / 4, lol - 3, lol - 1] {
        let (w, _, x, y) = at(&mut playback, arrival + step).expect("note 19 during hold");
        widths.push(w);
        assert_eq!(
            (x as i32, y as i32),
            target,
            "head stays pinned during the hold"
        );
    }
    assert!(
        widths[0] > widths[1] && widths[1] > widths[2],
        "the body retracts during the hold: {widths:?}"
    );

    // Hold end: the tail caught up with the head, the body is gone.
    let end = at(&mut playback, arrival + lol + 2);
    if let Some((w_end, _, _, _)) = end {
        assert!(w_end <= 1.0, "body collapsed at the hold end: {w_end}");
    }
}

#[test]
fn long_body_grows_out_of_the_entry_point_during_the_flight() {
    // Note 2 waits for 30 of its 36 flight steps before its short growth phase.
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    let note = playback.runtime().note(2).clone();
    assert_eq!(note.kind, rbchart::Kind::Long);
    let arrival = note.arrival();
    let at = |pb: &mut Playback, frame: i32| {
        pb.advance_to(time_at_frame(frame)).unwrap();
        pb.scene()
            .notes
            .iter()
            .find(|n| n.index == 2)
            .map(|n| (n.body_visible_px, n.tail_pos, n.x, n.y))
    };

    // During the waiting phase the head does not move, so there is no body at all.
    let early = at(&mut playback, arrival - 30);
    if let Some((w, _, _, _)) = early {
        assert!(w <= 1.0, "no body while the head is still waiting: {w}");
    }

    // At arrival the tail is still back along the short flight path: the body is shorter
    // than the full one-hold width and attached behind the head.
    let (w_arr, tail_arr, x_arr, y_arr) = at(&mut playback, arrival).expect("note 2 at arrival");
    let target = note.target_point().expect("valid chart target");
    assert_eq!((x_arr as i32, y_arr as i32), target);
    assert!(w_arr > 1.0, "body visible at arrival: {w_arr}");
    assert!(
        w_arr < note.lol_frames as f32 * 20.0,
        "short flight: the body cannot be at full width yet: {w_arr}"
    );
    let (tx, ty) = tail_arr.expect("tail position at arrival");
    assert!(
        ty < y_arr - 1.0,
        "the tail trails above the head on a falling object: tail y {ty}, head y {y_arr}"
    );
    assert!(
        (tx - x_arr).abs() < 130.0,
        "the tail stays near the entry lane: tail x {tx}, head x {x_arr}"
    );
}

#[test]
fn growing_hold_tail_stays_anchored_between_logic_steps() {
    // During growth the tail is the fixed origin and the head pulls away. A sub-step sample
    // must therefore keep the same tail pixel; dragging it with the interpolated head creates
    // a one-step sawtooth on 120/165 Hz displays. The visible body length must also follow the
    // actual head-to-tail chord instead of the previous logic step's fixed offset.
    struct Sample {
        body_px: f32,
        visible_px: f32,
        tail: Option<(f32, f32)>,
        x: f32,
        y: f32,
    }
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    let note = playback.runtime().note(19).clone();
    let arrival = note.arrival();
    let sample = |pb: &mut Playback, time: f64| {
        pb.advance_to(time).unwrap();
        pb.scene()
            .notes
            .iter()
            .find(|n| n.index == 19)
            .map(|n| Sample {
                body_px: n.body_px,
                visible_px: n.body_visible_px,
                tail: n.tail_pos,
                x: n.x,
                y: n.y,
            })
    };

    let mut previous: Option<Sample> = None;
    let mut checked = false;
    for frame in (arrival - 8)..=arrival {
        let Some(current) = sample(&mut playback, time_at_frame(frame)) else {
            previous = None;
            continue;
        };
        if let Some(previous) = previous {
            if current.body_px > previous.body_px + 0.5 {
                let mid = sample(&mut playback, time_at_frame(frame - 1) + 0.5 / LOGIC_HZ)
                    .expect("growing hold at the sub-step sample");
                let anchor = previous.tail.unwrap_or((previous.x, previous.y));
                let after = mid.tail.expect("growing hold exposes its tail mid-step");
                assert!(
                    (anchor.0 - after.0).abs() < 0.01 && (anchor.1 - after.1).abs() < 0.01,
                    "growing tail moved inside a step: {anchor:?} -> {after:?}"
                );
                let chord = (mid.x - after.0).hypot(mid.y - after.1);
                assert!(
                    (mid.visible_px - chord).abs() < 0.01,
                    "body length {} is not the head-tail chord {chord}",
                    mid.visible_px
                );
                let step_width = current.visible_px - previous.visible_px;
                assert!(
                    mid.visible_px > previous.visible_px + step_width * 0.2
                        && mid.visible_px < current.visible_px - step_width * 0.2,
                    "body must stretch inside the growth step: {} -> {} -> {}",
                    previous.visible_px,
                    mid.visible_px,
                    current.visible_px
                );
                checked = true;
                break;
            }
        }
        previous = Some(current);
    }
    assert!(checked, "the synthetic hold never entered a growing step");
}

#[test]
fn long_body_joins_its_endpoints_on_both_halves() {
    // Sweep the whole lifetime of the four long notes in preview mode: the visible width never
    // exceeds the full span, the tail never overtakes the head along the fall direction,
    // and the width is non-increasing once the head is pinned at the line.
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    let longs: Vec<usize> = (0..playback.runtime().len())
        .filter(|&i| playback.runtime().note(i).kind == rbchart::Kind::Long)
        .collect();
    assert!(!longs.is_empty());
    let mut saw_retract = false;
    for frame in playback.first_frame()..playback.end_frame() {
        playback.advance_to(time_at_frame(frame)).unwrap();
        let scene = playback.scene();
        for note in scene.notes.iter().filter(|n| n.is_long()) {
            assert!(
                note.body_visible_px <= note.body_px + 0.5,
                "frame {frame} note {}: width {} exceeds cap {}",
                note.index,
                note.body_visible_px,
                note.body_px
            );
            if let Some((tx, ty)) = note.tail_pos {
                // The tail never overtakes the head along the flight direction: local bottom
                // objects fall downwards (tail above, smaller y), opponent objects fly upwards
                // (tail below, larger y). Top objects bounce in the middle band, skip them.
                if !note.top && note.c0 <= 0 {
                    let behind = if note.local {
                        ty <= note.y + 0.5
                    } else {
                        ty >= note.y - 0.5
                    };
                    assert!(
                        behind,
                        "frame {frame} note {}: tail y {ty} overtook head y {} (local {})",
                        note.index, note.y, note.local
                    );
                }
                let width = ((note.x - tx).hypot(note.y - ty)).min(note.body_px);
                assert!(
                    (width - note.body_visible_px).abs() < 0.5,
                    "frame {frame} note {}: width {} is not the tail chord {}",
                    note.index,
                    note.body_visible_px,
                    width
                );
            }
            if note.c0 < -5 && note.body_visible_px > 1.0 {
                saw_retract = true;
            }
        }
    }
    assert!(
        saw_retract,
        "some long note keeps a visible body into the hold"
    );
    let _ = longs;
}

#[test]
fn invalid_side_is_rejected() {
    let options = Options {
        player_side: 3,
        gauge_mode: Default::default(),
        ..Options::default()
    };
    let err = match Playback::new(chart(), options) {
        Ok(_) => panic!("player_side 3 must be rejected"),
        Err(err) => err,
    };
    assert!(err.contains("player_side"));
}

#[test]
fn dual_side_makes_every_object_local() {
    // Dual play (player_side 2): both halves judge by touch, so no note may load as foreign.
    let options = Options {
        player_side: 2,
        gauge_mode: Default::default(),
        ..Options::default()
    };
    let playback = Playback::new(chart(), options).expect("dual side loads");
    assert!(
        playback
            .runtime()
            .notes()
            .iter()
            .all(|note| note.is_local()),
        "dual runtime: every object is local"
    );
}

#[test]
fn dual_side_routes_by_chart_half() {
    // Dual play must not collapse both halves onto the lower line: chart side 0 flies in the
    // upper screen half (route_side 0), chart side 1 in the lower one. Objects of both halves
    // therefore approach their own judgement lines, exactly what the opponent side of a solo
    // run already does in the measured geometry.
    let options = Options {
        player_side: 2,
        gauge_mode: Default::default(),
        ..Options::default()
    };
    let playback = Playback::new(chart(), options).expect("dual side loads");
    let mut counts = [0usize; 2];
    for note in playback.runtime().notes() {
        assert_eq!(
            note.route_side,
            usize::from(note.side),
            "dual route of note {}",
            note.index
        );
        counts[note.route_side] += 1;
    }
    assert!(counts[0] > 0 && counts[1] > 0, "both screen halves used");
    // The y of the target point must sit on the half's own judgement line, not stacked on the
    // lower one.
    for note in playback.runtime().notes() {
        let target = note.target_point().expect("valid chart target");
        let line = note.geo.judge_line(note.route_side);
        if !note.top {
            assert_eq!(target.1, line, "note {} target line", note.index);
        }
    }
}

#[test]
fn frame_mapping_is_stable_across_samples() {
    assert_eq!(frame_at_time(0.0), 0);
    assert_eq!(frame_at_time(time_at_frame(1234)), 1234);
    assert_eq!(frame_at_time(-0.1), -6);
}

#[test]
fn exact_step_times_keep_the_arcade_integer_positions() {
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    for frame in [100, 200, 300] {
        playback.advance_to(time_at_frame(frame)).unwrap();
        assert_eq!(
            playback.step_fraction(),
            0.0,
            "frame {frame} must sample the exact step state"
        );
        for note in playback.scene().notes {
            assert_eq!(
                (note.x.fract(), note.y.fract()),
                (0.0, 0.0),
                "note {} at frame {frame}: ({}, {})",
                note.index,
                note.x,
                note.y
            );
        }
    }
}

#[test]
fn mid_step_positions_interpolate_the_flight() {
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    // Note 1 is an opponent tap in free flight around frame 200 of the synthetic chart.
    let frame = 200;
    playback.advance_to(time_at_frame(frame)).unwrap();
    let scene = playback.scene();
    let flying: Vec<_> = scene
        .notes
        .iter()
        .filter(|n| !n.waiting && !n.is_long() && !n.is_switch_long() && n.c0 > 2)
        .map(|n| (n.index, n.x, n.y))
        .collect();
    assert!(!flying.is_empty(), "frame {frame} needs flying notes");

    playback.advance_to(time_at_frame(frame + 1)).unwrap();
    let next: Vec<_> = playback
        .scene()
        .notes
        .iter()
        .map(|n| (n.index, n.x, n.y))
        .collect();

    playback
        .advance_to(time_at_frame(frame) + 0.5 / 60.0)
        .unwrap();
    assert!((playback.step_fraction() - 0.5).abs() < 0.01);
    let mid = playback.scene();
    let mut checked = 0;
    for (index, x0, y0) in flying {
        let Some(&(_, x1, y1)) = next.iter().find(|(i, _, _)| *i == index) else {
            continue;
        };
        let Some(note) = mid.notes.iter().find(|n| n.index == index) else {
            continue;
        };
        let moved = (x1 - x0).hypot(y1 - y0);
        if moved < 2.0 {
            continue;
        }
        checked += 1;
        let mx = (x0 + x1) / 2.0;
        let my = (y0 + y1) / 2.0;
        // The integer endpoints quantize the continuous path to whole pixels, so
        // the midpoint can sit up to half a pixel off the segment plus its own
        // rounding. Anything beyond that is the interpolation going wrong.
        assert!(
            (note.x - mx).abs() <= 1.0 && (note.y - my).abs() <= 1.0,
            "note {index} mid-step ({}, {}) is off the segment ({x0}, {y0})-({x1}, {y1})",
            note.x,
            note.y
        );
        assert!(
            (note.x - x0).hypot(note.y - y0) > 0.2,
            "note {index} did not move inside the step"
        );
    }
    assert!(checked > 0, "no note moved enough to verify interpolation");
}

#[test]
fn pinned_hold_retracts_smoothly_while_its_head_stays_put() {
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    let note = playback.runtime().note(19).clone();
    let arrival = note.arrival();
    let target = note.target_point().expect("valid chart target");
    // A few steps into the hold: the tail retracts along a fixed vector, so the
    // mid-step tail must sit on the segment between the two step positions.
    let frame = arrival + note.lol_frames.max(1) / 2;
    let tail_at = |pb: &mut Playback, time: f64| {
        pb.advance_to(time).unwrap();
        pb.scene()
            .notes
            .iter()
            .find(|n| n.index == 19)
            .and_then(|n| n.tail_pos)
    };
    let start = tail_at(&mut playback, time_at_frame(frame)).expect("tail at the step");
    let end = tail_at(&mut playback, time_at_frame(frame + 1)).expect("tail at the next step");
    let moved = (end.0 - start.0).hypot(end.1 - start.1);
    assert!(
        moved > 1.0,
        "the tail must retract at frame {frame}: {moved}"
    );
    let mid = tail_at(&mut playback, time_at_frame(frame) + 0.5 / 60.0).expect("tail mid-step");
    let expected = ((start.0 + end.0) / 2.0, (start.1 + end.1) / 2.0);
    assert!(
        (mid.0 - expected.0).abs() <= 1.0 && (mid.1 - expected.1).abs() <= 1.0,
        "mid-step tail {mid:?} is off the segment {start:?}-{end:?}"
    );
    let scene = playback.scene();
    let head = scene.notes.iter().find(|n| n.index == 19).unwrap();
    assert_eq!(
        (head.x, head.y),
        (target.0 as f32, target.1 as f32),
        "the pinned head must not drift inside a step"
    );
}

#[test]
fn ordinary_hold_lifecycle_has_no_render_seam() {
    // Sample the last display frame before every logic boundary and compare it with the next
    // exact step. Growth, the lock to the moving head, the pin and the first retracting step
    // all switch interpolation formulas; a seam there shows up as a one-step jump on a display
    // faster than 60 Hz. Whole-pixel route quantization still allows about one pixel of slack.
    struct Sample {
        x: f32,
        y: f32,
        tail: Option<(f32, f32)>,
        body: f32,
        opacity: f32,
        c0: i32,
    }
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    let note = playback.runtime().note(19).clone();
    let arrival = note.arrival();
    let start = arrival - 12;
    let end = arrival + note.lol_frames.max(1) + 12;
    let sample = |pb: &mut Playback, time: f64| {
        pb.advance_to(time).unwrap();
        pb.scene()
            .notes
            .iter()
            .find(|n| n.index == 19)
            .map(|n| Sample {
                x: n.x,
                y: n.y,
                tail: n.tail_pos,
                body: n.body_visible_px,
                opacity: n.opacity(),
                c0: n.c0,
            })
    };

    let mut previous = sample(&mut playback, time_at_frame(start));
    let (mut saw_growth, mut saw_pin, mut saw_retract, mut saw_zero, mut saw_fade) =
        (false, false, false, false, false);
    let mut boundaries = 0;
    for frame in (start + 1)..=end {
        // The last display frame of the previous logic step. The engine still holds the
        // previous step state; only the scene interpolation advances.
        let mid = sample(&mut playback, time_at_frame(frame - 1) + 0.999 / LOGIC_HZ);
        let current = sample(&mut playback, time_at_frame(frame));
        let (Some(previous_note), Some(current_note), Some(mid_note)) =
            (previous.as_ref(), current.as_ref(), mid.as_ref())
        else {
            previous = current;
            continue;
        };
        boundaries += 1;
        assert!(
            (mid_note.x - current_note.x).abs() <= 2.0
                && (mid_note.y - current_note.y).abs() <= 2.0,
            "frame {frame}: head seam {:?} -> {:?}",
            (mid_note.x, mid_note.y),
            (current_note.x, current_note.y)
        );
        if let (Some(mid_tail), Some(current_tail)) = (mid_note.tail, current_note.tail) {
            assert!(
                (mid_tail.0 - current_tail.0).abs() <= 2.0
                    && (mid_tail.1 - current_tail.1).abs() <= 2.0,
                "frame {frame}: tail seam {mid_tail:?} -> {current_tail:?}"
            );
            let previous_tail = previous_note
                .tail
                .unwrap_or((previous_note.x, previous_note.y));
            let moved = (current_tail.0 - previous_tail.0).hypot(current_tail.1 - previous_tail.1);
            let mid_moved = (mid_tail.0 - previous_tail.0).hypot(mid_tail.1 - previous_tail.1);
            assert!(
                mid_moved <= moved.max(2.0) + 0.5,
                "frame {frame}: tail overshot its step: {previous_tail:?} -> {mid_tail:?} -> {current_tail:?}"
            );
        }
        if mid_note.tail.is_some() && current_note.tail.is_some() {
            assert!(
                (mid_note.body - current_note.body).abs() <= 2.0,
                "frame {frame}: body seam {} -> {}",
                mid_note.body,
                current_note.body
            );
        }
        saw_growth |= current_note.c0 > 0 && current_note.body > 0.0;
        saw_pin |= current_note.c0 == 0;
        saw_retract |= current_note.c0 < 0 && current_note.body > 0.0;
        saw_zero |= current_note.c0 < 0 && current_note.body == 0.0;
        saw_fade |= current_note.body == 0.0 && current_note.opacity < 1.0;
        previous = current;
    }
    assert!(boundaries > note.lol_frames.max(1), "sampled too little");
    assert!(saw_growth, "the hold never exposed a growing body");
    assert!(saw_pin, "the hold never reached the pin");
    assert!(saw_retract, "the hold never retracted");
    assert!(saw_zero, "the hold never collapsed to zero length");
    assert!(saw_fade, "the collapsed hold never faded");
}

/// Optional integration test against real charts: point `RB_CHART_DIR` at the converted corpus.
#[test]
fn real_charts_load_and_finish() {
    let Ok(dir) = std::env::var("RB_CHART_DIR") else {
        eprintln!("RB_CHART_DIR not set: real-chart playback test skipped");
        return;
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("RB_CHART_DIR must be readable")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no JSON charts under {dir}");
    for file in files.into_iter().take(3) {
        let text = std::fs::read_to_string(&file).unwrap();
        let chart = Chart::from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let mut playback = Playback::new(chart, Options::default())
            .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let hash = playback
            .run_to_end()
            .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        assert!(hash.is_some(), "{}: no hash", file.display());
        eprintln!(
            "{}: {} notes, frame {}, hash {:016x}",
            file.file_name().unwrap().to_string_lossy(),
            playback.info().notes,
            playback.frame(),
            hash.unwrap()
        );
    }
}

#[test]
fn collection_record_follows_local_grades_and_switch_boundary_visibility() {
    use rbviewer_core::CollectionRecord;
    let mut play = Playback::from_json(
        FIXTURE,
        Options {
            show_opponent: true,
            gauge_mode: Default::default(),
            ..Options::default()
        },
    )
    .unwrap();
    let mut record = CollectionRecord::default();
    assert!(!record.merge_play(&play));
    play.run_to_end().unwrap();
    assert!(record.merge_play(&play));
    play.restart().unwrap();
    play.set_collection_record(&record, CollectionDisplay::Show);
    play.advance_to(time_at_frame(18)).unwrap();
    let note = play
        .scene()
        .notes
        .into_iter()
        .find(|n| n.index == 0)
        .unwrap();
    assert_eq!(note.collection_head, Some(18));
    let previous: CollectionRecord =
        serde_json::from_str(r#"{"0":[1],"4":[1,4,5,6,1],"6":[6]}"#).unwrap();
    play.set_collection_record(&previous, CollectionDisplay::Show);
    let mut seen = Vec::new();
    for frame in 18..=180 {
        play.advance_to(time_at_frame(frame)).unwrap();
        for n in play.scene().notes {
            if n.index == 0 || !n.local {
                assert!(n.collection_head.is_none());
            }
            if n.index == 4 && !n.collection_points.is_empty() {
                assert_eq!(n.collection_points.len(), 1);
                assert_eq!(Some(n.collection_points[0].0), n.switch_marks[0]);
                seen.push((frame, n.collection_points[0].1));
            }
        }
    }
    let first = *seen.first().unwrap();
    assert_eq!(first.1, 0);
    assert!(seen.len() > 5);
    assert!(seen.iter().all(|(f, age)| f - first.0 == *age));
    let (frame, age) = seen[seen.len() / 2];
    play.advance_to(time_at_frame(frame)).unwrap();
    let switch = play
        .scene()
        .notes
        .into_iter()
        .find(|n| n.index == 4)
        .unwrap();
    assert_eq!(switch.collection_points[0].1, age);
    record.merge(&previous);
    // Merging a later miss still preserves the collected head.
    play.run_to_end().unwrap();
    record.merge_play(&play);
    play.restart().unwrap();
    play.set_collection_record(&record, CollectionDisplay::Show);
    play.advance_to(time_at_frame(18)).unwrap();
    assert!(play
        .scene()
        .notes
        .iter()
        .find(|n| n.index == 0)
        .unwrap()
        .collection_head
        .is_none());
}

#[test]
fn hard_failure_pins_the_failed_age_and_clears_the_normal_clear() {
    // Enough local notes that an unplayed chart drains the 100-point life: each MISS costs 4.5.
    let note = |id: u16, start_ms: i32| rbchart::Note {
        starttime: start_ms,
        flytime: 500,
        id,
        source: -1,
        numreflectnotes: 0,
        reflectnotes: Vec::new(),
        numalsoreflectednotes: 0,
        side: 0,
        istop: 0,
        kind: 0,
        lolength: 0,
        position: 0,
        isset: 0,
        magicnumber: 0,
        param36: 0,
        chainlastid: -1,
        chainnextid: -1,
        chainid: 0,
        chaindeltatime: 0,
    };
    let chart = rbchart::Chart {
        header: rbchart::HEADER_MAGIC,
        format_type: rbchart::FORMAT_VERSION_CURRENT,
        startbpm: 120.0,
        length: 30_000,
        numnotes: 40,
        numbpmchanges: 0,
        numgeneratednotes: 0,
        numsopoints: 0,
        notes: (0..40)
            .map(|i| note(i, 1000 + 400 * i32::from(i)))
            .collect(),
        bpmchanges: Vec::new(),
        sopoints: Vec::new(),
    };
    let mut playback = Playback::new(
        chart,
        Options {
            gauge_mode: rbsim::GaugeMode::Hard,
            ..Options::default()
        },
    )
    .unwrap();
    let end = playback.end_time();
    playback.advance_to(end * 0.5).unwrap();
    let scene = playback.scene();
    let age = scene
        .failed_age
        .expect("the unplayed local life reaches zero");
    assert!(age >= 0);
    assert!(!playback.game_state().unwrap().normal_clear);
    let words = rbviewer_core::hud::HudFrame::capture(&playback, 1).words();
    assert_eq!(words[12], 0);
    assert_eq!(words[21], 0b101001, "hard, unbroken rival, local danger");
    assert!(words[20] > 0);
    playback.advance_to(end).unwrap();
    let later = playback.scene().failed_age.unwrap();
    assert!(later >= age, "the shutter age keeps counting");
}

#[test]
fn dual_hard_play_drains_both_lives_and_ends_on_the_first_zero() {
    let note = |id: u16, side: u8, start_ms: i32| rbchart::Note {
        starttime: start_ms,
        flytime: 500,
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
        magicnumber: 0,
        param36: 0,
        chainlastid: -1,
        chainnextid: -1,
        chainid: 0,
        chaindeltatime: 0,
    };
    let chart = rbchart::Chart {
        header: rbchart::HEADER_MAGIC,
        format_type: rbchart::FORMAT_VERSION_CURRENT,
        startbpm: 120.0,
        length: 30_000,
        numnotes: 80,
        numbpmchanges: 0,
        numgeneratednotes: 0,
        numsopoints: 0,
        notes: (0..80)
            .map(|i| note(i, (i % 2) as u8, 1000 + 250 * i32::from(i)))
            .collect(),
        bpmchanges: Vec::new(),
        sopoints: Vec::new(),
    };
    let mut playback = Playback::new(
        chart,
        Options {
            player_side: 2,
            gauge_mode: rbsim::GaugeMode::Hard,
            ..Options::default()
        },
    )
    .unwrap();
    let end = playback.end_time();
    playback.advance_to(end * 0.5).unwrap();
    let scene = playback.scene();
    assert!(scene.life[0].current < 1000, "bottom life drains");
    assert!(scene.life[1].current < 1000, "top life drains");
    assert!(scene.failed_age.is_some(), "the first zero ends the round");
    assert!(!playback.game_state().unwrap().normal_clear);
}

fn zone_centres(zones: &[SceneJudgeZone], top: bool) -> Vec<(i32, i32)> {
    let mut centres: Vec<_> = zones
        .iter()
        .filter(|zone| zone.top == top)
        .map(|zone| {
            let [x0, x1, y0, y1] = zone.rect;
            ((x0 + x1) / 2, (y0 + y1) / 2)
        })
        .collect();
    centres.sort_unstable();
    centres
}

#[test]
fn the_scene_lists_the_judgement_zones_of_the_local_half() {
    // Product extension: the zones are fixed where the player aims — seven lanes on the local
    // judgement line and the rings on the local auxiliary line — and never move with an object
    // or appear on the opponent half. The rings follow the difficulty (``): a
    // playback starts at BASIC with the two outer rings; HARD adds the centre one.
    let mut playback = Playback::new(chart(), options(Mode::Game, true)).unwrap();
    let zones = playback.scene().judge_zones;
    assert_eq!(zones.len(), 7 + 2, "BASIC: two rings");
    assert_eq!(
        zone_centres(&zones, true),
        [(128, 871), (640, 871)],
        "BASIC has no centre ring"
    );

    playback.set_difficulty(rbchart::Difficulty::Hard);
    let zones = playback.scene().judge_zones;
    assert_eq!(zones.len(), 7 + 3, "HARD: three rings");
    assert!(zones.iter().all(|zone| !zone.upper));
    assert_eq!(
        zone_centres(&zones, false),
        [
            (96, 1098),
            (192, 1098),
            (288, 1098),
            (384, 1098),
            (480, 1098),
            (576, 1098),
            (672, 1098)
        ]
    );
    assert_eq!(
        zone_centres(&zones, true),
        [(128, 871), (384, 871), (640, 871)]
    );
    // Every plain local tap of the fixture arrives on one of them.
    for note in playback
        .runtime()
        .notes()
        .iter()
        .filter(|note| note.is_local() && note.kind == rbchart::Kind::Tap && note.t190 == -1)
    {
        let target = note.target_point().expect("valid chart target");
        assert!(
            zone_centres(&zones, note.top).contains(&target),
            "local tap {} arrives at {target:?}, outside every zone",
            note.index
        );
    }
}

#[test]
fn judge_zones_follow_the_configured_area_in_game_and_autoplay_modes() {
    // One lane zone (x = 384 on the lower line) at each area scale: the tap's half width and
    // the 108 px band plus its half height. AutoPlay judges by itself but shows the same zones.
    let centre_lane = |mode: Mode, percent: u16| {
        let playback = Playback::new(
            chart(),
            Options {
                mode,
                judge_area_percent: percent,
                ..Options::default()
            },
        )
        .unwrap();
        let zones = playback.scene().judge_zones;
        assert_eq!(zones.len(), 7 + 2, "{mode:?} at {percent} % (BASIC rings)");
        zones
            .iter()
            .find(|zone| !zone.top && (zone.rect[0] + zone.rect[1]) / 2 == 384)
            .expect("the centre lane zone")
            .rect
    };
    for mode in [Mode::Game, Mode::Auto] {
        assert_eq!(centre_lane(mode, 50), [319, 449, 941, 1255]);
        assert_eq!(centre_lane(mode, 100), [254, 514, 893, 1303]);
        assert_eq!(centre_lane(mode, 150), [189, 579, 844, 1352]);
    }
    assert!(
        Playback::new(chart(), options(Mode::Preview, true))
            .unwrap()
            .scene()
            .judge_zones
            .is_empty(),
        "Preview judges nothing and shows no zone"
    );
}

#[test]
fn dual_play_has_judgement_zones_on_both_halves() {
    let mut playback = Playback::new(
        chart(),
        Options {
            player_side: 2,
            ..Options::default()
        },
    )
    .unwrap();
    playback.set_difficulty(rbchart::Difficulty::Hard);
    let zones = playback.scene().judge_zones;
    assert_eq!(zones.len(), 2 * (7 + 3));
    // Each half has its seven lanes on its judgement line and three rings on its auxiliary
    // line: (upper, line, ring).
    for (upper, line, ring) in [(true, 204, 431), (false, 1098, 871)] {
        let half: Vec<_> = zones
            .iter()
            .filter(|zone| zone.upper == upper)
            .copied()
            .collect();
        let lanes = zone_centres(&half, false);
        let rings = zone_centres(&half, true);
        assert_eq!(lanes.len(), 7);
        assert_eq!(rings.len(), 3);
        assert!(lanes.iter().all(|&(_, y)| y == line));
        assert!(rings.iter().all(|&(_, y)| y == ring));
        assert_eq!(
            rings,
            [(128, ring), (384, ring), (640, ring)],
            "the upper half is not mirrored horizontally"
        );
    }
}

#[test]
fn the_scene_lists_the_outlines_of_longs_and_slides() {
    // Product extension: next to the zones the scene carries the rectangles long notes and
    // slides are judged in — a long note on every lane and on every ring of the zones, plus
    // the five slide shapes — on the same halves, with the same difficulty rings.
    use rbchart::Difficulty;
    let outlines = |player_side: u8, difficulty: Difficulty, percent: u16| {
        let mut playback = Playback::new(
            chart(),
            Options {
                player_side,
                judge_area_percent: percent,
                ..Options::default()
            },
        )
        .unwrap();
        playback.set_difficulty(difficulty);
        playback.scene().judge_outlines
    };
    let basic = outlines(0, Difficulty::Basic, 100);
    assert_eq!(
        basic.len(),
        7 + 2 + 5,
        "BASIC: seven lanes, two rings, five slides"
    );
    assert!(basic
        .iter()
        .all(|outline| !outline.long || outline.rect[1] - outline.rect[0] == 288));
    let hard = outlines(0, Difficulty::Hard, 100);
    assert_eq!(
        hard.len(),
        7 + 3 + 5,
        "HARD adds the centre ring's long note"
    );
    assert_eq!(hard.iter().filter(|outline| outline.long).count(), 7 + 3);
    // The centre lane's long note: 144 px either side, 108 + 108 above and below the line.
    assert!(hard
        .iter()
        .any(|outline| outline.long && outline.rect == [240, 528, 882, 1314]));
    // The five slides, narrow ones on the outer lanes' far side, sorted by left edge.
    let mut slides: Vec<_> = hard
        .iter()
        .filter(|outline| !outline.long)
        .map(|outline| outline.rect)
        .collect();
    slides.sort_unstable();
    assert_eq!(
        slides,
        [
            [8, 248, 893, 1303],
            [12, 372, 893, 1303],
            [264, 504, 893, 1303],
            [396, 756, 893, 1303],
            [520, 760, 893, 1303]
        ]
    );
    assert_eq!(outlines(2, Difficulty::Hard, 100).len(), 2 * (7 + 3 + 5));
    assert!(
        outlines(0, Difficulty::Hard, 150)
            .iter()
            .any(|outline| outline.long && outline.rect == [168, 600, 828, 1368]),
        "the outlines take the area scale"
    );
    for mode in [Mode::Game, Mode::Auto] {
        let playback = Playback::new(chart(), options(mode, true)).unwrap();
        assert_eq!(playback.scene().judge_outlines.len(), 7 + 2 + 5, "{mode:?}");
    }
    assert!(
        Playback::new(chart(), options(Mode::Preview, true))
            .unwrap()
            .scene()
            .judge_outlines
            .is_empty(),
        "Preview judges nothing and shows no outline"
    );
}
