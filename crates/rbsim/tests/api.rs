//! API-level tests on synthetic charts: determinism, the judgement log hash, the input model and
//! the opponent policy. No real data is needed, so these run on every checkout.

use rbchart::{BpmChange, Chart, Kind, Note};

use rbsim::sim::{EventKind, OnTimeOpponent, OpponentOutcome, OpponentPolicy, Sim, Touch};
use rbsim::Grade;
use rbsim::{JudgeArea, OutlineShape, Runtime, RuntimeNote};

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

#[test]
fn runtime_rejects_invalid_chart_and_play_settings() {
    let mut chart = tap_chart();
    assert!(Runtime::build(&chart, 1, 3).is_err());
    assert!(Runtime::build_with_speed(&chart, 1, 0, f32::NAN).is_err());
    chart.notes[0].kind = u8::MAX;
    assert!(Runtime::build(&chart, 1, 0).is_err());
}

#[test]
fn beat_pulse_preserves_the_preceding_step_across_tempo_changes() {
    let mut chart = chart(Vec::new());
    chart.startbpm = 112.5;
    chart.bpmchanges.push(BpmChange {
        kind: 3,
        id: 0,
        time: 1067,
        event: 225.0,
    });
    chart.numbpmchanges = 1;
    let runtime = Runtime::build(&chart, 7, 0).expect("synthetic runtime");
    for (frame, expected) in [
        (65, 0.96875),
        (-1, 1.0),
        (16, 0.5),
        (32, 1.0),
        (63, 0.03125),
        (64, 0.03125),
    ] {
        assert_eq!(runtime.beat_pulse(frame), expected);
    }
    assert_eq!(runtime.bpm_at(64), 225.0);
    // The main line predicts one step ahead. At the change the clock holds
    // its previous beat, giving a zero delta for the prediction.
    for (frame, percent) in [
        (-1, 100),
        (0, 100),
        (15, 65),
        (30, 32),
        (31, 100),
        (63, 100),
        (64, 32),
        (65, 93),
    ] {
        assert_eq!(
            runtime.judge_line_glow_percent(frame),
            percent,
            "frame {frame}"
        );
    }
}

#[test]
fn coincident_tempo_events_separate_the_field_clock_from_note_bpm_lookup() {
    let mut chart = chart(Vec::new());
    chart.startbpm = 112.5;
    for (id, (time, event)) in [(1067, 225.0), (1070, 450.0), (1334, 90.0)]
        .into_iter()
        .enumerate()
    {
        chart.bpmchanges.push(BpmChange {
            kind: 3,
            id: id as u16,
            time,
            event,
        });
    }
    chart.numbpmchanges = 3;
    let runtime = Runtime::build(&chart, 7, 0).expect("synthetic runtime");
    // Sampled from and on the same initial clock.
    for (frame, pulse, percent) in [
        (63, 0.03125, 100),
        (64, 0.03125, 32),
        (65, 0.96875, 93),
        (66, 0.90625, 89),
        (80, 0.03125, 97),
        (90, 0.40625, 54),
    ] {
        assert_eq!(runtime.beat_pulse(frame), pulse, "ring at {frame}");
        assert_eq!(
            runtime.judge_line_glow_percent(frame),
            percent,
            "line at {frame}"
        );
    }
    assert_eq!(runtime.bpm_at(64), 450.0);
    assert_eq!(runtime.bpm_at(80), 90.0);
}

#[test]
fn field_tempo_at_the_first_preroll_update_inherits_the_initial_zero_beat() {
    let mut chart = chart(Vec::new());
    chart.startbpm = 112.5;
    chart.bpmchanges.push(BpmChange {
        kind: 3,
        id: 0,
        time: -2484,
        event: 225.0,
    });
    chart.numbpmchanges = 1;
    let runtime = Runtime::build(&chart, 7, 0).expect("synthetic runtime");
    assert_eq!(runtime.beat_pulse(1), 0.625);
    assert_eq!(runtime.judge_line_glow_percent(1), 69);
    // The absolute lookup visits the chart header at step zero first.
    assert_eq!(runtime.bpm_at(-1), 112.5);
    assert_eq!(runtime.bpm_at(0), 225.0);
}

#[test]
fn random_lane_conflicts_use_strict_overlap_and_player_identity() {
    // The random tap spans frames [60, 67). File order differs from arrival order.
    let chart = chart(vec![
        note(0, 0, 1000, 0, 0, -1, 0x10, 0),
        note(1, 0, 500, 0, 0, 6, 0x10, 0),
        note(2, 0, 0, 0, 1, 6, 0x10, 2000), // lane 0 outlasts note 1
        note(3, 0, 884, 0, 0, 5, 0x10, 0),  // lane 1 ends at 60
        note(4, 0, 1117, 0, 0, 4, 0x10, 0), // lane 2 starts at 67
        note(5, 1, 1000, 0, 0, 3, 0x10, 0), // lane 3 on the other chart half
        Note {
            istop: 1,
            ..note(6, 0, 1000, 0, 1, 2, 0x10, 1000)
        }, // top hold blocks lane 6
    ]);
    for side in [0, 1, 2] {
        let runtime = Runtime::build(&chart, 7, side).expect("synthetic runtime");
        assert_eq!(
            runtime.note(0).mask,
            [
                false,
                true,
                true,
                side != 2,
                true,
                true,
                false,
                false,
                false,
                false
            ]
        );
    }
}

fn tap_chart() -> Chart {
    chart(vec![
        note(0, 0, 1000, 1000, 0, 0, 0x10, 0),
        note(1, 1, 1000, 1000, 0, 0, 0x10, 0),
    ])
}

#[test]
fn legacy_bpm_events_use_the_canonical_timeline_semantics() {
    let mut chart = chart(Vec::new());
    chart.bpmchanges = vec![
        BpmChange {
            kind: 0,
            id: 0,
            time: 1_000,
            event: 180.0,
        },
        BpmChange {
            kind: 4,
            id: 1,
            time: 2_000,
            event: 0.0,
        },
    ];
    chart.numbpmchanges = chart.bpmchanges.len() as u32;

    let runtime = Runtime::build(&chart, 1, 0).expect("synthetic runtime");
    assert_eq!(runtime.bpm_at(59), 120.0);
    assert_eq!(runtime.bpm_at(60), 180.0);
    assert_eq!(runtime.bpm_at(120), 180.0);
}

#[test]
fn runtime_spawn_order_is_time_sorted_and_file_stable() {
    let runtime = Runtime::build(
        &chart(vec![
            note(0, 0, 300, 0, 0, 0, 0x10, 0),
            note(1, 0, 100, 0, 0, 1, 0x10, 0),
            note(2, 0, 300, 0, 0, 2, 0x10, 0),
        ]),
        1,
        0,
    )
    .expect("synthetic runtime");

    assert_eq!(runtime.spawn_order(), [1, 0, 2]);
}

#[test]
fn runtime_note_exposes_canonical_semantics() {
    let mut chart = tap_chart();
    chart.notes[0].magicnumber = 0x18;
    chart.notes[0].chainnextid = 1;
    chart.notes[1].magicnumber = 0x08;
    chart.notes[1].chainlastid = 0;
    chart.notes[1].source = 0;
    chart.numgeneratednotes = 1;
    let runtime = Runtime::build(&chart, 1, 0).expect("synthetic runtime");
    assert!(runtime.note(0).is_local());
    assert_eq!(runtime.note(0).player_index(), 0);
    assert_eq!(runtime.note(0).chart_side_index(), 0);
    assert_eq!(runtime.note(0).source_index(), None);
    assert!(!runtime.note(1).is_local());
    assert_eq!(runtime.note(1).player_index(), 1);
    assert_eq!(runtime.note(1).chart_side_index(), 1);
    assert_eq!(runtime.note(1).source_index(), Some(0));
    assert!(runtime.note(0).is_chained());
    assert!(runtime.note(0).is_chain_root());
    assert!(!runtime.note(0).is_chain_member());
    assert_eq!(runtime.note(0).chain_last_index(), None);
    assert_eq!(runtime.note(0).chain_next_index(), Some(1));
    assert!(runtime.note(1).is_chained());
    assert!(!runtime.note(1).is_chain_root());
    assert!(runtime.note(1).is_chain_member());
    assert_eq!(runtime.note(1).chain_last_index(), Some(0));
    assert_eq!(runtime.note(1).chain_next_index(), None);
    assert_eq!(runtime.note(0).body_frames(), 0);
    assert!(!runtime.note(0).is_long());
    assert!(!runtime.note(0).is_switch_long());
    assert!(runtime.note(0).switch_segment_on(0));
}

fn switch_chart() -> Chart {
    let mut chart = chart(vec![note(0, 0, 1000, 1000, 4, 0, 0x10, 0)]);
    chart.sopoints = vec![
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
    chart.numsopoints = chart.sopoints.len() as u32;
    chart
}

#[test]
fn runtime_note_body_frames_use_the_canonical_end_rule() {
    let mut chart = chart(vec![
        note(0, 0, 1000, 1000, 1, 0, 0x10, 1000),
        note(1, 0, 1000, 1000, 4, 0, 0x10, 0),
    ]);
    chart.sopoints = vec![rbchart::SoPoint {
        noteid: 1,
        id: 0,
        flags: 0,
        starttime: 2500,
        flytime: 0,
    }];
    chart.numsopoints = 1;
    let runtime = Runtime::build(&chart, 1, 0).expect("synthetic runtime");
    assert!(runtime.note(0).is_long());
    assert!(!runtime.note(0).is_switch_long());
    assert!(runtime.note(1).is_long());
    assert!(runtime.note(1).is_switch_long());
    assert_eq!(runtime.note(0).body_frames(), 60);
    assert_eq!(runtime.note(1).body_frames(), 30);
    assert!(runtime.note(1).switch_segment_on(0));
    assert!(!runtime.note(1).switch_segment_on(30));
}

#[test]
fn switch_point_rounding_keeps_the_tick_at_the_thirty_step_boundary() {
    let mut c = chart(vec![note(0, 0, 1010, 1010, 4, 0, 0x10, 0)]);
    c.sopoints.push(rbchart::SoPoint {
        noteid: 0,
        id: 0,
        flags: 0,
        starttime: 1533,
        flytime: 983,
    });
    c.numsopoints = 1;
    let runtime = Runtime::build(&c, 8, 0).expect("synthetic runtime");
    let switch = runtime.note(0);
    assert_eq!(switch.switch_points, [30]);
    assert_eq!(switch.switch_markers[0].offset, 29);
    assert_eq!(switch.finish_slot_frame(), 149);
    assert_eq!(switch.judgement_units(), 3);
    let mut sim = Sim::new_autoplay(runtime, 0);
    for _ in 0..151 {
        sim.step(&[]).expect("autoplay step");
    }
    assert_eq!(sim.players()[0].no_miss_frame, Some(150));
}

fn switch_sim() -> (Sim, i32, [i32; 2]) {
    let runtime = Runtime::build(&switch_chart(), 8, 0).expect("synthetic runtime");
    let arrival = runtime.note(0).arrival();
    let points = [
        runtime.note(0).switch_points[0],
        runtime.note(0).switch_points[1],
    ];
    (
        Sim::new(runtime, -10, Box::new(OnTimeOpponent)),
        arrival,
        points,
    )
}

fn actor_touch(sim: &Sim, is_new: bool) -> Touch {
    // The note pins at the target point after arrival, so the input rectangle never moves;
    // using a dead actor's last position keeps generating valid touches.
    let actor = sim
        .actors()
        .iter()
        .find(|actor| actor.note_index == 0)
        .expect("switch actor");
    if is_new {
        Touch::new_press(actor.x, actor.y)
    } else {
        Touch::hold(actor.x, actor.y)
    }
}

fn step_switch(sim: &mut Sim, contact: Option<bool>) {
    let touches = contact.map(|is_new| actor_touch(sim, is_new));
    sim.step(touches.as_slice()).expect("switch step");
}

fn hit_switch_head(sim: &mut Sim, arrival: i32) {
    while sim.frame() < arrival - 1 {
        sim.step(&[]).expect("simulation step");
    }
    let touch = actor_touch(sim, true);
    sim.step(&[touch]).expect("switch press");
}

/// Run to `frame - 1`, read the actor's pixel, then step `frame` with a press at that pixel.
fn press_at(sim: &mut Sim, note_index: usize, frame: i32) -> Option<Grade> {
    while sim.frame() < frame - 1 {
        sim.step(&[]).expect("simulation step");
    }
    let pos = sim
        .actors()
        .iter()
        .find(|a| a.note_index == note_index && a.alive)
        .map(|a| (a.x, a.y))?;
    sim.step(&[Touch::new_press(pos.0, pos.1)]).expect("press");
    sim.log()
        .events()
        .iter()
        .find(|e| e.player == 0 && e.note_index == note_index)
        .map(|e| e.grade)
}

#[test]
fn dual_upper_half_objects_are_touchable_with_the_mirrored_window() {
    // Dual play routes chart side 0 to the upper screen half. The upper judgement window is the
    // vertical mirror of the measured lower one (product extension): the mirrored earliest-hit
    // gate is 326 = 1098 + 204 - 976. An on-time press at the object's own pixel must hit, and
    // a press before the gate must not claim the object.
    let runtime = Runtime::build(&tap_chart(), 1, 2).expect("synthetic runtime");
    assert_eq!(runtime.note(0).side, 0, "note 0 is the upper-half object");
    assert_eq!(runtime.note(0).route_side, 0);
    let mut sim = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));

    // Press before the mirrored gate (object still below y = 326): no hit may be recorded. The
    // object spawns at frame 60 at entry y = 1026 and crosses the gate around frame 111, so
    // frame 80 (y ≈ 752) is safely below it.
    while sim.frame() < 80 {
        sim.step(&[]).expect("simulation step");
    }
    let pos = sim
        .actors()
        .iter()
        .find(|a| a.note_index == 0 && a.alive)
        .map(|a| (a.x, a.y))
        .expect("upper actor flying");
    assert!(
        pos.1 > 326,
        "at frame 80 the object is still below the gate, got y {}",
        pos.1
    );
    sim.step(&[Touch::new_press(pos.0, pos.1)]).expect("press");
    assert!(
        sim.log()
            .events()
            .iter()
            .all(|e| !(e.player == 0 && e.note_index == 0 && e.kind == EventKind::Hit)),
        "a press before the mirrored gate must not hit"
    );

    // On-time press at frame 120 (arrival): hits, and JUST like the lower half.
    let runtime2 = Runtime::build(&tap_chart(), 1, 2).expect("synthetic runtime");
    let mut sim2 = Sim::new(runtime2, -10, Box::new(OnTimeOpponent));
    let grade = press_at(&mut sim2, 0, 120).expect("upper object judged in dual");
    assert_eq!(grade, Grade::Just);
    // The lower-half object of the same chart hits the same way.
    let grade_lo = press_at(&mut sim2, 1, 120).expect("lower object judged in dual");
    assert_eq!(grade_lo, Grade::Just);
}

#[test]
fn on_time_press_is_just_and_deterministic() {
    let runtime = Runtime::build(&tap_chart(), 1, 0).expect("synthetic runtime");
    let mut a = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));
    let mut b = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    // arrival = trunc(2000 ms * 60/1000) = 120
    let grade = press_at(&mut a, 0, 120).expect("judged");
    assert_eq!(grade, Grade::Just);
    let grade_b = press_at(&mut b, 0, 120).expect("judged");
    assert_eq!(grade_b, Grade::Just);

    // Same inputs, same log, same hash.
    for _ in 0..200 {
        a.step(&[]).expect("simulation step");
        b.step(&[]).expect("simulation step");
    }
    assert_eq!(a.log().to_text(), b.log().to_text());
    assert_eq!(a.log().hash(), b.log().hash());
    assert!(!a.log().to_text().is_empty());
    // A different log has a different hash in practice.
    let mut c = Sim::new(
        Runtime::build(&tap_chart(), 1, 0).expect("synthetic runtime"),
        -10,
        Box::new(OnTimeOpponent),
    );
    for _ in 0..400 {
        c.step(&[]).expect("simulation step");
    }
    assert_ne!(a.log().hash(), c.log().hash());
}

#[test]
fn source_hit_spawns_reflection_child_at_target_and_child_flies_immediately() {
    // Captured on the MEDIUM chart: source tap 355 was hit at c0 = 3 and its reflection child
    // 368 appeared in a different pool slot at the source's target point with c0 = 128, already
    // flying (no source waiting beat). The child carries `magic = 0x24`, so `magic & 0x10` is
    // clear; only the chart-scheduled source may wait.
    let mut notes = vec![
        note(0, 0, 1000, 1000, 0, 0, 0x10, 0),
        note(1, 0, 2000, 2000, 0, 6, 0x04, 0),
    ];
    notes[0].reflectnotes = vec![1];
    notes[0].numreflectnotes = 1;
    notes[1].source = 0;
    let runtime = Runtime::build(&chart(notes), 7, 0).expect("synthetic runtime");
    assert!(runtime.note(0).is_source);
    assert!(!runtime.note(1).is_source);

    let mut sim = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));
    while sim.frame() < 119 {
        sim.step(&[]).expect("simulation step");
    }
    let (press, target) = sim
        .actors()
        .iter()
        .find(|a| a.note_index == 0 && a.alive)
        .map(|a| ((a.x, a.y), a.target_point().expect("source target exists")))
        .expect("source tap flying");
    sim.step(&[Touch::new_press(press.0, press.1)])
        .expect("press");

    let source = sim
        .actors()
        .iter()
        .find(|a| a.note_index == 0)
        .expect("source actor");
    assert!(!source.alive, "the judged source disappears");
    assert!(source.head_done);
    let child = sim
        .actors()
        .iter()
        .find(|a| a.note_index == 1)
        .expect("reflection child spawned");
    assert!(
        !child.waiting,
        "a reflection child must not enter source waiting"
    );
    assert_eq!(
        (child.x, child.y),
        target,
        "child starts at the source target"
    );
    assert_eq!(child.c0, runtime.note(1).fly_frames);

    let entry = (child.x, child.y);
    let c0 = child.c0;
    sim.step(&[]).expect("simulation step");
    let child = sim
        .actors()
        .iter()
        .find(|a| a.note_index == 1)
        .expect("reflection child still alive");
    assert!(!child.waiting);
    assert_eq!(child.c0, c0 - 1);
    assert_ne!(
        (child.x, child.y),
        entry,
        "the child moves on the next step"
    );
    assert_eq!(
        sim.actors().iter().filter(|a| a.note_index == 1).count(),
        1,
        "the child is spawned exactly once"
    );
    assert_eq!(
        sim.log()
            .events()
            .iter()
            .filter(|e| e.note_index == 0 && e.kind == EventKind::Hit)
            .count(),
        1,
        "the source is judged exactly once"
    );
}

#[test]
fn rival_just_reflec_toggle_controls_cpu_action_not_note_visibility() {
    let mut source = note(0, 1, 1000, 1000, 0, 0, 0x10, 0);
    source.reflectnotes = vec![1, 2];
    source.numreflectnotes = 2;
    let mut target = note(1, 0, 2000, 2000, 0, 6, 0x04, 0);
    target.source = 0;
    let mut rival_target = note(2, 1, 2000, 2000, 0, 6, 0x04, 0);
    rival_target.source = 0;
    let runtime = Runtime::build(&chart(vec![source, target, rival_target]), 7, 0)
        .expect("synthetic rival-reflection runtime");
    let mut enabled = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));
    let mut disabled = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    disabled.set_opponent_just_reflec(false);

    while enabled.frame() < 120 {
        enabled.step(&[]).expect("enabled simulation step");
        disabled.step(&[]).expect("disabled simulation step");
    }

    assert!(enabled.actors().iter().any(|actor| actor.note_index == 1));
    assert!(disabled.actors().iter().any(|actor| actor.note_index == 1));
    assert!(enabled.actors().iter().any(|actor| actor.note_index == 2));
    assert!(disabled.actors().iter().any(|actor| actor.note_index == 2));
    while enabled.frame() < 260 {
        enabled.step(&[]).expect("enabled simulation step");
        disabled.step(&[]).expect("disabled simulation step");
    }
    assert!(enabled
        .log()
        .events()
        .iter()
        .any(|event| event.note_index == 2 && event.kind == EventKind::Hit));
    assert!(disabled
        .log()
        .events()
        .iter()
        .any(|event| event.note_index == 2 && event.kind == EventKind::AutoMiss));
    assert!(enabled
        .log()
        .events()
        .iter()
        .any(|event| event.note_index == 0));
    assert!(disabled
        .log()
        .events()
        .iter()
        .any(|event| event.note_index == 0));
}

#[test]
fn opponent_level_changes_only_cpu_outcomes_not_spawned_notes() {
    let mut notes = Vec::new();
    for index in 0..10i32 {
        notes.push(note(index as u16, 0, 1000 + index * 100, 1000, 0, 0, 0, 0));
    }
    for index in 0..80i32 {
        notes.push(note(
            10 + index as u16,
            1,
            1000 + index * 100,
            1000,
            0,
            0,
            0,
            0,
        ));
    }
    let runtime = Runtime::build(&chart(notes), 7, 0).expect("mixed-side runtime");
    let mut weak = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));
    let mut strong = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    weak.set_opponent_level(1);
    strong.set_opponent_level(10);
    while weak.frame() < 800 {
        weak.step(&[]).expect("weak CPU step");
        strong.step(&[]).expect("strong CPU step");
    }
    assert_eq!(weak.actors().len(), strong.actors().len());
    assert_eq!(weak.players()[0].counters, strong.players()[0].counters);
    assert_ne!(weak.players()[1].counters, strong.players()[1].counters);
    assert_eq!(strong.players()[1].counters[Grade::Just.index()], 80);
}

#[test]
fn missed_sources_still_spawn_all_reflection_descendants() {
    struct AlwaysSkip;
    impl OpponentPolicy for AlwaysSkip {
        fn decide(&mut self, _note: &RuntimeNote) -> OpponentOutcome {
            OpponentOutcome::Skip
        }
    }

    let mut notes = vec![
        note(0, 1, 1000, 1000, 0, 0, 0x10, 0),
        note(1, 0, 2000, 2000, 0, 4, 0x04, 0),
        note(2, 1, 3000, 2000, 0, 1, 0x04, 0),
        note(3, 0, 4000, 2000, 0, 5, 0x04, 0),
    ];
    notes[0].reflectnotes = vec![1];
    notes[0].numreflectnotes = 1;
    notes[1].source = 0;
    notes[1].reflectnotes = vec![2];
    notes[1].numreflectnotes = 1;
    notes[2].source = 1;
    notes[2].reflectnotes = vec![3];
    notes[2].numreflectnotes = 1;
    notes[3].source = 2;
    let runtime = Runtime::build(&chart(notes), 7, 0).expect("reflection chain runtime");
    let mut sim = Sim::new(runtime, -10, Box::new(AlwaysSkip));
    for _ in 0..800 {
        sim.step(&[]).expect("simulation step");
    }
    let spawned: std::collections::BTreeSet<usize> =
        sim.actors().iter().map(|actor| actor.note_index).collect();
    for index in 0..4 {
        assert!(
            spawned.contains(&index),
            "reflection chain note {index} must spawn even when its source misses"
        );
    }
}

#[test]
fn missed_long_heads_still_spawn_reflection_children_on_both_sides() {
    struct AlwaysSkip;
    impl OpponentPolicy for AlwaysSkip {
        fn decide(&mut self, _note: &RuntimeNote) -> OpponentOutcome {
            OpponentOutcome::Skip
        }
    }

    let mut notes = vec![
        note(0, 0, 1000, 1000, 1, 0, 0x10, 1000),
        note(1, 0, 2000, 2000, 0, 4, 0x04, 0),
        note(2, 1, 1000, 1000, 1, 2, 0x10, 1000),
        note(3, 0, 2000, 2000, 0, 5, 0x04, 0),
    ];
    notes[0].reflectnotes = vec![1];
    notes[0].numreflectnotes = 1;
    notes[1].source = 0;
    notes[2].reflectnotes = vec![3];
    notes[2].numreflectnotes = 1;
    notes[3].source = 2;
    let runtime = Runtime::build(&chart(notes), 7, 0).expect("long reflection runtime");
    let mut sim = Sim::new(runtime, -10, Box::new(AlwaysSkip));
    for _ in 0..900 {
        sim.step(&[]).expect("simulation step");
    }
    let spawned: std::collections::BTreeSet<usize> =
        sim.actors().iter().map(|actor| actor.note_index).collect();
    for index in 0..4 {
        assert!(
            spawned.contains(&index),
            "long reflection child {index} must spawn after a missed head"
        );
    }
}

#[test]
fn reflection_entries_follow_the_hi_speed_target_slots() {
    // The route builder copies a reflected object's entry from the source object's target
    // point. Both halves compute that point through /, so the upper
    // target recedes with e4c while the lower target stays on the local judgement line.
    let mut notes = vec![
        note(0, 1, 0, 1000, 0, 6, 0x10, 0),
        note(1, 1, 500, 1000, 0, 6, 0x04, 0),
        note(2, 0, 0, 1000, 0, 3, 0x10, 0),
        note(3, 0, 500, 1000, 0, 3, 0x04, 0),
    ];
    notes[0].reflectnotes = vec![1];
    notes[0].numreflectnotes = 1;
    notes[1].source = 0;
    notes[2].reflectnotes = vec![3];
    notes[2].numreflectnotes = 1;
    notes[3].source = 2;

    let runtime =
        Runtime::build_with_speed(&chart(notes.clone()), 7, 0, 2.0).expect("synthetic runtime");
    let upper_source = runtime
        .note(0)
        .target_point()
        .expect("source target exists");
    let upper_child = runtime.note(1);
    assert_eq!(upper_source.1, 204 - 894);
    assert_eq!(upper_child.entry, upper_source);

    let lower_source = runtime
        .note(2)
        .target_point()
        .expect("source target exists");
    let lower_child = runtime.note(3);
    assert_eq!(lower_source.1, 1098);
    assert_eq!(lower_child.entry, lower_source);

    // At x1 the same reflected entries use the arcade target lines; this pins that the
    // loader really reads the source target rather than a hard-coded entry lane.
    let arcade = Runtime::build(&chart(notes), 7, 0).expect("synthetic runtime");
    assert_eq!(
        arcade.note(1).entry,
        arcade.note(0).target_point().expect("source target exists")
    );
    assert_eq!(
        arcade.note(3).entry,
        arcade.note(2).target_point().expect("source target exists")
    );
    assert_eq!(arcade.note(1).entry.1, 204);
    assert_eq!(arcade.note(3).entry.1, 1098);
}

#[test]
fn grade_follows_the_c0_window() {
    // Arrival step 120. The judgement at frame F uses the state after frame F-1, so a press at
    // 120 is judged at c0 = 1 (JUST) and one at 116 at c0 = 5 (GREAT).
    let runtime = Runtime::build(&tap_chart(), 1, 0).expect("synthetic runtime");
    let mut sim = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));
    assert_eq!(press_at(&mut sim, 0, 116).unwrap(), Grade::Great);
    // Earlier than that the fast synthetic flight is still below `y = 976` and cannot be hit at
    // all (the y gate is verified against the real game by the probe taps at c0 = +15/+16).
    let mut sim = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));
    assert_eq!(press_at(&mut sim, 0, 114), None);
    // No press -> MISS when the object passes the line, and the counter records it.
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    for _ in 0..400 {
        sim.step(&[]).expect("simulation step");
    }
    let local = &sim.players()[0];
    assert_eq!(local.counters[4], 1, "one MISS");
    assert_eq!(local.buckets[0], 1, "MISS goes to bucket 0");
}

#[test]
fn a_press_claims_only_one_object() {
    // Two local objects with the same arrival and lane: one press can only judge one of them.
    let c = chart(vec![
        note(0, 0, 1000, 1000, 0, 0, 0x10, 0),
        note(1, 0, 1000, 1000, 0, 0, 0x10, 0),
    ]);
    let runtime = Runtime::build(&c, 2, 0).expect("synthetic runtime");
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    press_at(&mut sim, 0, 120);
    for _ in 0..300 {
        sim.step(&[]).expect("simulation step");
    }
    let local = &sim.players()[0];
    assert_eq!(local.counters[0], 1, "one JUST");
    assert_eq!(local.counters[4], 1, "the other object misses");
}

#[test]
fn external_opponent_outcomes_are_used() {
    #[derive(Default)]
    struct Scripted {
        outcomes: std::collections::HashMap<u16, Grade>,
    }
    impl OpponentPolicy for Scripted {
        fn decide(&mut self, note: &RuntimeNote) -> OpponentOutcome {
            OpponentOutcome::Hit {
                grade: *self.outcomes.get(&note.id).unwrap_or(&Grade::Just),
                offset: 0,
            }
        }
    }
    let runtime = Runtime::build(&tap_chart(), 3, 0).expect("synthetic runtime");
    let mut scripted = Scripted::default();
    scripted.outcomes.insert(1, Grade::Good);
    let mut sim = Sim::new(runtime, -10, Box::new(scripted));
    for _ in 0..400 {
        sim.step(&[]).expect("simulation step");
    }
    let opponent = &sim.players()[1];
    assert_eq!(opponent.counters[2], 1, "opponent GOOD");
    assert_eq!(
        sim.log().events().iter().filter(|e| e.player == 1).count(),
        1
    );
}

#[test]
fn untouched_long_note_records_head_ticks_and_tail() {
    // One local long note of 1000 ms (60 steps) with nobody touching it (/: a missed
    // head turns every body tick and the tail into a MISS).
    let c = chart(vec![note(0, 0, 1000, 1000, 1, 0, 0x10, 1000)]);
    let runtime = Runtime::build(&c, 6, 0).expect("synthetic runtime");
    assert_eq!(runtime.note(0).judgement_units(), 6);
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    for _ in 0..300 {
        sim.step(&[]).expect("simulation step");
    }
    let local = &sim.players()[0];
    // head MISS + 4 hold-tick MISSes + tail MISS
    assert_eq!(local.counters[4], 6);
    assert_eq!(local.long_events, 5, "ticks and tail bump +0x14");
    assert_eq!(local.gauge, 0, "long-note misses do not move the gauge");
    let counts: std::collections::HashMap<&str, usize> =
        sim.log().events().iter().filter(|e| e.player == 0).fold(
            std::collections::HashMap::new(),
            |mut m, e| {
                *m.entry(e.kind.as_str()).or_default() += 1;
                m
            },
        );
    assert_eq!(counts.get("head-miss"), Some(&1));
    assert_eq!(counts.get("tick-miss"), Some(&4));
    assert_eq!(counts.get("tail-miss"), Some(&1));
}

#[test]
fn hit_but_released_long_note_silently_drops_ticks_and_misses_the_tail() {
    // two-source verified: with the head hit but the body not held, tick events are
    // discarded — no MISS, no score — and only the tail records the single body MISS.
    let c = chart(vec![note(0, 0, 1000, 1000, 1, 0, 0x10, 1000)]);
    let runtime = Runtime::build(&c, 6, 0).expect("synthetic runtime");
    let arrival = runtime.note(0).arrival();
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    while sim.frame() < arrival - 1 {
        sim.step(&[]).expect("simulation step");
    }
    let (x, y) = sim
        .actors()
        .iter()
        .find(|a| a.note_index == 0)
        .map(|a| (a.x, a.y))
        .expect("long actor");
    sim.step(&[Touch::new_press(x, y)]).expect("press");
    // Hold for 30 frames (the ticks at body frame 15/25 both pass), then release.
    for _ in 0..30 {
        sim.step(&[Touch::hold(x, y)]).expect("hold");
    }
    for _ in 0..80 {
        sim.step(&[]).expect("simulation step");
    }
    let counts: std::collections::HashMap<&str, usize> =
        sim.log().events().iter().filter(|e| e.player == 0).fold(
            std::collections::HashMap::new(),
            |mut m, e| {
                *m.entry(e.kind.as_str()).or_default() += 1;
                m
            },
        );
    assert_eq!(counts.get("hit"), Some(&1));
    assert_eq!(
        counts.get("tick-keep"),
        Some(&2),
        "the two ticks before the release"
    );
    assert!(
        !counts.contains_key("tick-miss"),
        "unheld ticks are discarded: {counts:?}"
    );
    assert!(!counts.contains_key("tail-keep"));
    assert_eq!(counts.get("tail-miss"), Some(&1));
}

#[test]
fn long_note_pins_at_the_target_after_arrival() {
    // Sampler evidence: a long note's head stops at the target point on the step
    // its c0 reaches 0 and stays there — hit or not — until the body ends. The reference
    // implementation (its long-note rendering holds the head at the slot) reads the same rule.
    let c = chart(vec![note(0, 0, 1000, 1000, 1, 0, 0x10, 1000)]);
    let runtime = Runtime::build(&c, 6, 0).expect("synthetic runtime");
    let arrival = runtime.note(0).arrival();
    let target = runtime
        .note(0)
        .target_point()
        .expect("source target exists");
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    while sim.frame() < arrival - 2 {
        sim.step(&[]).expect("simulation step");
    }
    let before = sim
        .actors()
        .iter()
        .find(|a| a.note_index == 0)
        .map(|a| (a.x, a.y, a.pinned))
        .expect("long actor before arrival");
    assert!(!before.2, "not pinned before arrival");
    assert_ne!((before.0, before.1), target, "still in flight");
    // One local note: never hit, so it lives until the tail MISS (c0 = -(lol + 6)).
    let mut positions = Vec::new();
    for _ in 0..50 {
        sim.step(&[]).expect("simulation step");
        if let Some(a) = sim.actors().iter().find(|a| a.note_index == 0 && a.alive) {
            positions.push((a.c0, a.x, a.y, a.pinned));
        }
    }
    assert!(!positions.is_empty());
    for (c0, x, y, pinned) in &positions {
        if *c0 <= 0 {
            assert!(pinned, "c0 {c0}: pinned after arrival");
            assert_eq!((*x, *y), target, "c0 {c0}: frozen at the target point");
        }
    }
}

#[test]
fn tap_objects_do_not_pin_after_arrival() {
    // The pin rule is exclusive to long bodies: a missed tap keeps flying past the line until
    // it leaves the field.
    let runtime = Runtime::build(&tap_chart(), 1, 0).expect("synthetic runtime");
    let arrival = runtime.note(0).arrival();
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    let mut ys = Vec::new();
    while sim.frame() < arrival + 30 {
        sim.step(&[]).expect("simulation step");
        if let Some(a) = sim.actors().iter().find(|a| a.note_index == 0 && a.alive) {
            ys.push((a.c0, a.y, a.pinned));
        }
    }
    assert!(
        ys.iter().any(|(c0, _, _)| *c0 < 0),
        "missed tap lives past arrival"
    );
    assert!(ys.iter().all(|(_, _, pinned)| !pinned));
    let post: Vec<i32> = ys
        .iter()
        .filter(|(c0, _, _)| *c0 < 0)
        .map(|(_, y, _)| *y)
        .collect();
    assert!(
        post.windows(2).all(|w| w[1] > w[0]),
        "the tap keeps moving past the line: {post:?}"
    );
}

#[test]
fn end_bonus_is_added_once() {
    let runtime = Runtime::build(&tap_chart(), 7, 0).expect("synthetic runtime");
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    assert!(press_at(&mut sim, 0, 120).is_some());
    for _ in 0..300 {
        sim.step(&[]).expect("simulation step");
    }
    let before = sim.players()[0].score;
    assert_eq!(before, 6, "one JUST");
    assert_eq!(sim.players()[0].score_target(), 56);
    assert_eq!(sim.units(0), 1);
    let bonus = sim.finalize();
    assert_eq!(bonus[0], 50, "min(50, max_combo * 50 / units)");
    assert_eq!(sim.players()[0].score, 56);
    // Finalizing twice does not pay twice.
    assert_eq!(sim.finalize(), [0, 0]);
    assert_eq!(sim.players()[0].score, 56);
    assert_eq!(sim.players()[0].score_target(), 56);
}

#[test]
fn log_text_is_stable() {
    let runtime = Runtime::build(&tap_chart(), 4, 0).expect("synthetic runtime");
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    press_at(&mut sim, 0, 120);
    for _ in 0..300 {
        sim.step(&[]).expect("simulation step");
    }
    let text = sim.log().to_text();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.iter().all(|l| l.split('\t').count() == 8));
    // FNV-1a 64 of the text, computed independently.
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    assert_eq!(sim.log().hash(), hash);
}

#[test]
fn opponent_is_hidden_and_on_time_by_default() {
    let runtime = Runtime::build(&tap_chart(), 5, 0).expect("synthetic runtime");
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    for _ in 0..400 {
        sim.step(&[]).expect("simulation step");
    }
    // Both sides judged everything: local missed (no input), opponent hit with JUST.
    assert_eq!(sim.players()[0].counters[4], 1);
    assert_eq!(sim.players()[1].counters[0], 1);
    let events: Vec<_> = sim
        .log()
        .events()
        .iter()
        .filter(|e| e.kind == EventKind::Hit)
        .collect();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].player, 1);
    let _ = Kind::Tap;
}

#[test]
fn autoplay_judges_everything_perfectly() {
    // Local tap, opponent tap, a local long note and a local switch long note with two points.
    let mut c = chart(vec![
        note(0, 0, 1000, 1000, 0, 0, 0x10, 0),
        note(1, 1, 1000, 1000, 0, 0, 0x10, 0),
        note(2, 0, 1000, 1000, 1, 0, 0x10, 1000),
        note(3, 0, 1000, 1000, 4, 0, 0x10, 0),
    ]);
    c.sopoints = vec![
        rbchart::SoPoint {
            noteid: 3,
            id: 0,
            flags: 0,
            starttime: 2500,
            flytime: 0,
        },
        rbchart::SoPoint {
            noteid: 3,
            id: 1,
            flags: 0,
            starttime: 3500,
            flytime: 0,
        },
    ];
    c.numsopoints = 2;

    let runtime = Runtime::build(&c, 11, 0).expect("synthetic runtime");
    assert_eq!(runtime.note(3).judgement_units(), 8);
    let mut sim = Sim::new_autoplay(runtime, -10);
    for _ in 0..600 {
        sim.step(&[]).expect("simulation step");
    }

    let local = &sim.players()[0];
    let opponent = &sim.players()[1];
    assert_eq!(local.counters[4], 0, "autoplay never misses");
    assert_eq!(opponent.counters[4], 0, "the opponent never misses");
    assert_eq!(opponent.counters[0], 1, "the opponent tap is JUST");
    // Local JUSTs: tap + long head + switch head + 2 graded switch points = 5. KEEPs: 4 long
    // ticks + long tail + 5 segment-relative switch ticks (1 + 4 across the two segments).
    assert_eq!(
        local.counters[0], 5,
        "three local heads and two points, all JUST"
    );
    assert_eq!(local.counters[3], 10, "every hold body event is kept");
    assert_eq!(local.score, 5 * 6 + 10, "JUST = 6, KEEP = 1");
    assert_eq!(local.no_miss_frame, Some(210), "final switch point");
    assert!(sim
        .log()
        .events()
        .iter()
        .all(|e| e.kind != EventKind::AutoMiss && e.grade != Grade::Miss));

    let mut kinds: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for e in sim.log().events() {
        *kinds.entry(e.kind.as_str()).or_default() += 1;
    }
    assert_eq!(kinds.get("hit"), Some(&4));
    assert_eq!(kinds.get("tick-keep"), Some(&9));
    assert_eq!(kinds.get("point-keep"), Some(&2));
    assert_eq!(
        kinds.get("tail-keep"),
        Some(&1),
        "only the ordinary long has a tail"
    );
    assert!(!kinds.contains_key("tail-miss"));
}

#[test]
fn missed_switch_head_needs_contact_before_a_release_can_light_it() {
    let (mut sim, arrival, points) = switch_sim();
    while sim.frame() < arrival + points[0] + 12 {
        sim.step(&[]).expect("simulation step");
    }
    let state = &sim
        .actors()
        .iter()
        .find(|a| a.note_index == 0)
        .unwrap()
        .long;
    assert_eq!(state.switch_light_frame, None);
    assert_eq!(state.switch_off_frame, Some(arrival + points[0] + 12));
    while sim.frame() < arrival + points[1] - 1 {
        sim.step(&[]).expect("simulation step");
    }
    step_switch(&mut sim, Some(true));
    let points: Vec<_> = sim
        .log()
        .events()
        .iter()
        .filter_map(|e| match e.kind {
            EventKind::PointKeep | EventKind::PointMiss => Some(e.kind),
            _ => None,
        })
        .collect();
    assert_eq!(points, [EventKind::PointMiss, EventKind::PointKeep]);
}

#[test]
fn untouched_switch_records_both_missed_points_through_the_last_timeout() {
    let (mut sim, arrival, points) = switch_sim();
    while sim.frame() < arrival + points[1] + 20 {
        sim.step(&[]).expect("simulation step");
    }
    let missed: Vec<_> = sim
        .log()
        .events()
        .iter()
        .filter(|e| e.kind == EventKind::PointMiss)
        .map(|e| e.frame)
        .collect();
    assert_eq!(missed, points.map(|offset| arrival + offset + 12));
    assert!(sim.log().events().iter().all(|e| e.grade == Grade::Miss));
    assert!(!sim.actors().iter().any(|a| a.alive));
}

#[test]
fn missed_switch_head_stays_dark_when_a_held_finger_slides_in() {
    let (mut sim, arrival, points) = switch_sim();
    while sim.frame() < arrival + 12 {
        sim.step(&[]).expect("simulation step");
    }
    while sim.frame() < arrival + points[0] - 1 {
        step_switch(&mut sim, Some(false));
    }
    assert_eq!(sim.actors()[0].long.switch_light_frame, None);
    while sim.frame() < arrival + points[0] + 12 {
        sim.step(&[]).expect("simulation step");
    }
    assert_eq!(
        sim.log().events().last().unwrap().kind,
        EventKind::PointMiss
    );
}

#[test]
fn overlapping_switches_claim_a_new_press_only_once() {
    let mut chart = switch_chart();
    let mut other = chart.notes[0].clone();
    other.id = 1;
    chart.notes.push(other);
    chart.numnotes += 1;
    chart.numgeneratednotes += 1;
    for mut point in chart.sopoints.clone() {
        point.noteid = 1;
        chart.sopoints.push(point);
    }
    chart.numsopoints = chart.sopoints.len() as u32;
    let runtime = Runtime::build(&chart, 8, 0).expect("synthetic runtime");
    let arrival = runtime.note(0).arrival();
    let due = arrival + runtime.note(0).switch_points[1];
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    while sim.frame() < due - 1 {
        sim.step(&[]).expect("simulation step");
    }
    let touch = actor_touch(&sim, true);
    assert!(sim
        .actors()
        .iter()
        .all(|actor| (actor.x, actor.y) == (touch.x, touch.y)));
    sim.step(&[touch]).expect("switch press");
    while sim.frame() < due + 12 {
        sim.step(&[]).expect("simulation step");
    }
    let final_points: Vec<_> = sim
        .log()
        .events()
        .iter()
        .filter(|e| e.frame >= due)
        .map(|e| (e.frame, e.kind))
        .collect();
    assert_eq!(
        final_points,
        [
            (due, EventKind::PointKeep),
            (due + 12, EventKind::PointMiss)
        ]
    );
}

#[test]
fn missed_switch_head_can_recover_the_first_hold_tick() {
    let (mut sim, arrival, _) = switch_sim();
    while sim.frame() < arrival + 12 {
        sim.step(&[]).expect("simulation step");
    }
    step_switch(&mut sim, Some(true));
    while sim.frame() < arrival + 15 {
        step_switch(&mut sim, Some(false));
    }
    let events: Vec<_> = sim
        .log()
        .events()
        .iter()
        .map(|e| (e.kind, e.grade))
        .collect();
    assert_eq!(
        events,
        [
            (EventKind::HeadMiss, Grade::Miss),
            (EventKind::TickKeep, Grade::Keep)
        ]
    );
}

#[test]
fn switch_contact_extinguishes_on_the_sixth_absent_step_and_can_restart() {
    let (mut sim, arrival, points) = switch_sim();
    hit_switch_head(&mut sim, arrival);
    for gap in 1..=6 {
        sim.step(&[]).expect("simulation step");
        let state = &sim
            .actors()
            .iter()
            .find(|a| a.note_index == 0)
            .unwrap()
            .long;
        assert_eq!(state.switch_off_frame, (gap == 6).then_some(arrival + 6));
    }
    step_switch(&mut sim, Some(true));
    let state = &sim
        .actors()
        .iter()
        .find(|a| a.note_index == 0)
        .unwrap()
        .long;
    assert_eq!(state.switch_light_frame, Some(arrival + 7));
    while sim.frame() < arrival + points[0] - 1 {
        step_switch(&mut sim, Some(false));
    }
    sim.step(&[]).expect("simulation step");
    assert_eq!(
        sim.log().events().last().unwrap().kind,
        EventKind::PointKeep
    );
}

#[test]
fn switch_continuous_contact_misses_the_first_release_point() {
    // Holding through the first switch point never produces the required release: the point is
    // unperformed and ends the body with one terminal miss at due + 9
    // (research/switchlong-judgement-model.md).
    let (mut sim, arrival, points) = switch_sim();
    hit_switch_head(&mut sim, arrival);

    let miss_frame = arrival + points[1] + 10;
    while sim.frame() < miss_frame + 5 {
        step_switch(&mut sim, Some(false));
    }

    let point_misses = sim
        .log()
        .events()
        .iter()
        .filter(|event| event.note_index == 0 && event.kind == EventKind::PointMiss)
        .count();
    // a missed point does not end the body — holding through everything misses both
    // points (no release, no new press), and the final point completes the object.
    assert_eq!(point_misses, 2, "every unperformed point is a miss");
    assert!(!sim
        .log()
        .events()
        .iter()
        .any(|event| event.note_index == 0 && event.kind == EventKind::PointKeep));
    // The following press phase is dark and its due tick records a miss.
    assert!(sim
        .log()
        .events()
        .iter()
        .any(|event| event.note_index == 0 && event.kind == EventKind::TickMiss));
}

#[test]
fn switch_release_ignores_a_press_on_an_adjacent_note() {
    let (mut sim, arrival, points) = switch_sim();
    hit_switch_head(&mut sim, arrival);

    let first_point = arrival + points[0];
    while sim.frame() < first_point - 1 {
        step_switch(&mut sim, Some(false));
    }
    let actor = sim
        .actors()
        .iter()
        .find(|actor| actor.note_index == 0)
        .expect("switch actor");
    let adjacent = Touch::new_press(actor.x + 96, actor.y);
    sim.step(&[adjacent]).expect("adjacent note press");

    let release = sim
        .log()
        .events()
        .iter()
        .rev()
        .find(|event| event.note_index == 0 && event.kind == EventKind::PointKeep)
        .expect("release point kept");
    assert_eq!(release.grade, Grade::Just);
    assert_eq!(release.c0, 0);
}

#[test]
fn switch_on_phase_hold_keeps_the_full_touch_rectangle() {
    let (mut sim, arrival, points) = switch_sim();
    hit_switch_head(&mut sim, arrival);

    let actor = sim
        .actors()
        .iter()
        .find(|actor| actor.note_index == 0)
        .expect("switch actor");
    let wide_hold = Touch::hold(actor.x + 96, actor.y);
    let center_hold = Touch::hold(actor.x, actor.y);
    let first_point = arrival + points[0];
    while sim.frame() < first_point - 12 {
        sim.step(&[wide_hold]).expect("hold during ON phase");
    }
    let state = &sim
        .actors()
        .iter()
        .find(|actor| actor.note_index == 0)
        .expect("switch actor")
        .long;
    assert_eq!(state.switch_off_frame, None);
    assert!(state.switch_lit_since().is_some());

    while sim.frame() < first_point - 1 {
        sim.step(&[center_hold])
            .expect("move hold to switch center");
    }
    sim.step(&[]).expect("release on the first point");
    let release = sim
        .log()
        .events()
        .iter()
        .rev()
        .find(|event| event.note_index == 0 && event.kind == EventKind::PointKeep)
        .expect("release point kept");
    assert_eq!(release.grade, Grade::Just);
}

#[test]
fn switch_off_phase_contact_uses_the_compact_footprint() {
    let (mut sim, arrival, points) = switch_sim();
    hit_switch_head(&mut sim, arrival);

    let first_point = arrival + points[0];
    while sim.frame() < first_point - 1 {
        step_switch(&mut sim, Some(false));
    }
    sim.step(&[]).expect("release on the first point");

    let actor = sim
        .actors()
        .iter()
        .find(|actor| actor.note_index == 0)
        .expect("switch actor");
    let wide_hold = Touch::hold(actor.x + 96, actor.y);
    let compact_hold = Touch::hold(actor.x, actor.y);
    for _ in 0..10 {
        sim.step(&[wide_hold])
            .expect("hold outside compact footprint");
        let state = &sim
            .actors()
            .iter()
            .find(|actor| actor.note_index == 0)
            .expect("switch actor")
            .long;
        assert_eq!(state.switch_off_frame, None);
    }

    sim.step(&[compact_hold])
        .expect("hold on the compact footprint");
    let state = &sim
        .actors()
        .iter()
        .find(|actor| actor.note_index == 0)
        .expect("switch actor")
        .long;
    assert_eq!(state.switch_off_frame, Some(sim.frame()));
}

#[test]
fn switch_release_then_press_performs_both_points_and_ends_the_note() {
    // Chart fixture: note arrives at `arrival`, points 30/60 frames later. The head press is
    // transition 0, so point 0 is a release and point 1 a new press. Both performed on time are
    // JUST, and the second (final) point completes the whole object — lolength is 0 for every
    // shipped switch long, so no tail event exists.
    let (mut sim, arrival, points) = switch_sim();
    hit_switch_head(&mut sim, arrival);

    let first_point = arrival + points[0];
    // Hold through the head, release exactly on the first point's frame.
    while sim.frame() < first_point - 1 {
        step_switch(&mut sim, Some(false));
    }
    step_switch(&mut sim, None);

    let second_point = arrival + points[1];
    while sim.frame() < second_point - 1 {
        step_switch(&mut sim, None);
    }
    step_switch(&mut sim, Some(true));

    let point_keeps: Vec<_> = sim
        .log()
        .events()
        .iter()
        .filter(|event| event.note_index == 0 && event.kind == EventKind::PointKeep)
        .collect();
    assert_eq!(point_keeps.len(), 2);
    assert!(
        point_keeps.iter().all(|event| event.grade == Grade::Just),
        "on-time transitions are JUST: {point_keeps:?}"
    );
    assert!(!sim
        .log()
        .events()
        .iter()
        .any(|event| event.note_index == 0 && event.kind == EventKind::PointMiss));
    assert!(!sim.log().events().iter().any(|event| event.note_index == 0
        && matches!(event.kind, EventKind::TailKeep | EventKind::TailMiss)));
    assert!(
        !sim.actors().iter().any(|a| a.note_index == 0 && a.alive),
        "the final point ends the object"
    );
}

#[test]
fn switch_final_press_completes_the_object_without_a_tail_hold() {
    // The user's reported case: the body ends at the final switch point itself. A correct
    // final press must finish the object immediately — there is no extra hold to perform and
    // no way to miss a tail that does not exist.
    let (mut sim, arrival, points) = switch_sim();
    hit_switch_head(&mut sim, arrival);

    let first_point = arrival + points[0];
    while sim.frame() < first_point - 1 {
        step_switch(&mut sim, Some(false));
    }
    step_switch(&mut sim, None);
    let second_point = arrival + points[1];
    while sim.frame() < second_point - 1 {
        step_switch(&mut sim, None);
    }
    step_switch(&mut sim, Some(true));

    let before = sim.log().events().len();
    // Keep holding for a while: nothing further may be recorded for this note.
    for _ in 0..30 {
        step_switch(&mut sim, Some(false));
    }
    let after: Vec<_> = sim.log().events()[before..]
        .iter()
        .filter(|e| e.note_index == 0)
        .collect();
    assert!(
        after.is_empty(),
        "no events after the final point: {after:?}"
    );
}

fn mixed_chart() -> Chart {
    // Local tap + opponent tap + local long note, enough variety to exercise every path.
    chart(vec![
        note(0, 0, 1000, 1000, 0, 0, 0x10, 0),
        note(1, 1, 1000, 1000, 0, 0, 0x10, 0),
        note(2, 0, 1000, 1000, 1, 0, 0x10, 1000),
    ])
}

#[test]
fn hi_speed_preserves_the_autoplay_log() {
    // HI-SPEED scales the runway. Timing and the local target stay fixed. A source
    // hold judged on c0=1 is still one flight step above the line.
    let run = |speed: f32| {
        let runtime =
            Runtime::build_with_speed(&mixed_chart(), 13, 0, speed).expect("synthetic runtime");
        let mut sim = Sim::new_autoplay(runtime, -10);
        for _ in 0..600 {
            sim.step(&[]).expect("simulation step");
        }
        sim.log().events().to_vec()
    };
    let base = run(1.0);
    let fast = run(2.0);
    assert!(!base.is_empty());
    assert_eq!(base.len(), fast.len(), "same event count");
    let mut opponent_y_moved = 0;
    for (a, b) in base.iter().zip(fast.iter()) {
        assert_eq!(
            (a.frame, a.player, a.note_index, a.kind, a.grade, a.c0, a.x),
            (b.frame, b.player, b.note_index, b.kind, b.grade, b.c0, b.x),
            "the schedule and the x geometry must not depend on the speed"
        );
        if a.player == 0 && a.note_index == 2 && a.kind == EventKind::Hit {
            assert_eq!(a.c0, 1);
            assert_eq!((a.y, b.y), (1071, 1041));
        } else if a.player == 0 {
            assert_eq!(a.y, b.y, "the local half never moves");
        } else if a.y != b.y {
            opponent_y_moved += 1;
        }
    }
    assert!(
        opponent_y_moved > 0,
        "the opponent line must actually recede"
    );
    // Everything is perfect: no misses at any speed in AutoPlay.
    assert!(fast
        .iter()
        .all(|e| e.kind != EventKind::AutoMiss && e.grade != Grade::Miss));
}

#[test]
fn opponent_hit_scheduled_past_the_pass_line_is_cancelled() {
    // An opponent policy may schedule a hit so late (`offset` past the arrival step) that the
    // object crosses the pass line first. The auto-miss must cancel the scheduled hit: an
    // object is judged exactly once. This guards the `pending` cancellation in the auto-miss
    // branch — the same path a missed decision takes.
    struct Late {
        offset: i32,
    }
    impl OpponentPolicy for Late {
        fn decide(&mut self, _note: &RuntimeNote) -> OpponentOutcome {
            OpponentOutcome::Hit {
                grade: Grade::Just,
                offset: self.offset,
            }
        }
    }
    for speed in [1.0, 2.0] {
        let runtime =
            Runtime::build_with_speed(&mixed_chart(), 13, 0, speed).expect("synthetic runtime");
        let mut sim = Sim::new(runtime, -10, Box::new(Late { offset: 60 }));
        for _ in 0..600 {
            sim.step(&[]).expect("simulation step");
        }
        let events: Vec<_> = sim
            .log()
            .events()
            .iter()
            .filter(|e| e.player == 1 && e.note_index == 1)
            .collect();
        assert_eq!(
            events.len(),
            1,
            "speed {speed}: exactly one judgement for the opponent tap"
        );
        assert_eq!(
            events[0].kind,
            EventKind::AutoMiss,
            "speed {speed}: the object times out before the late hit"
        );
    }
    // On time the hit fires at the arrival step, long before the object could reach the pass
    // line, at either speed.
    for speed in [1.0, 2.0] {
        let runtime =
            Runtime::build_with_speed(&mixed_chart(), 13, 0, speed).expect("synthetic runtime");
        let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
        for _ in 0..600 {
            sim.step(&[]).expect("simulation step");
        }
        let events: Vec<_> = sim
            .log()
            .events()
            .iter()
            .filter(|e| e.player == 1 && e.note_index == 1)
            .collect();
        assert_eq!(events.len(), 1, "speed {speed}");
        assert_eq!(events[0].kind, EventKind::Hit);
        assert_eq!(events[0].grade, Grade::Just);
    }
}

#[test]
fn result_reflec_limits_count_switch_actions_through_each_sides_file_order_cutoff() {
    // At base counts 200 and 400 the increment still belongs to the lower tier.
    // The extra switch action crosses the tier and lands exactly on the bit-5 cutoff.
    for (heads, below, above) in [(200, 10, 8), (400, 16, 12)] {
        let mut notes = Vec::new();
        for side in 0..2 {
            for i in 0..heads {
                let last = i == heads - 1;
                let flags = if last { 0x30 } else { 0x10 };
                notes.push(note(
                    notes.len() as u16,
                    side,
                    if last { 1500 } else { 500 },
                    500,
                    if side == 1 && i == 0 { 4 } else { 0 },
                    0,
                    flags,
                    0,
                ));
            }
        }
        let mut c = chart(notes);
        c.sopoints.push(rbchart::SoPoint {
            noteid: heads as u16,
            id: 0,
            flags: 0,
            starttime: 1500,
            flytime: 500,
        });
        c.numsopoints = 1;
        for side in 0..2 {
            let sim = Sim::new_autoplay(Runtime::build(&c, 1, side).expect("synthetic runtime"), 0);
            let limits = sim.players().each_ref().map(|p| p.reflec_limit);
            assert_eq!(
                limits,
                if side == 0 {
                    [below, above]
                } else {
                    [above, below]
                }
            );
        }
    }

    // One exact-time action brings the eligible count to 20 on this side. The
    // earlier file entry at a later time must not extend the cutoff to include itself.
    let mut notes: Vec<_> = (0..20)
        .map(|i| note(i, 0, 500, 500, 0, 0, 0x10, 0))
        .collect();
    notes[0].kind = 4;
    notes[18].starttime = 3000;
    notes[18].magicnumber = 0x30;
    notes[19].starttime = 1500;
    notes[19].magicnumber = 0x30;
    let mut c = chart(notes);
    c.sopoints.push(rbchart::SoPoint {
        noteid: 0,
        id: 0,
        flags: 0,
        starttime: 1500,
        flytime: 500,
    });
    c.numsopoints = 1;
    for (time, expected) in [(1500, 1), (1600, 0)] {
        c.sopoints[0].starttime = time;
        let sim = Sim::new_autoplay(Runtime::build(&c, 1, 0).expect("synthetic runtime"), 0);
        assert_eq!(sim.players()[0].reflec_limit, expected);
    }
}

#[test]
fn the_hard_life_zero_is_pinned_to_the_step_that_drained_it() {
    let notes = (0..60)
        .map(|i| note(i, 0, 1000 + 400 * i32::from(i), 500, 0, 0, 0, 0))
        .collect();
    let runtime = Runtime::build(&chart(notes), 7, 0).expect("synthetic runtime");
    let mut sim = Sim::new(runtime, -160, Box::new(OnTimeOpponent));
    let mut failed = None;
    for _ in 0..6000 {
        sim.step(&[]).expect("simulation step");
        let player = &sim.players()[0];
        if player.life.current == 0 {
            failed = player.failed_frame;
            break;
        }
    }
    assert_eq!(failed, Some(sim.frame()), "the drain step is pinned");
    let pinned = failed;
    for _ in 0..5 {
        sim.step(&[]).expect("simulation step");
    }
    assert_eq!(sim.players()[0].failed_frame, pinned, "the first step wins");
}

#[test]
fn dual_play_routes_the_hard_life_by_chart_half() {
    // Every object is local in dual play; score counters merge into player 0, but the
    // HARD life follows the object's chart half.
    let notes = (0..40)
        .map(|i| {
            note(
                i,
                if i % 2 == 0 { 0 } else { 1 },
                1000 + 400 * i32::from(i),
                500,
                0,
                0,
                0,
                0,
            )
        })
        .collect();
    let runtime = Runtime::build(&chart(notes), 7, 2).expect("synthetic runtime");
    let mut sim = Sim::new(runtime, -160, Box::new(OnTimeOpponent));
    for _ in 0..2000 {
        sim.step(&[]).expect("simulation step");
    }
    let players = sim.players();
    assert!(players[0].life.current < 1000, "bottom half drains");
    assert!(players[1].life.current < 1000, "top half drains");
    assert_eq!(
        players[1].counters, [0; 5],
        "score stays merged into player 0"
    );
}

#[test]
fn judge_area_decides_whether_the_same_press_hits() {
    // Product extension (`JudgeArea`): one factor scales the half width and the half height.
    // A tap's arcade half width is 130 px (`t190 = -1`), so a press 140 px beside the object
    // misses at 100 % and hits at 150 % (half width 195). Both presses land on the arrival step,
    // so the grade is JUST either way and only the spatial rectangle decides.
    let press = |percent: u16| {
        let runtime = Runtime::build(&tap_chart(), 1, 0).expect("synthetic runtime");
        let arrival = runtime.note(0).arrival();
        let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
        sim.set_judge_area(JudgeArea::from_percent(percent).expect("valid percent"));
        while sim.frame() < arrival - 1 {
            sim.step(&[]).expect("simulation step");
        }
        let actor = sim
            .actors()
            .iter()
            .find(|actor| actor.note_index == 0 && actor.alive)
            .expect("local tap in flight");
        sim.step(&[Touch::new_press(actor.x + 140, actor.y)])
            .expect("press");
        sim.log()
            .events()
            .iter()
            .find(|event| event.note_index == 0)
            .map(|event| (event.kind, event.grade))
    };
    assert_eq!(press(100), None, "140 px beside a 130 px half width");
    assert_eq!(press(150), Some((EventKind::Hit, Grade::Just)));
}

#[test]
fn judge_zones_are_what_a_press_is_judged_in_at_the_arrival_step() {
    // Product extension: a zone must be the touch truth for a tap on its arrival step. One
    // local tap on the centre lane (x = 384); a press anywhere inside its lane zone hits, one
    // pixel outside any edge misses, at every area scale.
    let chart = chart(vec![note(0, 0, 1000, 1000, 0, 3, 0x10, 0)]);
    let press = |percent: u16, x: i32, y: i32| {
        let runtime = Runtime::build(&chart, 1, 0).expect("synthetic runtime");
        let arrival = runtime.note(0).arrival();
        let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
        sim.set_judge_area(JudgeArea::from_percent(percent).expect("valid percent"));
        while sim.frame() < arrival - 1 {
            sim.step(&[]).expect("simulation step");
        }
        let zone = sim
            .judge_zones()
            .into_iter()
            .find(|zone| !zone.top && (zone.rect.x0 + zone.rect.x1) / 2 == 384)
            .expect("the centre lane zone");
        sim.step(&[Touch::new_press(x, y)]).expect("press");
        let hit = sim
            .log()
            .events()
            .iter()
            .any(|event| event.note_index == 0 && event.kind == EventKind::Hit);
        (zone.rect, hit)
    };
    for percent in [50, 100, 150] {
        let (rect, centre_hit) = press(percent, 384, 1098);
        assert!(centre_hit, "{percent} %: the arrival point hits");
        let [x0, x1, y0, y1] = [rect.x0, rect.x1, rect.y0, rect.y1];
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            assert!(
                press(percent, x, y).1,
                "{percent} %: inside corner ({x}, {y}) hits"
            );
        }
        for (x, y) in [(x0 - 1, 1098), (x1 + 1, 1098), (384, y0 - 1), (384, y1 + 1)] {
            assert!(
                !press(percent, x, y).1,
                "{percent} %: ({x}, {y}) is one pixel outside the zone"
            );
        }
    }
}

#[test]
fn judge_outlines_are_what_presses_judge_slides_and_long_notes_in() {
    // Product extension: the outlines must be the touch truth for the other two shapes. A slide
    // is judged on its arrival step like a tap, in the rectangle of its remap marker; the chart
    // positions 0..=6 are the five slide shapes. A long note reaches its arrival point one step
    // after its head is due and pins there: from that step its head, and its body for the whole
    // hold, are judged in the outline.
    let press = |kind: u8, position: i16, percent: u16, pinned: bool, x: i32, y: i32| {
        let lolength = if kind == 1 { 1000 } else { 0 };
        let chart = chart(vec![note(0, 0, 1000, 1000, kind, position, 0x10, lolength)]);
        let runtime = Runtime::build(&chart, 1, 0).expect("synthetic runtime");
        let arrival = runtime.note(0).arrival();
        let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
        sim.set_judge_area(JudgeArea::from_percent(percent).expect("valid percent"));
        while sim.frame() < arrival - 1 {
            sim.step(&[]).expect("simulation step");
        }
        if pinned {
            sim.step(&[]).expect("simulation step");
        }
        let target = sim
            .runtime()
            .note(0)
            .target_point()
            .expect("source target exists");
        let shape = if kind == 1 {
            OutlineShape::Long
        } else {
            OutlineShape::Slide
        };
        let outline = sim
            .judge_outlines()
            .into_iter()
            .find(|outline| {
                outline.shape == shape
                    && !outline.top
                    && (outline.rect.x0 + outline.rect.x1) / 2 == target.0
            })
            .unwrap_or_else(|| panic!("no {shape:?} outline standing on {target:?}"));
        sim.step(&[Touch::new_press(x, y)]).expect("press");
        let hit = sim
            .log()
            .events()
            .iter()
            .any(|event| event.note_index == 0 && event.kind == EventKind::Hit);
        (outline.rect, hit)
    };
    for percent in [50, 100, 150] {
        for position in 0..=6 {
            let (rect, _) = press(3, position, percent, false, 0, 0);
            let [x0, x1, y0, y1] = [rect.x0, rect.x1, rect.y0, rect.y1];
            let (cx, cy) = ((x0 + x1) / 2, (y0 + y1) / 2);
            assert!(
                press(3, position, percent, false, cx, cy).1,
                "slide position {position}, {percent} %: the arrival point hits"
            );
            for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                assert!(
                    press(3, position, percent, false, x, y).1,
                    "slide position {position}, {percent} %: inside corner ({x}, {y}) hits"
                );
            }
            for (x, y) in [(x0 - 1, cy), (x1 + 1, cy), (cx, y0 - 1), (cx, y1 + 1)] {
                assert!(
                    !press(3, position, percent, false, x, y).1,
                    "slide position {position}, {percent} %: ({x}, {y}) is outside the outline"
                );
            }
        }
        let (rect, _) = press(1, 3, percent, true, 0, 0);
        let [x0, x1, y0, y1] = [rect.x0, rect.x1, rect.y0, rect.y1];
        assert!(
            press(1, 3, percent, true, 384, 1098).1,
            "{percent} %: the pinned long head hits"
        );
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            assert!(
                press(1, 3, percent, true, x, y).1,
                "{percent} %: inside corner ({x}, {y}) hits the long head"
            );
        }
        for (x, y) in [(x0 - 1, 1098), (x1 + 1, 1098), (384, y0 - 1), (384, y1 + 1)] {
            assert!(
                !press(1, 3, percent, true, x, y).1,
                "{percent} %: ({x}, {y}) is outside the long outline"
            );
        }
        // One step earlier, before the head has pinned, the edge away from the line is higher.
        assert!(
            !press(1, 3, percent, false, 384, y1).1,
            "{percent} %: the bottom edge does not hit a long head on its due step"
        );
    }
}
