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
    // One local long note of 1000 ms (60 steps) with nobody touching it.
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
    let mut sim = Sim::new_autoplay(runtime, -10);
    for _ in 0..600 {
        sim.step(&[]);
    }

    let local = &sim.players()[0];
    let opponent = &sim.players()[1];
    assert_eq!(local.counters[4], 0, "autoplay never misses");
    assert_eq!(opponent.counters[4], 0, "the opponent never misses");
    assert_eq!(local.counters[0], 3, "three local heads, all JUST");
    assert_eq!(opponent.counters[0], 1, "the opponent tap is JUST");
    // 4 long ticks + long tail + 2 switch points + switch tail.
    assert_eq!(local.counters[3], 8, "every hold body event is kept");
    assert_eq!(local.score, 3 * 6 + 8, "JUST = 6, KEEP = 1");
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
    assert_eq!(kinds.get("tick-keep"), Some(&4));
    assert_eq!(kinds.get("point-keep"), Some(&2));
    assert_eq!(kinds.get("tail-keep"), Some(&2));
    assert!(!kinds.contains_key("tail-miss"));
}
