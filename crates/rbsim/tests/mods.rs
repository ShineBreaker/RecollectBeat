//! Play-mod behaviour tests on synthetic charts.

use rbchart::{BpmChange, Chart, Note};

use rbsim::sim::{
    EventKind, JudgementEvent, OnTimeOpponent, OpponentOutcome, OpponentPolicy, Sim, Touch,
};
use rbsim::{Grade, ModFailure, Mods, Runtime, RuntimeNote};

#[allow(
    clippy::too_many_arguments,
    reason = "Synthetic chart fixture mirrors the note data model"
)]
fn note(
    id: u16,
    side: u8,
    start_ms: i32,
    fly_ms: i32,
    kind: u8,
    position: i16,
    magic: u8,
    lolength: u16,
) -> Note {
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
        kind,
        lolength,
        position,
        isset: 0,
        magicnumber: magic,
        param36: 0,
        chainlastid: -1,
        chainnextid: -1,
        chainid: 0,
        chaindeltatime: 0,
    }
}

fn chart(notes: Vec<Note>) -> Chart {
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

fn single_tap() -> Chart {
    chart(vec![note(0, 0, 1000, 1000, 0, 0, 0, 0)])
}

fn sim_for(chart: &Chart, mods: Mods) -> Sim {
    let runtime = Runtime::build(chart, 1, 0).expect("synthetic runtime");
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    sim.set_mods(mods);
    sim
}

fn note_events(sim: &Sim, note_index: usize) -> Vec<JudgementEvent> {
    sim.log()
        .events()
        .iter()
        .filter(|event| event.player == 0 && event.note_index == note_index)
        .cloned()
        .collect()
}

fn press_at_c0(sim: &mut Sim, note_index: usize, c0: i32) {
    let arrival = sim.runtime().note(note_index).arrival();
    let frame = arrival - c0 + 1;
    while sim.frame() < frame - 1 {
        sim.step(&[]).expect("simulation step");
    }
    let (x, y) = sim
        .actors()
        .iter()
        .find(|actor| actor.note_index == note_index && actor.alive)
        .map(|actor| (actor.x, actor.y))
        .expect("actor alive before press");
    sim.step(&[Touch::new_press(x, y)]).expect("press step");
}

fn step_until(sim: &mut Sim, frame: i32) {
    while sim.frame() < frame {
        sim.step(&[]).expect("simulation step");
    }
}

#[test]
fn easy_windows_change_hit_grades_and_combo_behavior() {
    let baseline = Mods::default();
    let easy = Mods {
        easy: true,
        ..Mods::default()
    };
    assert!(easy.validate().is_ok());

    for (c0, expected) in [(4, Grade::Great), (6, Grade::Good)] {
        let mut sim = sim_for(&single_tap(), baseline);
        press_at_c0(&mut sim, 0, c0);
        let event = note_events(&sim, 0)
            .into_iter()
            .find(|event| event.kind == EventKind::Hit)
            .expect("baseline hit");
        assert_eq!(event.grade, expected, "baseline c0={c0}");
    }

    for (c0, expected) in [(4, Grade::Just), (6, Grade::Great), (8, Grade::Good)] {
        let mut sim = sim_for(&single_tap(), easy);
        press_at_c0(&mut sim, 0, c0);
        let event = note_events(&sim, 0)
            .into_iter()
            .find(|event| event.kind == EventKind::Hit)
            .expect("easy hit");
        assert_eq!(event.grade, expected, "easy c0={c0}");
        assert_eq!(sim.players()[0].combo, 1);
        assert_eq!(sim.players()[0].counters[Grade::Miss.index()], 0);
    }

    let chord = chart(vec![
        note(0, 0, 1000, 1000, 0, 0, 0, 0),
        note(1, 0, 3000, 1000, 0, 1, 0, 0),
    ]);
    let mut sim = sim_for(&chord, easy);
    press_at_c0(&mut sim, 0, 1);
    assert_eq!(sim.players()[0].combo, 1);
    step_until(&mut sim, 300);
    assert_eq!(sim.players()[0].counters[Grade::Miss.index()], 1);
    assert_eq!(sim.players()[0].combo, 0);
}

#[test]
fn hard_rock_windows_grade_taps() {
    let hard_rock = Mods {
        hard_rock: true,
        ..Mods::default()
    };
    assert!(hard_rock.validate().is_ok());
    for (c0, expected) in [(3, Grade::Great), (-2, Grade::Great), (1, Grade::Just)] {
        let mut sim = sim_for(&single_tap(), hard_rock);
        press_at_c0(&mut sim, 0, c0);
        let event = note_events(&sim, 0)
            .into_iter()
            .find(|event| event.kind == EventKind::Hit)
            .expect("hard rock hit");
        assert_eq!(event.grade, expected, "hard rock c0={c0}");
    }
}

fn relax_mods() -> Mods {
    let mods = Mods {
        relax: true,
        ..Mods::default()
    };
    assert!(mods.validate().is_ok());
    mods
}

#[test]
fn relax_hits_with_a_held_touch_only_on_arrival() {
    let chart = single_tap();
    let arrival = Runtime::build(&chart, 1, 0).unwrap().note(0).arrival();
    let (tx, ty) = Runtime::build(&chart, 1, 0)
        .unwrap()
        .note(0)
        .target_point()
        .unwrap();

    let mut held = sim_for(&chart, relax_mods());
    while held.frame() < arrival - 1 {
        held.step(&[]).unwrap();
    }
    held.step(&[Touch::hold(tx, ty)]).unwrap();
    let events = note_events(&held, 0);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::Hit);
    assert_eq!(events[0].grade, Grade::Just);
    assert_eq!(events[0].c0, 1);

    let mut late = sim_for(&chart, relax_mods());
    while late.frame() < arrival {
        late.step(&[]).unwrap();
    }
    late.step(&[Touch::new_press(tx, ty)]).unwrap();
    assert!(note_events(&late, 0)
        .iter()
        .all(|event| event.kind != EventKind::Hit));
    while late.frame() < arrival + 40 {
        late.step(&[]).unwrap();
    }
    let miss = note_events(&late, 0)
        .into_iter()
        .find(|event| event.kind == EventKind::AutoMiss)
        .expect("late press still misses");
    assert_eq!(miss.grade, Grade::Miss);
    assert!(!note_events(&late, 0)
        .iter()
        .any(|event| event.kind == EventKind::Hit));

    let mut untouched = sim_for(&chart, relax_mods());
    while untouched.frame() < arrival + 40 {
        untouched.step(&[]).unwrap();
    }
    let miss = note_events(&untouched, 0)
        .into_iter()
        .find(|event| event.kind == EventKind::AutoMiss)
        .expect("untouched relax note misses");
    assert_eq!(miss.grade, Grade::Miss);
}

fn chord_chart() -> Chart {
    chart(vec![
        note(0, 0, 1000, 1000, 0, 0, 0, 0),
        note(1, 0, 1000, 1000, 0, 1, 0, 0),
    ])
}

#[test]
fn relax_chords_require_one_claimed_touch_per_note() {
    let chart = chord_chart();
    let runtime = Runtime::build(&chart, 1, 0).unwrap();
    let arrival = runtime.note(0).arrival();
    assert_eq!(arrival, runtime.note(1).arrival());
    let t0 = runtime.note(0).target_point().unwrap();
    let t1 = runtime.note(1).target_point().unwrap();
    assert_ne!(t0, t1);

    let mut one_touch = sim_for(&chart, relax_mods());
    while one_touch.frame() < arrival - 1 {
        one_touch.step(&[]).unwrap();
    }
    let midpoint = ((t0.0 + t1.0) / 2, (t0.1 + t1.1) / 2);
    one_touch
        .step(&[Touch::hold(midpoint.0, midpoint.1)])
        .unwrap();
    let hits = one_touch
        .log()
        .events()
        .iter()
        .filter(|event| event.kind == EventKind::Hit)
        .count();
    assert_eq!(hits, 1, "one touch claims at most one chord note");
    while one_touch.frame() < arrival + 40 {
        one_touch.step(&[]).unwrap();
    }
    assert_eq!(one_touch.players()[0].counters[Grade::Just.index()], 1);
    assert_eq!(one_touch.players()[0].counters[Grade::Miss.index()], 1);

    let mut two_touches = sim_for(&chart, relax_mods());
    while two_touches.frame() < arrival - 1 {
        two_touches.step(&[]).unwrap();
    }
    two_touches
        .step(&[Touch::hold(t0.0, t0.1), Touch::hold(t1.0, t1.1)])
        .unwrap();
    let hits: Vec<_> = two_touches
        .log()
        .events()
        .iter()
        .filter(|event| event.kind == EventKind::Hit)
        .collect();
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|event| event.grade == Grade::Just));
    assert_eq!(two_touches.players()[0].combo, 2);
}

fn long_chart() -> Chart {
    chart(vec![note(0, 0, 1000, 1000, 1, 0, 0x10, 1000)])
}

fn hit_long_head(sim: &mut Sim, arrival: i32, target: (i32, i32), is_new: bool) {
    while sim.frame() < arrival - 1 {
        sim.step(&[]).unwrap();
    }
    let touch = if is_new {
        Touch::new_press(target.0, target.1)
    } else {
        Touch::hold(target.0, target.1)
    };
    sim.step(&[touch]).unwrap();
}

#[test]
fn relax_long_body_keeps_ticks_and_tail_while_held_and_misses_when_released() {
    let chart = long_chart();
    let runtime = Runtime::build(&chart, 1, 0).unwrap();
    let arrival = runtime.note(0).arrival();
    let target = runtime.note(0).target_point().unwrap();
    assert_eq!(runtime.note(0).body_frames(), 60);

    let mut held = sim_for(&chart, relax_mods());
    hit_long_head(&mut held, arrival, target, false);
    while held.frame() < arrival + 80 {
        held.step(&[Touch::hold(target.0, target.1)]).unwrap();
    }
    let events = note_events(&held, 0);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::Hit && event.grade == Grade::Just)
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::TickKeep && event.grade == Grade::Keep)
            .count(),
        4
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::TailKeep && event.grade == Grade::Keep)
            .count(),
        1
    );
    assert!(events.iter().all(|event| event.grade != Grade::Miss));

    let mut released = sim_for(&chart, relax_mods());
    hit_long_head(&mut released, arrival, target, false);
    while released.frame() < arrival + 80 {
        released.step(&[]).unwrap();
    }
    let events = note_events(&released, 0);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::Hit && event.grade == Grade::Just)
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::TickMiss && event.grade == Grade::Miss)
            .count(),
        4
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::TailMiss && event.grade == Grade::Miss)
            .count(),
        1
    );
    assert!(!events
        .iter()
        .any(|event| matches!(event.kind, EventKind::TickKeep | EventKind::TailKeep)));
}

#[test]
fn relax_switch_long_still_requires_release_between_points() {
    let mut switch = chart(vec![note(0, 0, 1000, 1000, 4, 0, 0x10, 0)]);
    switch.sopoints = vec![
        rbchart::SoPoint {
            noteid: 0,
            id: 0,
            flags: 0,
            starttime: 2500,
            flytime: 0,
        },
        rbchart::SoPoint {
            noteid: 0,
            id: 1,
            flags: 0,
            starttime: 3000,
            flytime: 0,
        },
    ];
    switch.numsopoints = switch.sopoints.len() as u32;
    let runtime = Runtime::build(&switch, 8, 0).unwrap();
    let arrival = runtime.note(0).arrival();
    assert_eq!(runtime.note(0).switch_points, [30, 60]);
    let target = runtime.note(0).target_point().unwrap();

    // 一直按住：OFF 点（point 0）必须放开 → 超时 MISS；ON 点（point 1）在场 → KEEP。
    let mut held = sim_for(&switch, relax_mods());
    hit_long_head(&mut held, arrival, target, false);
    while held.frame() < arrival + 80 {
        held.step(&[Touch::hold(target.0, target.1)]).unwrap();
    }
    let events = note_events(&held, 0);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::Hit && event.grade == Grade::Just)
            .count(),
        1
    );
    let kinds: Vec<_> = events
        .iter()
        .filter(|event| matches!(event.kind, EventKind::PointKeep | EventKind::PointMiss))
        .map(|event| event.kind)
        .collect();
    assert_eq!(
        kinds,
        [EventKind::PointMiss, EventKind::PointKeep],
        "OFF 点不能靠一直按住通过"
    );
    let kept = events
        .iter()
        .find(|event| event.kind == EventKind::PointKeep)
        .unwrap();
    assert_eq!(kept.grade, Grade::Just);
    assert_eq!(kept.c0, 0);

    // 头上按住后立即放开：OFF 点凭已点亮 + 已放开通过（提前放开也可），ON 点重新按住在场。
    let mut released = sim_for(&switch, relax_mods());
    hit_long_head(&mut released, arrival, target, false);
    while released.frame() < arrival + 59 {
        released.step(&[]).unwrap();
    }
    while released.frame() < arrival + 80 {
        released.step(&[Touch::hold(target.0, target.1)]).unwrap();
    }
    let events = note_events(&released, 0);
    let points: Vec<_> = events
        .iter()
        .filter(|event| event.kind == EventKind::PointKeep)
        .collect();
    assert_eq!(points.len(), 2);
    assert!(points
        .iter()
        .all(|event| event.grade == Grade::Just && event.c0 == 0));
    assert!(!events
        .iter()
        .any(|event| event.kind == EventKind::PointMiss));

    // 头没接住的 switch：OFF 点不能凭“没放开”白拿。
    let mut dark = sim_for(&switch, relax_mods());
    while dark.frame() < arrival + 80 {
        dark.step(&[]).unwrap();
    }
    let kinds: Vec<_> = note_events(&dark, 0)
        .iter()
        .filter(|event| matches!(event.kind, EventKind::PointKeep | EventKind::PointMiss))
        .map(|event| event.kind)
        .collect();
    assert_eq!(kinds, [EventKind::PointMiss, EventKind::PointMiss]);
}

#[test]
fn sudden_death_fails_on_local_misses_only() {
    let mods = Mods {
        sudden_death: true,
        ..Mods::default()
    };

    let mut local_miss = sim_for(&single_tap(), mods);
    while local_miss.mod_failure().is_none() && local_miss.frame() < 300 {
        local_miss.step(&[]).unwrap();
    }
    let miss = note_events(&local_miss, 0)
        .into_iter()
        .find(|event| event.kind == EventKind::AutoMiss)
        .expect("local miss");
    assert_eq!(local_miss.mod_failure(), Some(ModFailure::SuddenDeath));
    assert_eq!(local_miss.mod_failure_frame(), Some(miss.frame));
    assert_eq!(local_miss.players()[0].failed_frame, Some(miss.frame));

    struct SkipOpponent;
    impl OpponentPolicy for SkipOpponent {
        fn decide(&mut self, _note: &RuntimeNote) -> OpponentOutcome {
            OpponentOutcome::Skip
        }
    }
    let opponent_chart = chart(vec![note(0, 1, 1000, 1000, 0, 0, 0x10, 0)]);
    let runtime = Runtime::build(&opponent_chart, 1, 0).unwrap();
    assert!(!runtime.note(0).is_local());
    let mut opponent_miss = Sim::new(runtime, -10, Box::new(SkipOpponent));
    opponent_miss.set_mods(mods);
    step_until(&mut opponent_miss, 300);
    assert!(opponent_miss
        .log()
        .events()
        .iter()
        .any(|event| event.player == 1 && event.grade == Grade::Miss));
    assert_eq!(opponent_miss.mod_failure(), None);
    assert_eq!(opponent_miss.mod_failure_frame(), None);

    let mut clean = sim_for(&single_tap(), mods);
    press_at_c0(&mut clean, 0, 1);
    assert_eq!(
        note_events(&clean, 0)
            .into_iter()
            .find(|event| event.kind == EventKind::Hit)
            .map(|event| event.grade),
        Some(Grade::Just)
    );
    step_until(&mut clean, 300);
    assert_eq!(clean.mod_failure(), None);
    assert_eq!(clean.players()[0].failed_frame, None);
}

#[test]
fn perfect_fails_on_any_non_maximum_grade() {
    let mods = Mods {
        perfect: true,
        ..Mods::default()
    };
    for (c0, expected_grade) in [(4, Grade::Great), (8, Grade::Good)] {
        let mut sim = sim_for(&single_tap(), mods);
        press_at_c0(&mut sim, 0, c0);
        let event = note_events(&sim, 0)
            .into_iter()
            .find(|event| event.kind == EventKind::Hit)
            .expect("perfect-mode hit");
        assert_eq!(event.grade, expected_grade);
        assert_eq!(sim.mod_failure(), Some(ModFailure::Perfect));
        assert_eq!(sim.mod_failure_frame(), Some(event.frame));
        assert_eq!(sim.players()[0].failed_frame, Some(event.frame));
    }

    let mut miss = sim_for(&single_tap(), mods);
    while miss.mod_failure().is_none() && miss.frame() < 300 {
        miss.step(&[]).unwrap();
    }
    let event = note_events(&miss, 0)
        .into_iter()
        .find(|event| event.kind == EventKind::AutoMiss)
        .expect("perfect-mode miss");
    assert_eq!(miss.mod_failure(), Some(ModFailure::Perfect));
    assert_eq!(miss.mod_failure_frame(), Some(event.frame));
}

#[test]
fn perfect_accepts_long_keeps_and_autoplay_clean_runs() {
    let chart = long_chart();
    let runtime = Runtime::build(&chart, 1, 0).unwrap();
    let arrival = runtime.note(0).arrival();
    let target = runtime.note(0).target_point().unwrap();
    let mods = Mods {
        perfect: true,
        ..Mods::default()
    };
    let mut held = sim_for(&chart, mods);
    hit_long_head(&mut held, arrival, target, true);
    while held.frame() < arrival + 80 {
        held.step(&[Touch::hold(target.0, target.1)]).unwrap();
    }
    let events = note_events(&held, 0);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::TickKeep && event.grade == Grade::Keep)
            .count(),
        4
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::TailKeep && event.grade == Grade::Keep)
            .count(),
        1
    );
    assert_eq!(held.mod_failure(), None);
    assert_eq!(held.players()[0].failed_frame, None);

    let synthetic = Chart::from_json(include_str!(
        "../../../viewer/tests/fixtures/synthetic.json"
    ))
    .unwrap();
    let runtime = Runtime::build(&synthetic, 1, 0).unwrap();
    let mut autoplay = Sim::new_autoplay(runtime, -10);
    autoplay.set_mods(Mods {
        autoplay: true,
        ..mods
    });
    step_until(&mut autoplay, 500);
    assert!(autoplay.autoplay());
    assert_eq!(autoplay.mod_failure(), None);
}

#[test]
fn enabling_autoplay_through_mods_turns_the_simulation_into_autoplay() {
    let chart = single_tap();
    let mut sim = sim_for(
        &chart,
        Mods {
            autoplay: true,
            ..Mods::default()
        },
    );
    assert!(sim.autoplay());
    assert!(sim.mods().autoplay);
    step_until(&mut sim, 300);
    let events = note_events(&sim, 0);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::Hit && event.grade == Grade::Just)
            .count(),
        1
    );
}

fn autoplay_chart(chart: &Chart, mods: Mods) -> Sim {
    let runtime = Runtime::build(chart, 1, 0).unwrap();
    let mut sim = Sim::new_autoplay(runtime, -10);
    sim.set_mods(mods);
    sim
}

fn three_taps() -> Chart {
    chart(vec![
        note(0, 0, 1000, 1000, 0, 0, 0, 0),
        note(1, 0, 1500, 1000, 0, 0, 0, 0),
        note(2, 0, 2000, 1000, 0, 0, 0, 0),
    ])
}

#[test]
fn hidden_and_hard_rock_accumulate_note_score_fractions() {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let mut baseline = autoplay_chart(&three_taps(), Mods::default());
    step_until(&mut baseline, 600);
    assert_eq!(baseline.players()[0].counters[Grade::Just.index()], 3);
    assert!(close(baseline.players()[0].note_score_accum, 18.0));
    assert_eq!(baseline.players()[0].score, 18);

    let mut hidden = autoplay_chart(
        &three_taps(),
        Mods {
            hidden: true,
            ..Mods::default()
        },
    );
    step_until(&mut hidden, 600);
    assert!(close(hidden.players()[0].note_score_accum, 18.72));
    assert_eq!(hidden.players()[0].score, 19);

    let mut hard_rock = autoplay_chart(
        &three_taps(),
        Mods {
            hard_rock: true,
            ..Mods::default()
        },
    );
    step_until(&mut hard_rock, 600);
    assert!(close(hard_rock.players()[0].note_score_accum, 19.62));
    assert_eq!(hard_rock.players()[0].score, 20);
}

#[test]
fn unmodded_score_is_the_arcade_sum_and_achievement_ignores_multipliers() {
    let mut great = sim_for(&single_tap(), Mods::default());
    press_at_c0(&mut great, 0, 4);
    assert_eq!(great.players()[0].score, 4);
    assert_eq!(great.players()[0].note_score_accum, 4.0);

    let mut scaled = sim_for(
        &single_tap(),
        Mods {
            hidden: true,
            ..Mods::default()
        },
    );
    press_at_c0(&mut scaled, 0, 4);
    assert!((scaled.players()[0].note_score_accum - 4.16).abs() < 1e-9);
    assert_eq!(scaled.players()[0].score, 4);
    assert_eq!(
        scaled.players()[0].achievement(),
        great.players()[0].achievement()
    );
    assert_eq!(
        rbsim::ResultRate::from_achievement(scaled.players()[0].achievement()).rank_name(),
        rbsim::ResultRate::from_achievement(great.players()[0].achievement()).rank_name()
    );
}

#[test]
fn score_can_exceed_the_arcade_9999_cap() {
    let notes = (0..1700)
        .map(|i| note(i as u16, 0, 1000, 1000, 0, 0, 0, 0))
        .collect();
    let chart = chart(notes);
    let mut sim = autoplay_chart(
        &chart,
        Mods {
            hidden: true,
            hard_rock: true,
            rate: Some(rbsim::RateConfig::custom_speed(1.5)),
            ..Mods::default()
        },
    );
    step_until(&mut sim, 300);
    let player = &sim.players()[0];
    assert_eq!(player.counters[Grade::Just.index()], 1700);
    assert!(player.score > 9999, "score {}", player.score);
    let expected_accum = 1700.0 * 6.0 * 1.04 * 1.09 * 1.23;
    assert!((player.note_score_accum - expected_accum).abs() < 1e-6);
    let bonus = sim.finalize();
    assert_eq!(bonus, [50, 0]);
    assert_eq!(sim.players()[0].score, expected_accum.round() as i32 + 50);
    assert!(sim.players()[0].score > 9999);
}

#[test]
fn end_bonus_is_not_multiplied_and_cpu_stays_at_one_times() {
    let mut sim = autoplay_chart(
        &three_taps(),
        Mods {
            hidden: true,
            ..Mods::default()
        },
    );
    step_until(&mut sim, 600);
    assert_eq!(sim.players()[0].score, 19);
    assert_eq!(sim.players()[0].score_target(), 69);
    let bonus = sim.finalize();
    assert_eq!(bonus, [50, 0]);
    assert_eq!(sim.players()[0].score, 69);

    let rival_chart = chart(vec![note(0, 1, 1000, 1000, 0, 0, 0x10, 0)]);
    let mut rival = sim_for(
        &rival_chart,
        Mods {
            hidden: true,
            rate: Some(rbsim::RateConfig::custom_speed(1.5)),
            ..Mods::default()
        },
    );
    step_until(&mut rival, 300);
    assert_eq!(rival.players()[1].counters[Grade::Just.index()], 1);
    assert_eq!(rival.players()[1].score, 6);
    assert_eq!(rival.players()[1].note_score_accum, 6.0);
}

#[test]
fn ramp_rate_mods_score_notes_by_arrival_instant_rate() {
    let ramp_chart = |start_ms| chart(vec![note(0, 0, start_ms, 1000, 0, 0, 0, 0)]);
    let case = |start_ms, rate: rbsim::RateConfig| {
        let chart = ramp_chart(start_ms);
        let arrival = Runtime::build(&chart, 1, 0).unwrap().note(0).arrival();
        let mut sim = autoplay_chart(
            &chart,
            Mods {
                rate: Some(rate),
                ..Mods::default()
            },
        );
        step_until(&mut sim, arrival + 5);
        assert_eq!(sim.players()[0].counters[Grade::Just.index()], 1);
        sim.players()[0].score
    };
    let early = 10_000;
    let late = 50_000;
    assert_eq!(
        case(early, rbsim::RateConfig::wind_up(1.0, 1.5)),
        6,
        "early wind-up note"
    );
    assert_eq!(
        case(late, rbsim::RateConfig::wind_up(1.0, 1.5)),
        7,
        "late wind-up note"
    );
    assert_eq!(
        case(early, rbsim::RateConfig::wind_down(1.5, 1.0)),
        7,
        "early wind-down note"
    );
    assert_eq!(
        case(late, rbsim::RateConfig::wind_down(1.5, 1.0)),
        6,
        "late wind-down note"
    );
    assert_eq!(
        case(early, rbsim::RateConfig::double_time(1.5)),
        7,
        "constant double time"
    );
    assert_eq!(
        case(late, rbsim::RateConfig::double_time(1.5)),
        7,
        "constant double time"
    );
}

#[test]
fn just_reflec_bonus_is_not_multiplied() {
    let mut notes = vec![
        note(0, 0, 1000, 1000, 0, 0, 0x10, 0),
        note(1, 1, 1000, 1000, 0, 0, 0x04, 0),
    ];
    notes[0].reflectnotes = vec![1];
    notes[0].numreflectnotes = 1;
    notes[1].source = 0;
    let chart = chart(notes);
    let runtime = Runtime::build(&chart, 1, 0).unwrap();
    assert!(runtime.note(0).is_local());
    assert!(!runtime.note(1).is_local());
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    sim.set_mods(Mods {
        infinite_just_reflec: true,
        hidden: true,
        ..Mods::default()
    });
    let arrival = sim.runtime().note(0).arrival();
    while sim.frame() < arrival - 1 {
        sim.step(&[]).unwrap();
    }
    let (x, y) = sim
        .actors()
        .iter()
        .find(|actor| actor.note_index == 0 && actor.alive)
        .map(|actor| (actor.x, actor.y))
        .expect("source actor flying");
    let hit = Touch {
        x,
        y,
        is_new: true,
        contact: Some((7, x, y)),
    };
    sim.step(&[hit]).unwrap();
    assert_eq!(sim.players()[0].reflec_launches, 0);
    let spawn = sim
        .actors()
        .iter()
        .find(|actor| actor.note_index == 1)
        .expect("reflection child spawned")
        .spawn_frame;
    while sim.frame() < spawn + 2 {
        sim.step(&[]).unwrap();
    }
    let swipe = Touch {
        x: x + 80,
        y,
        is_new: false,
        contact: Some((7, x, y)),
    };
    sim.step(&[swipe]).unwrap();
    let player = &sim.players()[0];
    assert_eq!(player.reflec_launches, 1, "Just Reflec activated");
    assert_eq!(player.bonus_score, 10, "JR bonus is unscaled");
    // hidden (1.04) * infinite_just_reflec (0.85): 6 * 0.884 + unscaled 10.
    assert!((player.note_score_accum - 5.304).abs() < 1e-9);
    assert_eq!(player.score, 15, "5.304 rounds to 5 plus unscaled 10");
}

#[test]
fn set_mods_can_disable_infinite_just_reflec() {
    let mut sim = sim_for(&single_tap(), Mods::default());
    sim.set_mods(Mods {
        infinite_just_reflec: true,
        ..Mods::default()
    });
    assert!(sim.infinite_just_reflec());
    assert!(sim.mods().infinite_just_reflec);
    sim.set_mods(Mods::default());
    assert!(!sim.infinite_just_reflec());
    assert!(!sim.mods().infinite_just_reflec);
    sim.set_infinite_just_reflec(true);
    assert!(sim.infinite_just_reflec());
    assert!(sim.mods().infinite_just_reflec);
    sim.set_mods(Mods::default());
    assert!(!sim.infinite_just_reflec());
}

#[test]
fn legacy_scoring_ignores_multipliers_and_restores_the_9999_cap() {
    let notes = (0..1700)
        .map(|i| note(i as u16, 0, 1000, 1000, 0, 0, 0, 0))
        .collect();
    let chart = chart(notes);
    let mut sim = autoplay_chart(
        &chart,
        Mods {
            hidden: true,
            hard_rock: true,
            rate: Some(rbsim::RateConfig::custom_speed(1.5)),
            ..Mods::default()
        },
    );
    sim.set_legacy_scoring(true);
    step_until(&mut sim, 300);
    assert_eq!(sim.players()[0].counters[Grade::Just.index()], 1700);
    assert!((sim.players()[0].note_score_accum - 1700.0 * 6.0).abs() < 1e-9);
    assert_eq!(sim.players()[0].score, 9999);
    let bonus = sim.finalize();
    assert_eq!(bonus, [50, 0]);
    assert_eq!(sim.players()[0].score_target(), 9999);
    assert_eq!(sim.players()[0].score, 9999);
}
