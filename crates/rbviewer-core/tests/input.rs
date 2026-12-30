//! Pointer input through the playback cursor: timing semantics, determinism and frame-rate
//! independence (contract F17) on a synthetic two-note chart. No real data is needed.

use rbchart::{BpmChange, Chart, Note};
use rbsim::Grade;
use rbviewer_core::{
    scene::CaptionRows, time_at_frame, Mode, Options, Playback, PointerAction, PointerEvent,
    PointerTracker,
};

const ARRIVAL_FRAME: i32 = 120; // 1000 ms start + 1000 ms fly at 120 BPM

#[allow(
    clippy::too_many_arguments,
    reason = "the fixture mirrors every required chart-note field"
)]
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
        gauge_mode: Default::default(),
        ..Options::default()
    }
}

fn press_at_local_target(playback: &Playback, time_s: f64) -> PointerEvent {
    let (x, y) = playback
        .runtime()
        .note(0)
        .target_point()
        .expect("valid chart target");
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

#[test]
fn hud_wire_layout_tracks_display_values_and_transport() {
    use rbviewer_core::hud::HudFrame;
    let mut playback = Playback::new(
        tap_chart(),
        Options {
            show_opponent: true,
            gauge_mode: rbsim::GaugeMode::Hard,
            ..game(0)
        },
    )
    .unwrap();
    let mut input = PointerTracker::default();
    input.push(press_at_local_target(&playback, time_at_frame(119)));
    playback
        .advance_to_with_input(time_at_frame(120), Some(&mut input))
        .unwrap();
    let state = playback.game_state().unwrap();
    let scene = playback.scene();
    let frame = HudFrame::capture(&playback, 0x8765_4321_fedc_ba98);
    let words: [i32; 64] = frame.words();
    assert_eq!(std::mem::size_of::<HudFrame>(), 256);
    assert_eq!(words[0] as u32, 0xfedc_ba98);
    assert_eq!(words[1] as u32, 0x8765_4321);
    assert_eq!(words[2], 120);
    assert_eq!(
        &words[3..7],
        &[state.display_score[0], 1, state.display_score[1], 1]
    );
    assert_eq!(&words[7..10], &[10_000, 6, scene.clear_display]);
    assert_eq!(&words[10..12], &scene.display_gauges.unwrap());
    assert_ne!(&words[10..12], &state.gauge);
    let [a, b] = state.life;
    assert_eq!(&words[12..16], &[a.current, a.max, b.current, b.max]);
    assert_eq!(&words[16..23], &[1, 0, 0, 0, 0, 0b011111, -1]);
    assert_eq!(&words[23..31], &[2000, 60_000, 1000, 1, -167, 0, 1, -167]);
    assert_eq!(&words[31..46], &[0; 15]);
    assert_eq!(words[46], scene.stage_tick);
    assert_eq!(&words[47..], &[0; 17]);
    let live = frame
        .with_transport(-0.2, 1.25)
        .with_shake(-2.123, 4.5)
        .words();
    assert_eq!(&live[23..26], &[-200, 60_000, 1250]);
    assert_eq!(&live[47..49], &[-2123, 4500]);
    playback.restart().unwrap();
    let fresh = HudFrame::capture(&playback, 2).words();
    assert_eq!(&fresh[26..46], &[0; 20]);
    assert_eq!(fresh[46], 0);
}

#[test]
fn just_reflec_samples_the_claimed_contact_three_steps_after_a_just() {
    let mut chart = tap_chart();
    chart.notes = (0..20)
        .map(|id| note(id, 0, i32::from(id) * 1000, 1000, 0x10))
        .collect();
    chart.notes[19].reflectnotes = vec![20];
    chart.notes[19].magicnumber |= 0x20;
    chart.notes[19].numreflectnotes = 1;
    let mut child = note(20, 1, 20000, 1200, 0);
    child.source = 19;
    chart.notes.push(child);
    chart.numnotes = 21;
    chart.numgeneratednotes = 20;
    for (reuse_pointer, should_launch) in [(false, true), (true, false)] {
        let mut playback = Playback::new(chart.clone(), game(0)).unwrap();
        let mut input = PointerTracker::new();
        let last = 1200;
        for id in 0..20 {
            let n = playback.runtime().note(id);
            let (x, y) = n.target_point().expect("valid chart target");
            let press = PointerEvent {
                pointer: 7,
                action: PointerAction::Down,
                x,
                y,
                time_s: time_at_frame(n.arrival()),
            };
            input.push(press);
            if id < 19 || reuse_pointer {
                input.push(PointerEvent {
                    action: PointerAction::Up,
                    time_s: time_at_frame(n.arrival() + 1),
                    ..press
                });
            }
            if id == 19 {
                if reuse_pointer {
                    input.push(PointerEvent {
                        time_s: time_at_frame(last + 2),
                        ..press
                    });
                }
                input.push(PointerEvent {
                    action: PointerAction::Move,
                    y: y - 80,
                    time_s: time_at_frame(last + 3),
                    ..press
                });
            }
        }
        playback
            .advance_to_with_input(time_at_frame(last), Some(&mut input))
            .unwrap();
        assert_eq!(playback.scene().display_gauges, Some([97, 0]));
        playback
            .advance_to_with_input(time_at_frame(last + 2), Some(&mut input))
            .unwrap();
        assert_eq!(playback.scene().display_gauges, Some([100, 0]));
        assert_eq!(playback.game_state().unwrap().gauge[0], 100);
        assert!(playback.scene().reflec_flights.is_empty());
        playback
            .advance_to_with_input(time_at_frame(last + 3), Some(&mut input))
            .unwrap();
        let game = playback.game_state().unwrap();
        assert_eq!(game.judgement_units, [20, 1]);
        assert_eq!(game.reflec_limit, [1, 0]);
        assert_eq!(game.reflec_launches, [u32::from(should_launch), 0]);
        assert_eq!(
            playback.scene().display_gauges.unwrap()[0],
            if should_launch { 90 } else { 100 }
        );
        assert_eq!(
            (game.gauge[0], game.score[0]),
            if should_launch { (0, 130) } else { (100, 120) }
        );
        assert_eq!(
            playback.scene().reflec_flights.len(),
            usize::from(should_launch)
        );
        playback.advance_to(time_at_frame(last + 4)).unwrap();
        assert_eq!(
            playback.scene().reflec_particles.len(),
            usize::from(should_launch)
        );
        playback.advance_to(time_at_frame(last + 72)).unwrap();
        assert!(playback.scene().reflec_flights.is_empty());
        assert_eq!(!playback.scene().reflec_particles.is_empty(), should_launch);
        playback.advance_to(time_at_frame(last + 100)).unwrap();
        assert!(playback.scene().reflec_particles.is_empty());
        playback.restart().unwrap();
        assert!(playback.scene().reflec_flights.is_empty());
    }
}

#[test]
fn finish_effect_uses_each_players_last_unit_and_normal_clear_lamp() {
    let mut chart = tap_chart();
    chart.notes[1].starttime += 1000;
    let options = Options {
        show_opponent: true,
        gauge_mode: Default::default(),
        ..game(0)
    };
    let mut playback = Playback::new(chart, options).unwrap();
    let mut input = PointerTracker::new();
    let press = time_at_frame(ARRIVAL_FRAME - 3);
    input.push(press_at_local_target(&playback, press));
    playback
        .advance_to_with_input(press, Some(&mut input))
        .unwrap();
    assert_eq!(local_grade(&playback, 0), Some(Grade::Great));
    let [local, rival] = playback.scene().no_miss;
    assert!(!local.unwrap().excellent);
    let hud = playback.scene().score_readouts;
    assert_eq!((hud[0].unwrap().score, hud[0].unwrap().combo), (1, 1));
    assert_eq!(playback.game_state().unwrap().score_target[0], 54);
    assert!(hud[0].unwrap().unbroken);
    assert_eq!(hud[1].unwrap().score, 0);
    assert_eq!(local.unwrap().age, 0);
    assert_eq!(
        local.unwrap().beams[0],
        playback
            .runtime()
            .note(0)
            .target_point()
            .expect("valid chart target")
    );
    assert!(rival.is_none());
    playback.set_difficulty(rbchart::Difficulty::Hard);
    assert!(
        playback.scene().no_miss[0].is_none(),
        "one GREAT falls below HARD clear"
    );
    playback
        .advance_to(time_at_frame(ARRIVAL_FRAME - 3 + 52))
        .unwrap();
    assert_eq!(playback.game_state().unwrap().display_score[0], 53);
    playback
        .advance_to(time_at_frame(ARRIVAL_FRAME - 3 + 53))
        .unwrap();
    assert_eq!(playback.game_state().unwrap().display_score[0], 54);
    playback
        .advance_to(time_at_frame(ARRIVAL_FRAME + 70))
        .unwrap();
    assert!(playback.scene().no_miss[1].unwrap().excellent);
    playback.restart().unwrap();
    assert_eq!(playback.game_state().unwrap().score_target, [0; 2]);
    assert_eq!(playback.game_state().unwrap().display_score, [0; 2]);
    assert_eq!(playback.scene().no_miss, [None; 2]);
    playback
        .advance_to(time_at_frame(ARRIVAL_FRAME + 70))
        .unwrap();
    assert!(playback.scene().no_miss[0].is_none(), "missed on replay");
    playback
        .rebuild(Options {
            mode: Mode::Preview,
            gauge_mode: Default::default(),
            ..options
        })
        .unwrap();
    assert_eq!(playback.scene().no_miss, [None; 2]);
}

fn run_with_press(chunk: f64, time_s: f64) -> (u64, Option<Grade>, u64) {
    let mut playback = Playback::new(tap_chart(), game(0)).unwrap();
    let mut tracker = PointerTracker::new();
    tracker.push(press_at_local_target(&playback, time_s));
    let end = playback.end_time().min(4.0);
    let mut t = playback.time_s();
    while t < end {
        t = (t + chunk).min(end);
        playback
            .advance_to_with_input(t, Some(&mut tracker))
            .unwrap();
    }
    (
        playback.hash().unwrap(),
        local_grade(&playback, 0),
        playback.hash().unwrap_or(0) ^ playback.hash().unwrap_or(0),
    )
}

#[test]
fn gold_rims_follow_each_ordinary_taps_reflection_list_in_all_modes() {
    let mut chart = tap_chart();
    for index in 0..2 {
        let target = (index + 2) as u16;
        chart.notes[index].reflectnotes.push(target);
        chart.notes[index].numreflectnotes = 1;
        let mut child = note(target, 1 - index as u8, 2000, 1000, 0);
        child.source = index as i32;
        chart.notes.push(child);
    }
    chart.notes.push(note(4, 0, 1000, 1000, 0x10));
    chart.numnotes = 5;
    chart.numgeneratednotes = 3;
    for mode in [Mode::Game, Mode::Auto, Mode::Preview] {
        for player_side in [0, 1, 2] {
            let options = Options {
                mode,
                player_side,
                show_opponent: true,
                gauge_mode: Default::default(),
                ..Options::default()
            };
            let mut playback = Playback::new(chart.clone(), options).unwrap();
            for frame in [70, 107, 70] {
                playback.advance_to(time_at_frame(frame)).unwrap();
                let scene = playback.scene();
                assert_eq!(scene.opponent_gauge, 0);
                for (id, gold) in [(0, true), (1, true), (4, false)] {
                    let head = scene.notes.iter().find(|n| n.index == id).unwrap();
                    // The fixture uses side 0 for notes 0 and 4 and side 1 for note 1.
                    assert_eq!(head.red, id != 1);
                    assert_eq!(
                        head.gold, gold,
                        "{mode:?} side {player_side} frame {frame} note {id}"
                    );
                }
            }
        }
    }
}

#[test]
fn long_slide_switch_and_top_select_their_own_artwork_before_gold() {
    let mut chart = Chart::from_json(include_str!(
        "../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    for index in [2, 3, 4, 5] {
        chart.notes[index].reflectnotes = vec![1];
        chart.notes[index].numreflectnotes = 1;
    }
    chart.notes[5].istop = 1;
    for mode in [Mode::Auto, Mode::Preview, Mode::Game] {
        for player_side in [0, 1] {
            let options = Options {
                mode,
                player_side,
                show_opponent: true,
                gauge_mode: Default::default(),
                ..Options::default()
            };
            let mut playback = Playback::new(chart.clone(), options).unwrap();
            for index in [2, 3, 4, 5] {
                let note = playback.runtime().note(index);
                let frame = note.arrival() - 2;
                let kind = note.kind;
                playback.advance_to(time_at_frame(frame)).unwrap();
                let scene = playback.scene();
                let head = scene
                    .notes
                    .iter()
                    .find(|n| n.index == index as u32)
                    .unwrap();
                assert!(!head.gold);
                if mode != Mode::Preview && !head.local {
                    assert!(head.tail_pos.is_none() && head.switch_chain.is_empty());
                    let artwork = if kind == rbchart::Kind::SwitchLong && !head.top {
                        kind
                    } else {
                        rbchart::Kind::Tap
                    };
                    assert_eq!(head.head_kind, artwork);
                } else if kind == rbchart::Kind::Long {
                    assert!(head.body_visible_px > 0.0);
                    assert_eq!(head.head_kind, kind);
                }
            }
        }
    }
}

#[test]
fn switch_simultaneous_rings_follow_the_flags_of_each_action_point() {
    let mut chart = tap_chart();
    chart.notes[0].kind = 4;
    chart.notes[0].magicnumber |= 3;
    chart.notes[0].flytime = 2000;
    // Bits 2+ are not part of the arcade flag layout: copies only
    // bit0 and bit1 out of each SO word. The extra high bits here must not
    // change ring count or diagonal selection.
    chart.sopoints = [(0, 5), (1, 7), (2, 3)]
        .map(|(id, flags)| rbchart::SoPoint {
            id,
            flags,
            noteid: 0,
            starttime: 1300 + i32::from(id) * 300,
            flytime: 2000,
        })
        .into();
    chart.numsopoints = 3;
    let mut playback = Playback::new(chart, game(0)).unwrap();
    // The original coordinate routine, evaluated with this flight's
    // rebuilt velocity (822 / 90), gives these three integer endpoints.
    for (frame, ends, visible, rings) in [
        (91, [276, 276, 276], [true, false, false], 2),
        (128, [458, 294, 276], [true, true, true], 2),
        (161, [759, 595, 430], [true, true, true], 2),
        (180, [933, 769, 604], [true, true, true], 2),
        (193, [1052, 887, 723], [true, true, true], 2),
        (198, [1098, 933, 769], [false, true, true], 1),
        (216, [1098, 1098, 933], [false, false, true], 0),
    ] {
        playback.advance_to(time_at_frame(frame)).unwrap();
        let scene = playback.scene();
        let s = scene.notes.iter().find(|n| n.index == 0).unwrap();
        assert_eq!(
            s.switch_chain,
            ends.map(|y| (96.0, y as f32)),
            "frame {frame}"
        );
        assert_eq!(
            s.switch_marks
                .iter()
                .map(Option::is_some)
                .collect::<Vec<_>>(),
            visible
        );
        assert_eq!(s.switch_rings.len(), rings);
        assert_eq!(s.body_visible_px, s.y - ends[2] as f32);
    }
    playback.advance_to(time_at_frame(161)).unwrap();
    let scene = playback.scene();
    let switch = scene.notes.iter().find(|n| n.index == 0).unwrap();
    assert!(switch.simultaneous_ring && switch.diagonal_ring);
    assert_eq!(switch.switch_rings.len(), 2);
    for (index, ring) in switch.switch_rings.iter().enumerate() {
        assert_eq!(Some(ring.position), switch.switch_marks[index]);
        assert_eq!(ring.diagonal, index == 1);
    }
    playback.advance_to(time_at_frame(193)).unwrap();
    let scene = playback.scene();
    let switch = scene.notes.iter().find(|n| n.index == 0).unwrap();
    assert!(!switch.simultaneous_ring);
}

#[test]
fn stage_impact_uses_truncated_motion_coordinates_while_wall_slots_restart_on_seek() {
    let chart = include_str!("../../../viewer/tests/fixtures/synthetic.json");
    let mut playback = Playback::from_json(
        chart,
        Options {
            mode: Mode::Auto,
            show_opponent: true,
            gauge_mode: Default::default(),
            ..Options::default()
        },
    )
    .unwrap();
    // The local tap arrives at (384,1098) after moving 137 logical pixels per step.
    playback.advance_to(time_at_frame(36)).unwrap();
    let event = playback
        .judgement_events()
        .iter()
        .find(|e| e.note_index == 0)
        .unwrap();
    assert_eq!((event.x, event.y), (384, 1098));
    assert_eq!(event.impact_position, (384, 961));
    assert!(playback
        .scene()
        .impacts
        .iter()
        .any(|e| e.age == 0 && (e.x, e.y) == (384, 961)));
    // The reflection's left sway slot lies at y=651. The wall actor sits at the screen
    // edge, 36 px outside the route corner. Skipping and rewinding give the same flash.
    // Its first moving update takes route steps 1 and 2, reaching the wall on frame 54.
    for (frame, age) in [(58, Some(4)), (53, None), (54, Some(0)), (65, Some(11))] {
        playback.advance_to(time_at_frame(frame)).unwrap();
        let scene = playback.scene();
        let wall = scene
            .wall_reflections
            .iter()
            .find(|e| (e.x, e.y) == (0, 651));
        assert_eq!(wall.map(|e| (e.age, e.red)), age.map(|n| (n, false)));
    }
    playback.advance_to(time_at_frame(66)).unwrap();
    let long = playback
        .judgement_events()
        .iter()
        .find(|e| e.note_index == 2)
        .unwrap();
    // At c0=1 the hold is one step above its target. Its impact uses the
    // current coordinates without subtracting the velocity (/).
    assert_eq!((long.c0, long.x, long.y), (1, 192, 961));
    assert_eq!(long.impact_position, (long.x, long.y));
}

#[test]
fn top_assist_counts_down_each_playable_ring_in_fixed_steps() {
    let mut chart = tap_chart();
    for note in &mut chart.notes {
        note.istop = 1;
        note.flytime = 2000;
    }
    let mut following = chart.notes[0].clone();
    following.starttime += 500;
    following.id = 2;
    chart.notes.push(following);
    chart.numnotes += 1;
    chart.numgeneratednotes += 1;
    let mut playback = Playback::new(chart.clone(), game(0)).unwrap();
    for (frame, expected) in [
        (89, None),
        (90, Some((0, 0))),
        (91, Some((1, 6))),
        (105, Some((15, 100))),
        (150, Some((0, 100))),
        (179, Some((29, 6))),
        (181, Some((1, 100))),
        (211, None),
        (105, Some((15, 100))),
    ] {
        playback.advance_to(time_at_frame(frame)).unwrap();
        let guides = playback.scene().top_assists;
        assert_eq!(
            guides.len(),
            usize::from(expected.is_some()),
            "frame {frame}"
        );
        assert_eq!(
            guides.first().map(|g| (g.tick, g.alpha_percent)),
            expected,
            "frame {frame}"
        );
        assert!(guides.iter().all(|g| !g.upper));
    }
    let mut dual = Playback::new(chart, game(2)).unwrap();
    dual.advance_to(time_at_frame(105)).unwrap();
    let guides = dual.scene().top_assists;
    assert_eq!(guides.len(), 2);
    assert!(guides[0].upper && !guides[1].upper);

    let mut single = tap_chart();
    single.notes[0].istop = 1;
    let mut early = Playback::new(single, game(0)).unwrap();
    let mut tracker = PointerTracker::new();
    tracker.push(press_at_local_target(
        &early,
        time_at_frame(ARRIVAL_FRAME - 2),
    ));
    early
        .advance_to_with_input(time_at_frame(ARRIVAL_FRAME - 1), Some(&mut tracker))
        .unwrap();
    assert!(matches!(
        local_grade(&early, 0),
        Some(Grade::Just | Grade::Great | Grade::Good)
    ));
    let guides = early.scene().top_assists;
    assert_eq!(guides.len(), 1);
    assert_eq!(guides[0].alpha_percent, 6);
}

#[test]
fn without_input_the_local_object_misses() {
    let mut playback = Playback::new(tap_chart(), game(0)).unwrap();
    let hash = playback.run_to_end().unwrap().expect("game mode hash");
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
fn miss_flashes_follow_the_field_edges_on_both_halves() {
    use rbviewer_core::scene::ImpactKind;
    for hispeed in [1.0, 2.0] {
        let (lower, upper) = if hispeed > 1.0 {
            (1222 + 124, 80 - 894)
        } else {
            (1222, 80)
        };
        for (side, expected) in [(0, vec![lower]), (1, vec![lower]), (2, vec![upper, lower])] {
            let mut playback = Playback::new(
                tap_chart(),
                Options {
                    hi_speed: hispeed,
                    gauge_mode: Default::default(),
                    ..game(side)
                },
            )
            .unwrap();
            playback.advance_to(2.5).unwrap();
            let mut rows: Vec<_> = playback
                .scene()
                .impacts
                .into_iter()
                .filter(|impact| impact.kind == ImpactKind::Damage)
                .map(|impact| impact.y)
                .collect();
            rows.sort_unstable();
            assert_eq!(rows, expected);
        }
    }
}

#[test]
fn two_player_holds_shrink_on_both_lines_and_recover_independently() {
    let mut chart = tap_chart();
    for note in &mut chart.notes {
        note.kind = 1;
        note.lolength = 1600;
    }
    for pressed in 0..2 {
        let missed = 1 - pressed;
        let mut playback = Playback::new(chart.clone(), game(2)).unwrap();
        let mut tracker = PointerTracker::new();
        for (index, frame) in [(pressed, ARRIVAL_FRAME), (missed, 142)] {
            let (x, y) = playback
                .runtime()
                .note(index)
                .target_point()
                .expect("valid chart target");
            tracker.push(PointerEvent {
                pointer: index as u32 + 1,
                action: PointerAction::Down,
                x,
                y,
                time_s: time_at_frame(frame),
            });
        }
        let mut previous = [f32::INFINITY; 2];
        for frame in [135, 140, 150, 180, 208] {
            playback
                .advance_to_with_input(time_at_frame(frame), Some(&mut tracker))
                .unwrap();
            let scene = playback.scene();
            for note in &scene.notes {
                let i = note.index as usize;
                let (_, y) = playback
                    .runtime()
                    .note(i)
                    .target_point()
                    .expect("valid chart target");
                assert_eq!((note.y, note.red), (y as f32, i == 0));
                assert!(note.body_visible_px > 0. && note.body_visible_px < previous[i]);
                previous[i] = note.body_visible_px;
                let contact = i == pressed || frame >= 142;
                assert_eq!(note.light_age.is_some(), contact);
            }
            assert_eq!(scene.notes.len(), 2);
            assert!(scene.stage_damage[pressed].is_none());
            if frame <= 150 {
                assert_eq!(scene.stage_damage[missed].unwrap().red, missed == 0);
            }
            assert_eq!(
                playback.held_longs().count(),
                if frame < 142 { 1 } else { 2 }
            );
        }
        assert_eq!(local_grade(&playback, pressed), Some(Grade::Just));
        assert_eq!(local_grade(&playback, missed), Some(Grade::Miss));
        playback
            .advance_to_with_input(time_at_frame(225), Some(&mut tracker))
            .unwrap();
        assert!(playback.scene().notes.is_empty());
        assert_eq!(playback.held_longs().count(), 0);
    }
}

#[test]
fn source_appearance_and_hold_light_follow_the_chart_clock() {
    let mut chart = tap_chart();
    chart.notes[0].kind = 1;
    chart.notes[0].lolength = 1200;
    let mut playback = Playback::new(chart, game(0)).unwrap();
    let head = |p: &Playback| p.scene().notes.into_iter().find(|n| n.index == 0).unwrap();
    for (frame, alpha) in [(60, 0.0), (75, 0.5), (90, 1.0), (75, 0.5)] {
        playback.advance_to(time_at_frame(frame)).unwrap();
        assert_eq!(head(&playback).entry_alpha(), alpha);
    }
    let mut tracker = PointerTracker::new();
    let press = press_at_local_target(&playback, time_at_frame(ARRIVAL_FRAME));
    for (frame, action) in [
        (120, PointerAction::Down),
        (140, PointerAction::Up),
        (149, PointerAction::Down),
    ] {
        tracker.push(PointerEvent {
            action,
            time_s: time_at_frame(frame),
            ..press
        });
    }
    for (frame, age) in [
        (120, Some(0)),
        (139, Some(19)),
        (140, Some(20)),
        (144, Some(24)),
        (145, None),
        (149, Some(0)),
        (150, Some(1)),
    ] {
        playback
            .advance_to_with_input(time_at_frame(frame), Some(&mut tracker))
            .unwrap();
        assert_eq!(head(&playback).light_age, age, "frame {frame}");
        assert_eq!(playback.scene().stage_damage, [None; 2]);
    }
}

#[test]
fn ordinary_miss_caption_leaves_its_slot_after_thirty_steps_and_rewinds() {
    let mut playback = Playback::new(tap_chart(), game(0)).unwrap();
    playback.advance_to(time_at_frame(140)).unwrap();
    let first = playback
        .captions(CaptionRows::Separate)
        .find(|c| c.note == 0)
        .unwrap();
    assert_eq!(first.grade, Grade::Miss);
    for (age, visible) in [(29, true), (30, false), (0, true), (-1, false)] {
        playback
            .advance_to(time_at_frame(first.frame + age))
            .unwrap();
        for rows in [CaptionRows::Separate, CaptionRows::Merged] {
            assert_eq!(playback.captions(rows).any(|c| c.note == 0), visible);
        }
    }
}

#[test]
fn ordinary_hold_misses_restart_the_border_while_the_head_stays_on_the_line() {
    let mut chart = tap_chart();
    chart.notes[0].kind = 1;
    chart.notes[0].lolength = 1600;
    let mut playback = Playback::new(chart, game(0)).unwrap();
    let mut previous_body = f32::INFINITY;
    for (frame, age) in [(135, 4), (136, 0), (139, 3), (146, 0), (215, 19)] {
        playback.advance_to(time_at_frame(frame)).unwrap();
        let scene = playback.scene();
        let hold = scene.notes.iter().find(|note| note.index == 0).unwrap();
        assert_eq!(
            (hold.y, hold.opacity(), hold.light_age),
            (1098.0, 1.0, None)
        );
        // A missed ordinary hold has no separate disappear animation: the head stays pinned,
        // the body keeps retracting towards it, and the MISS caption / edge flare below are
        // independent judgement layers (/ / ).
        assert!(hold.body_failed);
        assert!(
            hold.body_visible_px <= previous_body,
            "frame {frame}: body {} previous {previous_body}",
            hold.body_visible_px
        );
        previous_body = hold.body_visible_px;
        if frame < 215 {
            assert!(
                hold.body_visible_px > 0.0,
                "frame {frame}: body {}",
                hold.body_visible_px
            );
            let tail = hold.tail_pos.expect("retracting body keeps its tail cap");
            assert!(tail.1 < hold.y, "the tail is still above the pinned head");
        } else {
            // The integer tail reaches zero one step before the 0.15-per-step fade starts.
            assert_eq!(hold.body_visible_px, 0.0);
            assert!(hold.tail_pos.is_none());
        }
        assert!(scene.stage_damage[0].is_none());
        let border = scene.stage_damage[1].unwrap();
        assert_eq!((border.age, border.red), (age, true));
        assert_eq!(scene.captions.len(), 1);
        assert_eq!(scene.captions[0].grade, Grade::Miss);
        assert_eq!(frame - scene.captions[0].frame, age);
    }

    playback.advance_to(time_at_frame(220)).unwrap();
    let head = playback
        .scene()
        .notes
        .into_iter()
        .find(|note| note.index == 0)
        .unwrap();
    assert_eq!(head.y, 1098.0);
    assert_eq!(head.body_visible_px, 0.0);
    assert!((0.0..0.5).contains(&head.opacity()));
    playback.advance_to(time_at_frame(223)).unwrap();
    assert!(playback.scene().notes.iter().all(|note| note.index != 0));
    assert_eq!(playback.scene().stage_damage[1].unwrap().age, 0);
    playback.advance_to(time_at_frame(125)).unwrap();
    assert_eq!(playback.scene().stage_damage, [None; 2]);

    let mut tracker = PointerTracker::new();
    tracker.push(press_at_local_target(&playback, time_at_frame(142)));
    playback
        .advance_to_with_input(time_at_frame(150), Some(&mut tracker))
        .unwrap();
    assert_eq!(playback.held_longs().count(), 1);
    assert_eq!(playback.scene().stage_damage[1].unwrap().age, 14);
}

#[test]
fn top_hold_misses_show_text_without_flashing_the_border() {
    let mut chart = tap_chart();
    chart.notes[0].kind = 1;
    chart.notes[0].istop = 1;
    chart.notes[0].lolength = 1600;
    let mut playback = Playback::new(chart, game(0)).unwrap();
    playback.advance_to(time_at_frame(140)).unwrap();
    let scene = playback.scene();
    assert_eq!(scene.stage_damage, [None; 2]);
    assert!(scene.impacts.is_empty());
    assert_eq!(scene.captions.len(), 1);
    let caption = scene.captions[0];
    assert_eq!(caption.grade, Grade::Miss);
    assert!(!caption.top);
    assert_eq!(caption.arcade_position(scene.geo).1, 1028.0);
}

#[test]
fn switch_light_restarts_on_a_kept_point_and_extinguishes_on_a_miss() {
    let mut chart = tap_chart();
    chart.notes[0].kind = 4;
    chart.sopoints = [1500, 2000, 2500]
        .into_iter()
        .enumerate()
        .map(|(i, starttime)| rbchart::SoPoint {
            noteid: 0,
            id: i as u16,
            flags: 0,
            starttime,
            flytime: 1000,
        })
        .collect();
    chart.numsopoints = chart.sopoints.len() as u32;
    let mut playback = Playback::new(chart, game(0)).unwrap();
    let mut tracker = PointerTracker::new();
    let press = press_at_local_target(&playback, time_at_frame(ARRIVAL_FRAME));
    tracker.push(press);
    tracker.push(PointerEvent {
        action: PointerAction::Up,
        time_s: time_at_frame(150),
        ..press
    });
    for (frame, age, on) in [
        (120, Some(0), true),
        (149, Some(29), true),
        (150, Some(0), false),
        (165, Some(15), false),
        (180, Some(30), false),
        (192, None, true),
        (193, None, true),
    ] {
        playback
            .advance_to_with_input(time_at_frame(frame), Some(&mut tracker))
            .unwrap();
        let head = playback
            .scene()
            .notes
            .into_iter()
            .find(|n| n.index == 0)
            .unwrap();
        assert_eq!(head.light_age, age, "frame {frame}");
        assert_eq!(head.switch_on, on, "head artwork at frame {frame}");
        if age.is_none() {
            assert_eq!(head.switch_off_age, frame - 192, "OFF at frame {frame}");
            assert_eq!(head.switch_on_age, Some(frame - 150));
        }
    }
}

#[test]
fn background_changes_one_step_after_local_seventy_percent() {
    let mut chart = tap_chart();
    chart.notes = (0..10)
        .map(|id| note(id, 1, i32::from(id) * 1000, 1000, 0x10))
        .collect();
    chart.numnotes = 10;
    chart.numgeneratednotes = 10;
    let mut playback = Playback::new(
        chart.clone(),
        Options {
            mode: Mode::Auto,
            gauge_mode: Default::default(),
            ..game(1)
        },
    )
    .unwrap();
    let crossing = playback.runtime().note(6).arrival();
    for (offset, expected) in [
        (0, None),
        (1, Some(0)),
        (40, Some(39)),
        (-1, None),
        (2, Some(1)),
    ] {
        playback
            .advance_to(time_at_frame(crossing + offset))
            .unwrap();
        assert_eq!(playback.scene().background_change_tick, expected);
    }
    // The automatic opponent reaches 100% while the local player has no notes.
    let mut opponent_only = Playback::new(chart, game(0)).unwrap();
    opponent_only.run_to_end().unwrap();
    assert_eq!(opponent_only.scene().background_change_tick, None);
}

#[test]
fn normal_clear_uses_the_whole_chart_and_redraws_at_logic_steps() {
    let mut chart = tap_chart();
    chart.notes = vec![note(0, 0, 1000, 1000, 0x10), note(1, 0, 2000, 1000, 0x10)];
    chart.numnotes = 2;
    chart.numgeneratednotes = 2;
    let mut playback = Playback::new(
        chart,
        Options {
            mode: Mode::Auto,
            gauge_mode: Default::default(),
            ..game(0)
        },
    )
    .unwrap();
    playback.set_difficulty(rbchart::Difficulty::Hard);
    for (frame, clear, jr) in [
        (119, 0, 0),
        (120, 100, 2),
        (121, 200, 4),
        (122, 300, 5),
        (124, 466, 5),
        (180, 566, 7),
        (185, 1000, 10),
        (121, 200, 4),
    ] {
        playback.advance_to(time_at_frame(frame)).unwrap();
        assert_eq!(playback.scene().clear_display, clear, "clear at {frame}");
        assert_eq!(playback.scene().display_gauges, Some([jr, 0]));
        assert_eq!(playback.game_state().unwrap().normal_clear, frame >= 180);
    }
}

#[test]
fn press_on_the_arrival_step_is_just() {
    let mut playback = Playback::new(tap_chart(), game(0)).unwrap();
    let mut tracker = PointerTracker::new();
    tracker.push(press_at_local_target(
        &playback,
        time_at_frame(ARRIVAL_FRAME),
    ));
    playback
        .advance_to_with_input(2.0, Some(&mut tracker))
        .unwrap();
    assert_eq!(
        local_grade(&playback, 0),
        Some(Grade::Just),
        "a press exactly on the arrival step is the on-time press of rbsim's own tests"
    );
    assert_eq!(playback.frame(), ARRIVAL_FRAME);
}

#[test]
fn a_press_inside_a_step_is_sampled_at_the_next_step_boundary() {
    // Phase 0 baseline contract: `due_frame` rounds an event up to the next logic step while
    // `advance_to` floors its cursor to the running step. A press that lands inside a 60 Hz step
    // therefore cannot be judged at its own timestamp: it waits for the next step boundary,
    // which is the measured due-frame latency (0..16.67 ms at 60 Hz).
    let mut playback = Playback::new(tap_chart(), game(0)).unwrap();
    let mut tracker = PointerTracker::new();
    let half_step = 0.5 / rbviewer_core::LOGIC_HZ;
    let inside = time_at_frame(ARRIVAL_FRAME) + half_step;
    let press = press_at_local_target(&playback, inside);
    assert_eq!(
        press.due_frame(),
        ARRIVAL_FRAME + 1,
        "an event inside a step belongs to the next one"
    );
    tracker.push(press);
    playback
        .advance_to_with_input(inside, Some(&mut tracker))
        .unwrap();
    assert_eq!(
        playback.frame(),
        ARRIVAL_FRAME,
        "the cursor floors to the running step"
    );
    assert_eq!(
        tracker.pending_len(),
        1,
        "the press stays pending until the step it is due in"
    );
    assert_eq!(
        local_grade(&playback, 0),
        None,
        "the press is not judged at its own timestamp"
    );
    let boundary = time_at_frame(ARRIVAL_FRAME + 1);
    assert!(
        ((boundary - inside) * 1000.0 - 1000.0 / 120.0).abs() < 1e-9,
        "the wait is half a step: 8.33 ms at 60 Hz"
    );
    playback
        .advance_to_with_input(boundary, Some(&mut tracker))
        .unwrap();
    assert_eq!(
        tracker.pending_len(),
        0,
        "consumed at the step it is due in"
    );
    assert_eq!(playback.frame(), ARRIVAL_FRAME + 1);
    assert_eq!(
        local_grade(&playback, 0),
        Some(Grade::Just),
        "one step late is still inside the JUST window"
    );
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
        gauge_mode: Default::default(),
        ..Options::default()
    };
    let mut plain = Playback::new(tap_chart(), auto).unwrap();
    let plain_hash = plain.run_to_end().unwrap().expect("autoplay hash");

    let mut with_input = Playback::new(tap_chart(), auto).unwrap();
    let mut tracker = PointerTracker::new();
    tracker.push(press_at_local_target(
        &with_input,
        time_at_frame(ARRIVAL_FRAME),
    ));
    let end = with_input.end_time().min(4.0);
    with_input
        .advance_to_with_input(end, Some(&mut tracker))
        .unwrap();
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
    playback
        .advance_to_with_input(2.0, Some(&mut tracker))
        .unwrap();
    assert_eq!(tracker.pending_len(), 0);
    playback
        .advance_to_with_input(0.0, Some(&mut tracker))
        .unwrap();
    assert_eq!(playback.frame(), playback.first_frame().max(0));
    // The press was consumed by the first run; the second run has no input and the object
    // misses once it has left the window.
    playback
        .advance_to_with_input(4.0, Some(&mut tracker))
        .unwrap();
    assert_eq!(local_grade(&playback, 0), Some(Grade::Miss));
}

#[test]
fn the_judge_area_decides_whether_the_same_press_hits() {
    // Product extension: one factor scales both half extents of every judgement rectangle. A
    // press 140 px beside the local target lies outside the arcade 130 px half width, so it is
    // not judged at all, and inside the 195 px half width at 150 %, where it is a JUST hit. Both
    // presses land on the arrival step, so only the spatial rectangle decides.
    let grade = |percent: u16| {
        let mut playback = Playback::new(
            tap_chart(),
            Options {
                judge_area_percent: percent,
                ..game(0)
            },
        )
        .unwrap();
        let note = playback.runtime().note(0);
        let arrival = note.arrival();
        let (x, y) = note.target_point().expect("valid chart target");
        let mut input = PointerTracker::new();
        input.push(PointerEvent {
            pointer: 3,
            action: PointerAction::Down,
            x: x + 140,
            y,
            time_s: time_at_frame(arrival),
        });
        playback
            .advance_to_with_input(time_at_frame(arrival), Some(&mut input))
            .unwrap();
        local_grade(&playback, 0)
    };
    assert_eq!(grade(100), None, "140 px is outside the 130 px half width");
    assert_eq!(grade(150), Some(Grade::Just));
}
