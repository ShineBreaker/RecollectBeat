use super::*;

#[test]
fn mode_parse_round_trip() {
    assert_eq!(Mode::parse("game"), Some(Mode::Game));
    assert_eq!(Mode::parse("auto"), Some(Mode::Auto));
    assert_eq!(Mode::parse("preview"), Some(Mode::Preview));
    assert_eq!(Mode::parse("replay"), None);
    assert_eq!(Mode::Game.as_str(), "game");
    assert_eq!(Mode::Auto.as_str(), "auto");
}

#[test]
fn vertical_fall_reaches_the_fixed_target_line() {
    let chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let mut options = Options {
        mode: Mode::Preview,
        fall_mode: FallMode::Vertical,
        ..Options::default()
    };
    assert_eq!(Options::default().fall_mode, FallMode::Arcade);
    let mut playback = Playback::new(chart.clone(), options).unwrap();
    let (arrival, target, judge_line) = {
        let note = playback.runtime().note(0);
        (
            note.arrival(),
            note.target_point().unwrap(),
            note.geo.judge_line(note.route_side),
        )
    };
    playback.advance_to(time_at_frame(arrival)).unwrap();
    let at_arrival = playback
        .scene()
        .notes
        .into_iter()
        .find(|visible| visible.index == 0)
        .expect("preview note remains visible at arrival");
    assert_eq!(at_arrival.x, target.0 as f32);
    assert_eq!(at_arrival.y, judge_line as f32);
    assert_eq!(at_arrival.target_x, target.0);

    let (start, entry_y, waiting_target_x) = {
        let note = playback.runtime().note(0);
        (
            note.start_frames,
            note.entry.1,
            note.target_point().unwrap().0,
        )
    };
    playback.advance_to(time_at_frame(start + 1)).unwrap();
    let waiting = playback
        .scene()
        .notes
        .into_iter()
        .find(|note| note.index == 0)
        .unwrap();
    assert!(waiting.waiting);
    assert_eq!(waiting.y, entry_y as f32);
    assert_eq!(waiting.x, waiting_target_x as f32);
    let (arrival, bpm, target_y) = {
        let note = playback.runtime().note(0);
        (
            note.arrival(),
            playback.runtime().bpm_at(note.arrival()),
            note.geo.judge_line(note.route_side) as f32,
        )
    };
    let release = start + rbsim::runtime::source_entry_steps(start, bpm).ceil() as i32;
    playback.advance_to(time_at_frame(release + 1)).unwrap();
    let moving_y = playback
        .scene()
        .notes
        .into_iter()
        .find(|note| note.index == 0)
        .unwrap()
        .y;
    assert!(release + 2 < arrival);
    assert!(moving_y > entry_y as f32 && moving_y < target_y);
    playback.advance_to(time_at_frame(release + 2)).unwrap();
    let next_y = playback
        .scene()
        .notes
        .into_iter()
        .find(|note| note.index == 0)
        .unwrap()
        .y;
    assert!(next_y > moving_y && next_y < target_y);

    let mut top_playback = Playback::new(chart.clone(), options).unwrap();
    let top = top_playback.runtime().note(5);
    let top_arrival = top.arrival();
    let top_target = top.target_point().unwrap();
    top_playback.advance_to(time_at_frame(top_arrival)).unwrap();
    let top_scene = top_playback
        .scene()
        .notes
        .into_iter()
        .find(|visible| visible.index == 5)
        .expect("top preview note remains visible at arrival");
    assert_eq!(top_scene.x, top_target.0 as f32);
    assert_eq!(top_scene.y, top_target.1 as f32);

    let mut zero_chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    zero_chart.notes[0].flytime = 0;
    let mut zero = Playback::new(zero_chart, options).unwrap();
    let note = zero.runtime().note(0);
    let target = note.target_point().unwrap();
    zero.advance_to(time_at_frame(note.arrival())).unwrap();
    let zero_scene = zero
        .scene()
        .notes
        .into_iter()
        .find(|visible| visible.index == 0)
        .unwrap();
    assert_eq!(
        (zero_scene.x, zero_scene.y),
        (target.0 as f32, target.1 as f32)
    );
    assert!(zero_scene.x.is_finite() && zero_scene.y.is_finite());

    let mut switch_playback = Playback::new(chart.clone(), options).unwrap();
    let switch = switch_playback.runtime().note(4);
    let switch_time = time_at_frame(switch.arrival() + 1);
    let target_x = switch.target_point().unwrap().0 as f32;
    switch_playback.advance_to(switch_time).unwrap();
    let switch_scene = switch_playback
        .scene()
        .notes
        .into_iter()
        .find(|visible| visible.index == 4)
        .expect("switch-long preview remains visible");
    assert_eq!(switch_scene.x, target_x);
    assert!(!switch_scene.switch_chain.is_empty());
    assert!(switch_scene
        .switch_chain
        .iter()
        .all(|point| point.0 == target_x));

    let mut game = Playback::new(
        Chart::from_json(include_str!(
            "../../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap(),
        Options {
            mode: Mode::Auto,
            fall_mode: FallMode::Vertical,
            ..Options::default()
        },
    )
    .unwrap();
    game.run_to_end().unwrap();
    let score_before = game.game_state().unwrap().score[0];
    let events_before = game.judgement_events().len();
    let frame_before = game.frame();
    game.set_fall_mode(FallMode::Arcade).unwrap();
    assert_eq!(game.frame(), frame_before);
    assert_eq!(game.game_state().unwrap().score[0], score_before);
    assert_eq!(game.judgement_events().len(), events_before);

    options.fall_mode = FallMode::Arcade;
    assert_eq!(options.snapshot().fall_mode, "arcade");
}

#[test]
fn preplay_mods_persist_into_restarts_and_scale_rival_notes() {
    let chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let mut playback = Playback::new(chart, Options::default()).unwrap();
    playback.set_opponent_opacity_percent(40);
    playback.set_opponent_level(3).unwrap();
    playback.set_infinite_just_reflec(true).unwrap();
    playback.set_opponent_just_reflec(false);
    assert_eq!(playback.opponent_opacity_percent(), 40);
    assert_eq!(playback.opponent_level(), 3);
    assert!(playback.infinite_just_reflec());
    assert!(!playback.opponent_just_reflec());

    let rival_start = playback
        .runtime()
        .notes()
        .iter()
        .find(|note| !note.is_local())
        .map(|note| note.start_frames)
        .expect("synthetic fixture includes rival-side notes");
    playback.advance_to(time_at_frame(rival_start + 1)).unwrap();
    let rival = playback
        .scene()
        .notes
        .into_iter()
        .find(|note| !note.local)
        .expect("visible rival note is present");
    assert_eq!(rival.opacity(), 0.4);

    playback.restart().unwrap();
    assert_eq!(playback.opponent_level(), 3);
    assert!(playback.infinite_just_reflec());
    assert!(!playback.opponent_just_reflec());
}

#[test]
fn run_report_json_uses_the_same_playback_log_and_state() {
    let chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let mut playback = Playback::new(
        chart,
        Options {
            mode: Mode::Auto,
            ..Options::default()
        },
    )
    .unwrap();
    playback.run_to_end().unwrap();
    let report = playback
        .run_report_json(0)
        .unwrap()
        .expect("game playback has a report");
    let report: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(report["schemaVersion"], 2);
    assert_eq!(report["autoplay"], true);
    assert!(report["chartHash"].as_str().unwrap().starts_with("fnv1a:"));
    assert_eq!(report["counters"]["miss"], 0);
    assert!(report["timing"].is_null());
    assert!(report["lossBySection"].as_array().unwrap().is_empty());
    assert!(report["rankGap"].is_null());
    assert!(playback.run_report_json(2).is_err());
    assert!(playback.run_report_json(1).unwrap().is_some());
}

#[test]
fn options_validation_has_one_authoritative_rule() {
    assert!(Options::default().validate().is_ok());
    assert!(
        Options {
            player_side: 2,
            ..Options::default()
        }
        .validate()
        .is_ok(),
        "dual-play sentinel validates"
    );
    assert_eq!(
        Options {
            player_side: 3,
            ..Options::default()
        }
        .validate(),
        Err("player_side must be 0, 1 or 2 (dual)".to_owned())
    );
    assert_eq!(
        Options {
            hi_speed: 0.5,
            ..Options::default()
        }
        .validate(),
        Err("hi_speed must be in 1.0..=3.0".to_owned())
    );
}

#[test]
fn top_and_ordinary_heads_face_their_arcade_directions() {
    let chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    for side in [0, 1] {
        let runtime = Runtime::build(&chart, DEFAULT_SEED, side).unwrap();
        for &index in &[0, 1, 5, 16] {
            let note = runtime.note(index);
            let bpm = runtime.bpm_at(note.arrival());
            let visual = NoteVisual::new(note, bpm).unwrap();
            let mut actor = Actor::spawn(note, note.start_frames).unwrap();
            actor.waiting = false;
            for frame in note.start_frames + 1..note.arrival() {
                actor.advance(frame, bpm).unwrap();
                let head = scene_render::scene_note(scene_render::SceneNoteInput {
                    actor: &actor,
                    visual: &visual,
                    note,
                    motion: &MotionHistory::default(),
                    frame,
                    point_events: Some(&[]),
                    step_fraction: 0.0,
                    opponent_alpha: 1.0,
                    mods: rbsim::Mods::default(),
                });
                let (vx, vy) = actor.velocity();
                let expected = if note.top {
                    vx.atan2(vy)
                } else if note.is_local() {
                    0.0
                } else {
                    std::f32::consts::PI
                };
                assert!(
                    (head.body_angle - expected).abs() < 1e-6,
                    "note {index}, side {side}, frame {frame}"
                );
            }
        }
    }
}

#[test]
fn preview_switch_head_alternates_at_scheduled_points() {
    let chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let mut playback = Playback::new(
        chart,
        Options {
            mode: Mode::Preview,
            ..Options::default()
        },
    )
    .unwrap();
    let note = playback.runtime().note(4);
    let arrival = note.arrival();
    let steps = [
        (arrival - 1, true, None),
        (arrival, true, Some(0)),
        (arrival + note.switch_points[0], false, Some(0)),
        (arrival + note.switch_points[0] + 1, false, Some(1)),
        (arrival + note.switch_points[1], true, Some(0)),
    ];
    for (frame, on, age) in steps {
        playback.advance_to(time_at_frame(frame)).unwrap();
        let scene = playback.scene();
        let note = scene.notes.iter().find(|n| n.index == 4).unwrap();
        assert_eq!(
            (note.switch_on, note.light_age, note.switch_on_age),
            (on, age, age)
        );
    }
}

#[test]
fn reflected_top_hold_grows_after_its_first_step_and_locks_its_tail() {
    let Some(dir) = std::env::var_os("RB_FIXTURE_DIR") else {
        return;
    };
    let path = std::path::Path::new(&dir).join("5z01_chirno_h.json");
    let chart = Chart::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let runtime = Runtime::build(&chart, 0x6b04_61d1, 1).unwrap();
    let note = runtime.note(509);
    let visual = NoteVisual::new(note, runtime.bpm_at(note.arrival())).unwrap();
    let mut actor = Actor::spawn(note, 3344).unwrap();
    actor.waiting = false;
    let mut motion = MotionHistory::default();
    //, run1a is uncapped. Match by remaining steps, including the
    // transition that saves the full integer head-to-tail displacement.
    let mut samples = [
        (151, (668.0, 208.0), None),
        (150, (665.0, 213.0), Some((668.0, 208.0))),
        (149, (661.0, 217.0), Some((668.0, 209.0))),
        (131, (597.0, 296.0), Some((668.0, 209.0))),
        (130, (593.0, 301.0), Some((664.0, 214.0))),
    ]
    .into_iter()
    .peekable();
    for frame in 3345..=3366 {
        actor
            .advance(frame, runtime.bpm_at(note.arrival()))
            .unwrap();
        motion
            .record(frame, std::slice::from_ref(&actor), &runtime)
            .unwrap();
        if let Some((c0, head, tail)) = samples.next_if(|row| row.0 == actor.c0) {
            let actual = scene_render::scene_note(scene_render::SceneNoteInput {
                actor: &actor,
                visual: &visual,
                note,
                motion: &motion,
                frame,
                point_events: Some(&[]),
                step_fraction: 0.0,
                opponent_alpha: 1.0,
                mods: rbsim::Mods::default(),
            });
            assert_eq!(
                ((actual.x, actual.y), actual.tail_pos),
                (head, tail),
                "c0={c0}"
            );
        }
    }
    assert!(samples.next().is_none());
}

#[test]
fn source_hold_flight_matches_the_run4_head_and_tail() {
    let Some(dir) = std::env::var_os("RB_FIXTURE_DIR") else {
        return;
    };
    let path = std::path::Path::new(&dir).join("2l01_zankokunatenshi_b.json");
    let chart = Chart::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let runtime = Runtime::build(&chart, 0x6b04_d9dc, 0).unwrap();
    let note = runtime.note(110);
    let visual = NoteVisual::new(note, runtime.bpm_at(note.arrival())).unwrap();
    let mut actor = Actor::spawn(note, note.start_frames).unwrap();
    let mut motion = MotionHistory::default();
    //,. The stable 60 Hz run captures the growing tail,
    // the first frame at full length and the last moving step before the pin.
    let mut samples = [
        (3049, 283, 276),
        (3050, 291, 276),
        (3070, 436, 277),
        (3100, 654, 277),
        (3101, 662, 285),
        (3123, 822, 445),
        (3160, 1091, 714),
        (3161, 1098, 721),
        (3162, 1098, 735),
        (3178, 1098, 843),
        (3215, 1098, 1092),
    ]
    .into_iter()
    .peekable();
    for frame in note.start_frames..=note.arrival() + note.body_frames() {
        if frame > note.start_frames {
            actor
                .advance(frame, runtime.bpm_at(note.arrival()))
                .unwrap();
        }
        motion
            .record(frame, std::slice::from_ref(&actor), &runtime)
            .unwrap();
        if let Some((_, y, tail_y)) = samples.next_if(|row| row.0 == frame) {
            let head = scene_render::scene_note(scene_render::SceneNoteInput {
                actor: &actor,
                visual: &visual,
                note,
                motion: &motion,
                frame,
                point_events: Some(&[]),
                step_fraction: 0.0,
                opponent_alpha: 1.0,
                mods: rbsim::Mods::default(),
            });
            assert_eq!(
                (head.y, head.tail_pos),
                (y as f32, Some((192.0, tail_y as f32))),
                "frame {frame}"
            );
        }
    }
    assert!(samples.next().is_none());
}

#[test]
fn pinned_reflected_hold_matches_the_arcade_actor_snapshot() {
    let Some(dir) = std::env::var_os("RB_CHART_DIR") else {
        return;
    };
    let file = std::path::Path::new(&dir).join("2l01_zankokunatenshi_h.json");
    let chart = Chart::from_json(&std::fs::read_to_string(file).unwrap()).unwrap();
    let runtime = Runtime::build(&chart, 0x6b04_3ba5, 1).unwrap();
    // Replay this actor's measured spawn frame. The opponent policy in a
    // fresh game can judge its parent on a different step, changing its route.
    let note = runtime.note(33);
    let mut actor = Actor::spawn(note, 682).unwrap();
    actor.waiting = false;
    let visual = NoteVisual::new(note, runtime.bpm_at(note.arrival())).unwrap();
    let mut motion = MotionHistory::default();
    motion
        .record(682, std::slice::from_ref(&actor), &runtime)
        .unwrap();
    for frame in 683..=920 {
        actor
            .advance(frame, runtime.bpm_at(note.arrival()))
            .unwrap();
        motion
            .record(frame, std::slice::from_ref(&actor), &runtime)
            .unwrap();
        if actor.c0 == 0 {
            let head = scene_render::scene_note(scene_render::SceneNoteInput {
                actor: &actor,
                visual: &visual,
                note,
                motion: &motion,
                frame,
                point_events: Some(&[]),
                step_fraction: 0.0,
                opponent_alpha: 1.0,
                mods: rbsim::Mods::default(),
            });
            assert_eq!(head.tail_pos, Some((87.0, 735.0)));
        }
    }
    // The non-atomic snap has c0=-56 but shrinking-state age 55 and
    // remaining=45. Compare the pose at that state age.
    let head = scene_render::scene_note(scene_render::SceneNoteInput {
        actor: &actor,
        visual: &visual,
        note,
        motion: &motion,
        frame: 920,
        point_events: Some(&[]),
        step_fraction: 0.0,
        opponent_alpha: 1.0,
        mods: rbsim::Mods::default(),
    });
    assert_eq!((head.c0, head.x, head.y), (-55, 192.0, 1098.0));
    assert_eq!(head.body_window_steps, 73.0);
    assert_eq!(head.tail_pos, Some((146.0, 937.0)));
    // actor+0x110 is -0.283220887 radians. The integer chord is only 0.27830.
    assert!((head.body_angle - 0.283_220_9).abs() < 1e-6);
    assert!((head.tail_angle - 46.0_f32.atan2(161.0)).abs() < 1e-6);
}

#[test]
fn hold_growth_uses_the_rebuilt_route_speed_and_reflections_start_empty() {
    let chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let mut playback = Playback::new(
        chart,
        Options {
            mode: Mode::Auto,
            show_opponent: true,
            ..Options::default()
        },
    )
    .unwrap();
    playback.advance_to(time_at_frame(38)).unwrap();
    let reflected = playback
        .scene()
        .notes
        .into_iter()
        .find(|note| note.index == 1)
        .expect("source note should have spawned its reflection");
    assert_eq!(reflected.source, 0);
    assert!(reflected.body_visible_px <= f32::EPSILON);
    playback.advance_to(time_at_frame(65)).unwrap();
    let scene = playback.scene();
    let hold = scene.notes.iter().find(|note| note.index == 2).unwrap();
    assert_eq!(hold.body_steps, 36);
    assert!(hold.body_window_steps > 0.0 && hold.body_window_steps < 4.0);
    assert!(hold.body_visible_px > 0.0 && hold.body_visible_px <= 381.0);
}

#[test]
fn gauge_mode_is_a_play_option_and_misses_drive_the_hard_life() {
    let chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let mut standard = Playback::new(chart.clone(), Options::default()).unwrap();
    let mut hard = Playback::new(
        chart.clone(),
        Options {
            gauge_mode: rbsim::GaugeMode::Hard,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(standard.scene().gauge_mode, rbsim::GaugeMode::Standard);
    assert_eq!(hard.scene().gauge_mode, rbsim::GaugeMode::Hard);
    standard.advance_to(time_at_frame(400)).unwrap();
    hard.advance_to(time_at_frame(400)).unwrap();
    let standard_scene = standard.scene();
    let hard_scene = hard.scene();
    assert!(
        hard_scene.life[0].current < hard_scene.life[0].max,
        "unplayed local notes cost HP"
    );
    assert_eq!(
        standard_scene.life, hard_scene.life,
        "HP is tracked for every gauge rule like the arcade"
    );
    let mut auto = Playback::new(
        chart,
        Options {
            mode: Mode::Auto,
            gauge_mode: rbsim::GaugeMode::Hard,
            ..Options::default()
        },
    )
    .unwrap();
    auto.advance_to(time_at_frame(400)).unwrap();
    assert_eq!(auto.scene().life[0], rbsim::Life::default());
}

#[test]
fn timing_summary_counts_on_time_local_hit_and_resets_on_restart_and_backward_seek() {
    let chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let mut playback = Playback::new(chart, Options::default()).unwrap();
    let note_index = playback
        .runtime()
        .notes()
        .iter()
        .position(|note| note.is_local() && !note.is_long() && note.source_index().is_none())
        .expect("a local tap object");
    let note = playback.runtime().note(note_index);
    let (x, y) = note.target_point().unwrap();
    let arrival = note.arrival();
    let tap = |tracker: &mut PointerTracker| {
        tracker.push(PointerEvent {
            pointer: 1,
            action: PointerAction::Down,
            x,
            y,
            time_s: time_at_frame(arrival),
        });
        tracker.push(PointerEvent {
            pointer: 1,
            action: PointerAction::Up,
            x,
            y,
            time_s: time_at_frame(arrival + 1),
        });
    };
    let mut input = PointerTracker::new();
    tap(&mut input);
    playback
        .advance_to_with_input(time_at_frame(arrival + 2), Some(&mut input))
        .unwrap();
    let state = playback.game_state().unwrap();
    assert_eq!(state.timing.samples, 1);
    assert_eq!(state.timing.last_ms, Some(0.0));
    assert_eq!(state.timing.on_time, 1);
    assert_eq!(state.timing.early, 0);
    assert_eq!(state.timing.late, 0);

    playback.restart().unwrap();
    assert_eq!(playback.timing_summary().samples, 0);
    assert_eq!(playback.timing_summary().last_ms, None);

    let mut input = PointerTracker::new();
    tap(&mut input);
    playback
        .advance_to_with_input(time_at_frame(arrival + 2), Some(&mut input))
        .unwrap();
    assert_eq!(playback.timing_summary().samples, 1);
    playback.advance_to(time_at_frame(arrival - 1)).unwrap();
    assert_eq!(playback.timing_summary().samples, 0);
    assert_eq!(playback.timing_summary().last_ms, None);

    assert_eq!(
        playback.calibration_status(false, false),
        CalibrationStatus::NoAudio
    );
    assert_eq!(
        playback.calibration_status(true, false),
        CalibrationStatus::Insufficient
    );
    assert_eq!(
        playback.calibration_status(true, true),
        CalibrationStatus::MixedOffset
    );
}

#[test]
fn reusing_scene_buffers_preserves_fresh_snapshot_values_across_seek_and_play() {
    let chart = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let options = Options {
        mode: Mode::Auto,
        ..Options::default()
    };
    let mut reused = Playback::new(chart.clone(), options).unwrap();
    let mut fresh = Playback::new(chart, options).unwrap();
    let mut previous = None;
    let mut previous_note_count = 0;
    let mut previous_spare_count = 0;

    for time in [-4.0, -0.1, 0.5, 1.2, 3.0, 2.0, 8.0, 1.0] {
        reused.advance_to(time).unwrap();
        fresh.advance_to(time).unwrap();
        let expected = fresh.scene_with_caption_rows(crate::scene::CaptionRows::Merged);
        let actual = reused
            .scene_with_caption_rows_reusing_spares(crate::scene::CaptionRows::Merged, previous);
        assert_eq!(actual, expected, "snapshot differs at {time}s");
        if actual.notes.len() < previous_note_count {
            assert_eq!(
                actual.notes.len() + reused.scene_spares.len(),
                previous_note_count + previous_spare_count,
                "shrink discarded a reusable SceneNote at {time}s"
            );
        }
        previous_note_count = actual.notes.len();
        previous_spare_count = reused.scene_spares.len();
        previous = Some(actual);
    }
}

fn mod_note(start_ms: i32, fly_ms: i32, kind: u8, lolength: u16) -> rbchart::Note {
    rbchart::Note {
        starttime: start_ms,
        flytime: fly_ms,
        id: 0,
        source: -1,
        numreflectnotes: 0,
        reflectnotes: Vec::new(),
        numalsoreflectednotes: 0,
        side: 0,
        istop: 0,
        kind,
        lolength,
        position: 0,
        isset: 0,
        magicnumber: 0,
        param36: 0,
        chainlastid: -1,
        chainnextid: -1,
        chainid: 0,
        chaindeltatime: 0,
    }
}

fn mod_chart(notes: Vec<rbchart::Note>) -> Chart {
    Chart {
        header: rbchart::HEADER_MAGIC,
        format_type: rbchart::FORMAT_VERSION_CURRENT,
        startbpm: 120.0,
        length: 30_000,
        numnotes: notes.len() as u32,
        numbpmchanges: 0,
        numgeneratednotes: 0,
        numsopoints: 0,
        notes,
        bpmchanges: Vec::new(),
        sopoints: Vec::new(),
    }
}

fn mod_single_tap() -> Chart {
    mod_chart(vec![mod_note(1000, 1000, 0, 0)])
}

fn press_mod_tap_at_c0(playback: &mut Playback, c0: i32) {
    let arrival = playback.runtime().note(0).arrival();
    let frame = arrival - c0 + 1;
    playback.advance_to(time_at_frame(frame - 1)).unwrap();
    let note = playback
        .scene()
        .notes
        .into_iter()
        .find(|note| note.index == 0)
        .expect("tap visible before press");
    let (x, y) = (note.x.round() as i32, note.y.round() as i32);
    let mut tracker = PointerTracker::new();
    tracker.push(PointerEvent {
        pointer: 1,
        action: PointerAction::Down,
        x,
        y,
        time_s: time_at_frame(frame),
    });
    tracker.push(PointerEvent {
        pointer: 1,
        action: PointerAction::Up,
        x,
        y,
        time_s: time_at_frame(frame + 2),
    });
    playback
        .advance_to_with_input(time_at_frame(frame + 3), Some(&mut tracker))
        .unwrap();
}

fn report_value(playback: &Playback) -> serde_json::Value {
    serde_json::from_str(&playback.run_report_json(0).unwrap().unwrap()).unwrap()
}

#[test]
fn sudden_death_fails_local_misses_and_clears_normal_clear() {
    let mods = rbsim::Mods {
        sudden_death: true,
        ..Default::default()
    };
    let mut failed = Playback::new(
        mod_single_tap(),
        Options {
            mods,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(failed.options().gauge_mode, rbsim::GaugeMode::Standard);
    failed.run_to_end().unwrap();
    let state = failed.game_state().unwrap();
    assert_eq!(state.mod_failure, Some(rbsim::ModFailure::SuddenDeath));
    assert!(!state.normal_clear);
    assert_eq!(failed.mod_failure(), Some(rbsim::ModFailure::SuddenDeath));
    assert!(failed.failed_age().is_some());
    assert!(failed.scene().failed_age.is_some());
    let report = report_value(&failed);
    assert_eq!(report["unranked"], false);
    assert_eq!(report["failureReason"], "sudden_death");
    assert_eq!(
        report["mods"]["enabled"],
        serde_json::json!(["sudden_death"])
    );

    let mut clean = Playback::new(
        mod_single_tap(),
        Options {
            mods,
            ..Options::default()
        },
    )
    .unwrap();
    press_mod_tap_at_c0(&mut clean, 1);
    clean.run_to_end().unwrap();
    assert_eq!(clean.mod_failure(), None);
    assert_eq!(clean.failed_age(), None);
    assert!(clean.game_state().unwrap().normal_clear);
}

#[test]
fn perfect_fails_on_non_maximum_grades_but_accepts_keeps_and_autoplay() {
    let mods = rbsim::Mods {
        perfect: true,
        ..Default::default()
    };
    for c0 in [4, 8] {
        let mut playback = Playback::new(
            mod_single_tap(),
            Options {
                mods,
                ..Options::default()
            },
        )
        .unwrap();
        press_mod_tap_at_c0(&mut playback, c0);
        playback.run_to_end().unwrap();
        assert_eq!(playback.mod_failure(), Some(rbsim::ModFailure::Perfect));
        assert!(playback.failed_age().is_some());
        let state = playback.game_state().unwrap();
        assert_eq!(state.mod_failure, Some(rbsim::ModFailure::Perfect));
        assert!(!state.normal_clear);
        let report = report_value(&playback);
        assert_eq!(report["failureReason"], "perfect");
        assert_eq!(report["unranked"], false);
    }

    let mut miss = Playback::new(
        mod_single_tap(),
        Options {
            mods,
            ..Options::default()
        },
    )
    .unwrap();
    miss.run_to_end().unwrap();
    assert_eq!(miss.mod_failure(), Some(rbsim::ModFailure::Perfect));
    assert!(miss.failed_age().is_some());
    assert!(!miss.game_state().unwrap().normal_clear);

    let mut held = Playback::new(
        mod_chart(vec![mod_note(1000, 1000, 1, 1000)]),
        Options {
            mods,
            ..Options::default()
        },
    )
    .unwrap();
    let arrival = held.runtime().note(0).arrival();
    let (tx, ty) = held.runtime().note(0).target_point().unwrap();
    let mut tracker = PointerTracker::new();
    tracker.push(PointerEvent {
        pointer: 1,
        action: PointerAction::Down,
        x: tx,
        y: ty,
        time_s: time_at_frame(arrival),
    });
    let end = held.end_time();
    held.advance_to_with_input(end, Some(&mut tracker)).unwrap();
    let tick_keeps = held
        .judgement_events()
        .iter()
        .filter(|event| event.kind == rbsim::EventKind::TickKeep)
        .count();
    let tail_keeps = held
        .judgement_events()
        .iter()
        .filter(|event| event.kind == rbsim::EventKind::TailKeep)
        .count();
    assert_eq!(tick_keeps, 4);
    assert_eq!(tail_keeps, 1);
    assert_eq!(held.mod_failure(), None);
    assert_eq!(held.failed_age(), None);
    assert!(held
        .judgement_events()
        .iter()
        .filter(|event| matches!(
            event.kind,
            rbsim::EventKind::TickKeep | rbsim::EventKind::TailKeep
        ))
        .all(|event| event.grade == rbsim::Grade::Keep));

    let synthetic = Chart::from_json(include_str!(
        "../../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let mut autoplay = Playback::new(
        synthetic,
        Options {
            mode: Mode::Auto,
            mods,
            ..Options::default()
        },
    )
    .unwrap();
    autoplay.run_to_end().unwrap();
    assert_eq!(autoplay.mod_failure(), None);
    assert_eq!(autoplay.failed_age(), None);
    let state = autoplay.game_state().unwrap();
    assert_eq!(state.mod_failure, None);
    assert!(state.normal_clear);
    let report = report_value(&autoplay);
    assert!(report.get("failureReason").is_none());
}

#[test]
fn autoplay_and_mods_normalize_into_options_and_reports() {
    let auto = Options {
        mode: Mode::Auto,
        ..Options::default()
    };
    assert!(auto.normalized().mods.autoplay);
    assert!(auto.validate().is_ok());

    let game_autoplay = Options {
        mods: rbsim::Mods {
            autoplay: true,
            ..Default::default()
        },
        ..Options::default()
    };
    assert_eq!(game_autoplay.normalized().mode, Mode::Auto);
    assert!(game_autoplay.validate().is_ok());

    let auto_relax = Options {
        mode: Mode::Auto,
        mods: rbsim::Mods {
            relax: true,
            ..Default::default()
        },
        ..Options::default()
    };
    assert!(auto_relax.normalized().mods.autoplay);
    assert_eq!(
        auto_relax.validate(),
        Err("autoplay and relax conflict".to_owned())
    );
    let game_relax = Options {
        mods: rbsim::Mods {
            autoplay: true,
            relax: true,
            ..Default::default()
        },
        ..Options::default()
    };
    assert_eq!(
        game_relax.validate(),
        Err("autoplay and relax conflict".to_owned())
    );
    let preview = Options {
        mode: Mode::Preview,
        mods: rbsim::Mods {
            autoplay: true,
            ..Default::default()
        },
        ..Options::default()
    };
    assert_eq!(preview.normalized().mode, Mode::Preview);
    assert!(preview.validate().is_ok());

    let snapshot = Options {
        mods: rbsim::Mods {
            easy: true,
            rate: Some(rbsim::RateConfig::half_time(0.75)),
            ..Default::default()
        },
        ..Options::default()
    }
    .snapshot();
    assert_eq!(
        snapshot.mods.enabled,
        vec!["easy".to_owned(), "half_time".to_owned()]
    );
    assert_eq!(
        snapshot.mods.rate,
        Some(rbsim::RateSnapshot {
            kind: rbsim::RateKind::HalfTime,
            rate: Some(0.75),
            initial: Some(0.75),
            final_rate: Some(0.75),
            pitch: Some(rbsim::PitchMode::Preserve),
        })
    );

    let mut playback = Playback::new(
        mod_single_tap(),
        Options {
            mods: rbsim::Mods {
                autoplay: true,
                ..Default::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(playback.mode(), Mode::Auto);
    assert!(playback.options().mods.autoplay);
    playback.run_to_end().unwrap();
    assert_eq!(playback.mod_failure(), None);
    assert_eq!(report_value(&playback)["unranked"], true);
}

#[test]
fn straight_fall_and_infinite_just_reflec_track_through_playback() {
    let mut playback = Playback::new(
        mod_single_tap(),
        Options {
            mods: rbsim::Mods {
                infinite_just_reflec: true,
                ..Default::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    assert!(playback.infinite_just_reflec());
    assert!(playback.options().mods.infinite_just_reflec);
    playback.set_infinite_just_reflec(false).unwrap();
    assert!(!playback.infinite_just_reflec());
    assert!(!playback.options().mods.infinite_just_reflec);
    playback.set_fall_mode(FallMode::Vertical).unwrap();
    assert!(playback.options().mods.straight_fall);
    assert_eq!(playback.options().fall_mode, FallMode::Vertical);
    playback.set_fall_mode(FallMode::Arcade).unwrap();
    assert!(!playback.options().mods.straight_fall);
    let options = Options {
        fall_mode: FallMode::Vertical,
        ..Options::default()
    };
    let mut rebuilt = Playback::new(mod_single_tap(), options).unwrap();
    assert!(rebuilt.options().mods.straight_fall);
    assert_eq!(rebuilt.options().fall_mode, FallMode::Vertical);
    rebuilt.rebuild(Options::default()).unwrap();
    assert!(!rebuilt.options().mods.straight_fall);
    assert_eq!(rebuilt.options().fall_mode, FallMode::Arcade);
}

#[test]
fn run_report_exposes_the_mod_score_multiplier_for_local_only() {
    let mut playback = Playback::new(
        mod_single_tap(),
        Options {
            mods: rbsim::Mods {
                hidden: true,
                ..Default::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    playback.run_to_end().unwrap();
    let report = report_value(&playback);
    assert_eq!(report["unranked"], false);
    assert!((report["scoreMultiplier"].as_f64().unwrap() - 1.04).abs() < 1e-12);
    let rival: serde_json::Value =
        serde_json::from_str(&playback.run_report_json(1).unwrap().unwrap()).unwrap();
    assert_eq!(rival["scoreMultiplier"], 1.0);
}
