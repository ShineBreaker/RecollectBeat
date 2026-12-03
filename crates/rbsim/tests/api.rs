//! API-level tests on synthetic charts: determinism, the judgement log hash, the input model and
//! the opponent policy. No real data is needed, so these run on every checkout.

use rbchart::{BpmChange, Chart, Kind, Note};

use rbsim::sim::{EventKind, OnTimeOpponent, OpponentOutcome, OpponentPolicy, Sim, Touch};
use rbsim::Grade;
use rbsim::{Runtime, RuntimeNote};

#[allow(clippy::too_many_arguments)]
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

    let runtime = Runtime::build(&chart, 1, 0);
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
    );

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
    let runtime = Runtime::build(&chart, 1, 0);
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
    let runtime = Runtime::build(&chart, 1, 0);
    assert!(runtime.note(0).is_long());
    assert!(!runtime.note(0).is_switch_long());
    assert!(runtime.note(1).is_long());
    assert!(runtime.note(1).is_switch_long());
    assert_eq!(runtime.note(0).body_frames(), 60);
    assert_eq!(runtime.note(1).body_frames(), 30);
    assert!(runtime.note(1).switch_segment_on(0));
    assert!(!runtime.note(1).switch_segment_on(30));
}

fn switch_sim() -> (Sim, i32, [i32; 2]) {
    let runtime = Runtime::build(&switch_chart(), 8, 0);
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
    match touches {
        Some(touch) => sim.step(&[touch]),
        None => sim.step(&[]),
    };
}

fn hit_switch_head(sim: &mut Sim, arrival: i32) {
    while sim.frame() < arrival - 1 {
        sim.step(&[]);
    }
    let touch = actor_touch(sim, true);
    sim.step(&[touch]);
}

/// Run to `frame - 1`, read the actor's pixel, then step `frame` with a press at that pixel.
fn press_at(sim: &mut Sim, note_index: usize, frame: i32) -> Option<Grade> {
    while sim.frame() < frame - 1 {
        sim.step(&[]);
    }
    let pos = sim
        .actors()
        .iter()
        .find(|a| a.note_index == note_index && a.alive)
        .map(|a| (a.x, a.y))?;
    sim.step(&[Touch::new_press(pos.0, pos.1)]);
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
    let runtime = Runtime::build(&tap_chart(), 1, 2);
    assert_eq!(runtime.note(0).side, 0, "note 0 is the upper-half object");
    assert_eq!(runtime.note(0).route_side, 0);
    let mut sim = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));

    // Press before the mirrored gate (object still below y = 326): no hit may be recorded. The
    // object spawns at frame 60 at entry y = 1026 and crosses the gate around frame 111, so
    // frame 80 (y ≈ 752) is safely below it.
    while sim.frame() < 80 {
        sim.step(&[]);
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
    sim.step(&[Touch::new_press(pos.0, pos.1)]);
    assert!(
        sim.log()
            .events()
            .iter()
            .all(|e| !(e.player == 0 && e.note_index == 0 && e.kind == EventKind::Hit)),
        "a press before the mirrored gate must not hit"
    );

    // On-time press at frame 120 (arrival): hits, and JUST like the lower half.
    let runtime2 = Runtime::build(&tap_chart(), 1, 2);
    let mut sim2 = Sim::new(runtime2, -10, Box::new(OnTimeOpponent));
    let grade = press_at(&mut sim2, 0, 120).expect("upper object judged in dual");
    assert_eq!(grade, Grade::Just);
    // The lower-half object of the same chart hits the same way.
    let grade_lo = press_at(&mut sim2, 1, 120).expect("lower object judged in dual");
    assert_eq!(grade_lo, Grade::Just);
}

#[test]
fn on_time_press_is_just_and_deterministic() {
    let runtime = Runtime::build(&tap_chart(), 1, 0);
    let mut a = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));
    let mut b = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    // arrival = trunc(2000 ms * 60/1000) = 120
    let grade = press_at(&mut a, 0, 120).expect("judged");
    assert_eq!(grade, Grade::Just);
    let grade_b = press_at(&mut b, 0, 120).expect("judged");
    assert_eq!(grade_b, Grade::Just);

    // Same inputs, same log, same hash.
    for _ in 0..200 {
        a.step(&[]);
        b.step(&[]);
    }
    assert_eq!(a.log().to_text(), b.log().to_text());
    assert_eq!(a.log().hash(), b.log().hash());
    assert!(!a.log().to_text().is_empty());
    // A different log has a different hash in practice.
    let mut c = Sim::new(
        Runtime::build(&tap_chart(), 1, 0),
        -10,
        Box::new(OnTimeOpponent),
    );
    for _ in 0..400 {
        c.step(&[]);
    }
    assert_ne!(a.log().hash(), c.log().hash());
}

#[test]
fn grade_follows_the_c0_window() {
    // Arrival step 120. The judgement at frame F uses the state after frame F-1, so a press at
    // 120 is judged at c0 = 1 (JUST) and one at 116 at c0 = 5 (GREAT).
    let runtime = Runtime::build(&tap_chart(), 1, 0);
    let mut sim = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));
    assert_eq!(press_at(&mut sim, 0, 116).unwrap(), Grade::Great);
    // Earlier than that the fast synthetic flight is still below `y = 976` and cannot be hit at
    // all (the y gate is verified against the real game by the probe taps at c0 = +15/+16).
    let mut sim = Sim::new(runtime.clone(), -10, Box::new(OnTimeOpponent));
    assert_eq!(press_at(&mut sim, 0, 114), None);
    // No press -> MISS when the object passes the line, and the counter records it.
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    for _ in 0..400 {
        sim.step(&[]);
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
    let runtime = Runtime::build(&c, 2, 0);
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    press_at(&mut sim, 0, 120);
    for _ in 0..300 {
        sim.step(&[]);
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
    let runtime = Runtime::build(&tap_chart(), 3, 0);
    let mut scripted = Scripted::default();
    scripted.outcomes.insert(1, Grade::Good);
    let mut sim = Sim::new(runtime, -10, Box::new(scripted));
    for _ in 0..400 {
        sim.step(&[]);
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
    // One local long note of 1000 ms (60 steps) with nobody touching it (K49/K60: a missed
    // head turns every body tick and the tail into a MISS).
    let c = chart(vec![note(0, 0, 1000, 1000, 1, 0, 0x10, 1000)]);
    let runtime = Runtime::build(&c, 6, 0);
    assert_eq!(runtime.note(0).judgement_units(), 5);
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    for _ in 0..300 {
        sim.step(&[]);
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
    // K49 two-source verified: with the head hit but the body not held, tick events are
    // discarded — no MISS, no score — and only the tail records the single body MISS.
    let c = chart(vec![note(0, 0, 1000, 1000, 1, 0, 0x10, 1000)]);
    let runtime = Runtime::build(&c, 6, 0);
    let arrival = runtime.note(0).arrival();
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    while sim.frame() < arrival - 1 {
        sim.step(&[]);
    }
    let (x, y) = sim
        .actors()
        .iter()
        .find(|a| a.note_index == 0)
        .map(|a| (a.x, a.y))
        .expect("long actor");
    sim.step(&[Touch::new_press(x, y)]);
    // Hold for 30 frames (the ticks at body frame 15/25 both pass), then release.
    for _ in 0..30 {
        sim.step(&[Touch::hold(x, y)]);
    }
    for _ in 0..80 {
        sim.step(&[]);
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
    // Ledger K62⑤ + the run1 sampler: a long note's head stops at the target point on the step
    // its c0 reaches 0 and stays there — hit or not — until the body ends. The reference
    // implementation (its long-note rendering holds the head at the slot) reads the same rule.
    let c = chart(vec![note(0, 0, 1000, 1000, 1, 0, 0x10, 1000)]);
    let runtime = Runtime::build(&c, 6, 0);
    let arrival = runtime.note(0).arrival();
    let target = runtime.note(0).target_point();
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    while sim.frame() < arrival - 2 {
        sim.step(&[]);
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
        sim.step(&[]);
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
    let runtime = Runtime::build(&tap_chart(), 1, 0);
    let arrival = runtime.note(0).arrival();
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    let mut ys = Vec::new();
    while sim.frame() < arrival + 30 {
        sim.step(&[]);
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
    let runtime = Runtime::build(&tap_chart(), 7, 0);
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    assert!(press_at(&mut sim, 0, 120).is_some());
    for _ in 0..300 {
        sim.step(&[]);
    }
    let before = sim.players()[0].score;
    assert_eq!(before, 6, "one JUST");
    assert_eq!(sim.units(0), 1);
    let bonus = sim.finalize();
    assert_eq!(bonus[0], 50, "min(50, max_combo * 50 / units)");
    assert_eq!(sim.players()[0].score, 56);
    // Finalizing twice does not pay twice.
    assert_eq!(sim.finalize(), [0, 0]);
    assert_eq!(sim.players()[0].score, 56);
}

#[test]
fn log_text_is_stable() {
    let runtime = Runtime::build(&tap_chart(), 4, 0);
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    press_at(&mut sim, 0, 120);
    for _ in 0..300 {
        sim.step(&[]);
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
    let runtime = Runtime::build(&tap_chart(), 5, 0);
    let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
    for _ in 0..400 {
        sim.step(&[]);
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

    let runtime = Runtime::build(&c, 11, 0);
    assert_eq!(runtime.note(3).judgement_units(), 10);
    let mut sim = Sim::new_autoplay(runtime, -10);
    for _ in 0..600 {
        sim.step(&[]);
    }

    let local = &sim.players()[0];
    let opponent = &sim.players()[1];
    assert_eq!(local.counters[4], 0, "autoplay never misses");
    assert_eq!(opponent.counters[4], 0, "the opponent never misses");
    assert_eq!(opponent.counters[0], 1, "the opponent tap is JUST");
    // Local JUSTs: tap + long head + switch head + 2 graded switch points = 5. KEEPs: 4 long
    // ticks + long tail + 7 segment-relative switch ticks (2 + 5 across the two segments).
    assert_eq!(
        local.counters[0], 5,
        "three local heads and two points, all JUST"
    );
    assert_eq!(local.counters[3], 12, "every hold body event is kept");
    assert_eq!(local.score, 5 * 6 + 12, "JUST = 6, KEEP = 1");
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
    assert_eq!(kinds.get("tick-keep"), Some(&11));
    assert_eq!(kinds.get("point-keep"), Some(&2));
    assert_eq!(
        kinds.get("tail-keep"),
        Some(&1),
        "only the ordinary long has a tail"
    );
    assert!(!kinds.contains_key("tail-miss"));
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
    // K51: a missed point does not end the body — holding through everything misses both
    // points (no release, no new press), and the final point completes the object.
    assert_eq!(point_misses, 2, "every unperformed point is a miss");
    assert!(!sim
        .log()
        .events()
        .iter()
        .any(|event| event.note_index == 0 && event.kind == EventKind::PointKeep));
    assert!(!sim
        .log()
        .events()
        .iter()
        .any(|event| event.note_index == 0 && event.kind == EventKind::TickMiss));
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
    // The HI-SPEED model scales only the entry runway: the schedule (frames, grades, c0) is
    // untouched, and because the local half never moves, every local judgement still happens at
    // the same screen position. Opponent judgements follow the receded opponent line, so only
    // their y may differ. The AutoPlay log at k = 2 must therefore equal the k = 1 log event
    // for event, byte for byte on the local side.
    let run = |speed: f32| {
        let runtime = Runtime::build_with_speed(&mixed_chart(), 13, 0, speed);
        let mut sim = Sim::new_autoplay(runtime, -10);
        for _ in 0..600 {
            sim.step(&[]);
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
        if a.player == 0 {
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
        let runtime = Runtime::build_with_speed(&mixed_chart(), 13, 0, speed);
        let mut sim = Sim::new(runtime, -10, Box::new(Late { offset: 60 }));
        for _ in 0..600 {
            sim.step(&[]);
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
        let runtime = Runtime::build_with_speed(&mixed_chart(), 13, 0, speed);
        let mut sim = Sim::new(runtime, -10, Box::new(OnTimeOpponent));
        for _ in 0..600 {
            sim.step(&[]);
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
