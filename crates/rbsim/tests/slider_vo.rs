//! Type-2 slider, vertical-origin (`is_vertical`) and pre-v13 position normalization tests.

use std::path::PathBuf;

use rbchart::{Chart, Kind, Note, SoPoint};
use rbsim::sim::{EventKind, OnTimeOpponent, Sim, Touch};
use rbsim::{hold_tick_count, Grade, Mods, Runtime, SliderPoint};

fn make_note(kind: Kind, position: i16, start_ms: i32, fly_ms: i32) -> Note {
    Note {
        starttime: start_ms,
        flytime: fly_ms,
        id: 0,
        source: -1,
        numreflectnotes: 0,
        reflectnotes: Vec::new(),
        numalsoreflectednotes: 0,
        side: 1,
        istop: 0,
        kind: kind as u8,
        lolength: if kind == Kind::Long { 500 } else { 0 },
        position,
        isset: 0,
        magicnumber: 0,
        param36: 0,
        chainlastid: -1,
        chainnextid: -1,
        chainid: 0,
        chaindeltatime: 0,
    }
}

fn make_chart(format_type: u32, mut notes: Vec<Note>, sopoints: Vec<SoPoint>) -> Chart {
    for (index, note) in notes.iter_mut().enumerate() {
        note.id = index as u16;
    }
    Chart {
        header: rbchart::HEADER_MAGIC,
        format_type,
        startbpm: 120.0,
        length: 120_000,
        numnotes: notes.len() as u32,
        numbpmchanges: 0,
        numgeneratednotes: 0,
        numsopoints: sopoints.len() as u32,
        notes,
        bpmchanges: Vec::new(),
        sopoints,
    }
}

fn so(noteid: u16, id: u16, lane: u16, arrival_ms: i32, fly_ms: i32) -> SoPoint {
    SoPoint {
        noteid,
        id,
        flags: lane,
        starttime: arrival_ms - fly_ms,
        flytime: fly_ms,
    }
}

fn slider_point_xs(note: &rbsim::RuntimeNote) -> (i32, Vec<i32>) {
    let start_x = note.target_point().unwrap().0;
    let xs = note
        .slider_points
        .iter()
        .map(|p| note.slider_point_x(p.slot).unwrap())
        .collect();
    (start_x, xs)
}

#[test]
fn v11_position_zero_is_random_not_fixed_vertical() {
    let mut notes = Vec::new();
    for i in 0..24 {
        notes.push(make_note(Kind::Tap, 0, 1000 + i * 900, 600));
    }
    let chart = make_chart(11, notes, Vec::new());
    let runtime = Runtime::build(&chart, 42, 1).unwrap();
    let slots: std::collections::HashSet<i32> = runtime
        .notes()
        .iter()
        .map(|note| {
            assert!(!note.is_vertical);
            assert_eq!(
                note.lane160, -2,
                "v11 bottom slot resolves as random (-1 input)"
            );
            assert_eq!(note.position, 0, "raw chart position preserved");
            note.final_slot
        })
        .collect();
    assert!(
        slots.len() > 1,
        "v11 position=0 notes do not all pile into one lane"
    );
    assert!(slots.iter().all(|slot| (9..=15).contains(slot)));

    // A single isolated v11 position=0 note gets a full random mask, not a fixed lane mask.
    let single = Runtime::build(
        &make_chart(11, vec![make_note(Kind::Tap, 0, 2000, 600)], Vec::new()),
        7,
        1,
    )
    .unwrap();
    let note = &single.notes()[0];
    assert!(note.mask[..7].iter().all(|&m| m));
}

#[test]
fn v13_and_v14_is_vertical_rules() {
    let cases = [
        // (format, kind, istop, position, isset, source, expected)
        (13, Kind::Tap, 0, 0, 0, -1, true),
        (14, Kind::Long, 0, 4, 0, -1, true),
        (14, Kind::Tap, 0, 0, 2, -1, false),
        (14, Kind::Long, 0, 1, 3, -1, false),
        (14, Kind::Slider, 0, 0, 0, -1, false),
        (14, Kind::Tap, 1, 0, 0, -1, false),
        (14, Kind::Tap, 0, -1, 0, -1, false),
        (14, Kind::Tap, 0, 0, 0, 0, false), // source >= 0 must point to an earlier note; fixed below
    ];
    for (format, kind, istop, position, isset, source, expected) in cases {
        let mut target = make_note(kind, position, 2000, 600);
        target.istop = istop;
        target.isset = isset;
        let notes = if source >= 0 {
            let src = make_note(Kind::Tap, -1, 1500, 600);
            target.source = source;
            vec![src, target]
        } else {
            vec![target]
        };
        let mut sopoints = Vec::new();
        if kind == Kind::Slider {
            sopoints.push(so(0, 1, 2, 3000, 600));
        }
        let chart = make_chart(format, notes, sopoints);
        let runtime = Runtime::build(&chart, 3, 1).unwrap();
        let note = runtime.notes().last().unwrap();
        assert_eq!(
            note.is_vertical, expected,
            "case {format} {kind:?} {istop} {position} {isset} {source}"
        );
    }

    // A v13 fixed VO lands on its normalized slot with a vertical straight-down entry.
    let chart = make_chart(14, vec![make_note(Kind::Tap, 0, 2000, 600)], Vec::new());
    let runtime = Runtime::build(&chart, 5, 1).unwrap();
    let note = &runtime.notes()[0];
    assert!(note.is_vertical);
    assert_eq!(note.lane160, 6); // normalized_slot(0) == 6
    assert_eq!(note.lane184, 6);
    assert_eq!(note.final_slot, 15);
    assert_eq!(note.mask.iter().filter(|&&m| m).count(), 1);
    assert!(note.mask[6]);
    assert_eq!(
        note.entry.0,
        note.target_point().unwrap().0,
        "VO entry is vertically above target"
    );
}

fn sample_slider_chart() -> Chart {
    // Head: start 2000 ms, fly 1000 ms -> arrival 3000 ms (frame 180).
    // Points in shuffled file order; sorted by id they land at offsets 30, 72, 120 frames.
    let notes = vec![make_note(Kind::Slider, 3, 2000, 1000)];
    let sopoints = vec![
        so(0, 1, 5, 3500, 1000), // offset 30, lane 5 -> slot 10
        so(0, 2, 1, 4200, 1000), // offset 72, lane 1 -> slot 14
        so(0, 3, 0, 5000, 1000), // offset 120, lane 0 -> slot 15
    ];
    make_chart(14, notes, sopoints)
}

#[test]
fn slider_loading_geometry_units_and_interpolation() {
    for player_side in [0u8, 1, 2] {
        let runtime = Runtime::build(&sample_slider_chart(), 11, player_side).unwrap();
        let note = &runtime.notes()[0];
        assert!(note.is_slider());
        assert!(note.has_sustained_body());
        assert!(!note.is_long());
        assert_eq!(note.t190, -1);
        assert_eq!(note.lane184, 3); // normalized_slot(3) == 3
        assert_eq!(note.final_slot, 12); // 3 + 9
        assert_eq!(note.mask.iter().filter(|&&m| m).count(), 1);
        assert!(note.mask[3]);
        assert_eq!(note.dur154, 120 + 9);
        assert_eq!(note.body_frames(), 120);
        assert_eq!(note.finish_slot_frame(), note.arrival() + 120);
        let expected_units =
            1 + (1 + hold_tick_count(30)) + (1 + hold_tick_count(42)) + (1 + hold_tick_count(48));
        assert_eq!(note.judgement_units(), expected_units);
        assert_eq!(
            note.slider_points,
            vec![
                SliderPoint {
                    id: 1,
                    lane: 5,
                    slot: 10,
                    start_frames: 150,
                    fly_frames: 60,
                    arrival_frames: 210,
                    offset: 30,
                },
                SliderPoint {
                    id: 2,
                    lane: 1,
                    slot: 14,
                    start_frames: 192,
                    fly_frames: 60,
                    arrival_frames: 252,
                    offset: 72,
                },
                SliderPoint {
                    id: 3,
                    lane: 0,
                    slot: 15,
                    start_frames: 240,
                    fly_frames: 60,
                    arrival_frames: 300,
                    offset: 120,
                },
            ]
        );

        let (p0, xs) = slider_point_xs(note);
        assert!((note.slider_x_at(-10.0).unwrap() - p0 as f32).abs() < 1e-4);
        assert!((note.slider_x_at(0.0).unwrap() - p0 as f32).abs() < 1e-4);
        assert!((note.slider_x_at(30.0).unwrap() - xs[0] as f32).abs() < 1e-3);
        assert!((note.slider_x_at(72.0).unwrap() - xs[1] as f32).abs() < 1e-3);
        assert!((note.slider_x_at(120.0).unwrap() - xs[2] as f32).abs() < 1e-4);
        assert!((note.slider_x_at(999.0).unwrap() - xs[2] as f32).abs() < 1e-4);
        assert!((note.slider_x_at(15.0).unwrap() - (p0 as f32 + xs[0] as f32) / 2.0).abs() < 1e-3);
        assert!(
            (note.slider_x_at(51.0).unwrap() - (xs[0] as f32 + xs[1] as f32) / 2.0).abs() < 1e-3
        );
        assert!(
            (note.slider_x_at(96.0).unwrap() - (xs[1] as f32 + xs[2] as f32) / 2.0).abs() < 1e-3
        );
        for point in &note.slider_points {
            assert!((9..=15).contains(&point.slot));
            assert_eq!(
                note.slider_point_x(point.slot).unwrap(),
                note.geo
                    .slot_point(point.slot, note.route_side, -1)
                    .unwrap()
                    .0
            );
        }
    }

    // Empty slider_points falls back to the start x and still clamps cleanly.
    let rt = Runtime::build(&sample_slider_chart(), 1, 1).unwrap();
    let mut empty_note = rt.notes()[0].clone();
    empty_note.slider_points.clear();
    assert_eq!(
        empty_note.slider_x_at(50.0).unwrap(),
        empty_note.target_point().unwrap().0 as f32
    );
    assert_eq!(empty_note.body_frames(), 0);
    assert_eq!(empty_note.judgement_units(), 1);
}

#[test]
fn slider_point_start_frame_clamps_and_conflicts_block_random_notes() {
    // Negative point start clamps start_frames at -150, and point conflicts mask the point track.
    let notes = vec![
        make_note(Kind::Slider, 3, 2000, 1000),
        make_note(Kind::Tap, -1, 2500, 1000), // random note arriving at frame 210 (point 1 arrival)
    ];
    let sopoints = vec![SoPoint {
        noteid: 0,
        id: 1,
        flags: 5,
        starttime: -5000,
        flytime: 8500,
    }];
    let runtime = Runtime::build(&make_chart(14, notes, sopoints), 19, 1).unwrap();
    let point = runtime.notes()[0].slider_points[0];
    assert_eq!(point.start_frames, -150);
    // Point 1 arrival is 3500 ms -> 210 frames -> offset 30 on track normalized_slot(5) == 1.
    assert_eq!(point.arrival_frames, 210);
    assert!(
        !runtime.notes()[1].mask[1],
        "slider inflection track blocks random notes in its window"
    );
}

fn follow_chart() -> Chart {
    // Offsets in frames: 90 (1500 ms), 180 (3000 ms) after head arrival at frame 180.
    let notes = vec![make_note(Kind::Slider, 2, 2000, 1000)];
    let sopoints = vec![
        so(0, 1, 5, 4500, 1000), // +1500 ms -> offset 90
        so(0, 2, 0, 6000, 1000), // +3000 ms -> offset 180
    ];
    make_chart(14, notes, sopoints)
}

fn round_px(v: f32) -> i32 {
    if v >= 0.0 {
        (v + 0.5) as i32
    } else {
        -((-v + 0.5) as i32)
    }
}

#[test]
fn local_full_follow_is_all_just_full_combo_and_deterministic() {
    let runtime = Runtime::build(&follow_chart(), 23, 1).unwrap();
    let arrival = runtime.notes()[0].arrival();
    let units = runtime.notes()[0].judgement_units() as u32;

    let run = |mods: Mods| {
        let mut sim = Sim::new(runtime.clone(), 0, Box::new(OnTimeOpponent));
        sim.set_mods(mods);
        for f in 0..=(arrival + 260) {
            let touches = sim
                .actors()
                .iter()
                .find(|a| a.note_index == 0 && a.alive)
                .map(|actor| {
                    if f == arrival {
                        vec![Touch::new_press(actor.x, actor.y)]
                    } else if actor.head_done {
                        vec![Touch::hold(actor.x, actor.y)]
                    } else {
                        Vec::new()
                    }
                })
                .unwrap_or_default();
            sim.step(&touches).unwrap();
            if f >= arrival {
                if let Some(actor) = sim.actors().iter().find(|a| a.note_index == 0 && a.alive) {
                    let expected = note_slider_x(&runtime, (f - arrival) as f32);
                    assert_eq!(
                        actor.x,
                        round_px(expected),
                        "pinned slider tracks polyline at frame {f}"
                    );
                    assert_eq!(actor.y, runtime.notes()[0].target_point().unwrap().1);
                }
            }
        }
        sim
    };

    let sim = run(Mods::default());
    let p = &sim.players()[0];
    assert_eq!(p.achievement(), 1.0);
    assert_eq!(p.counters[4], 0, "no MISS");
    assert_eq!(p.counters[1], 0, "no GREAT");
    assert_eq!(p.counters[2], 0, "no GOOD");
    assert_eq!(p.max_combo, units);
    assert_eq!(p.judged_total(), units);
    assert_eq!(sim.player_units(0), units);
    assert!(p.score_target() > 0);
    assert!(!sim.actors()[0].alive);
    assert!(sim.actors()[0].long.ended);
    assert_eq!(
        sim.players()[0].life.fraction(),
        1.0,
        "HP never drops on an all-just run"
    );

    // Perfect and SuddenDeath both accept a flawless slider follow.
    let perfect = run(Mods {
        perfect: true,
        ..Mods::default()
    });
    assert_eq!(perfect.mod_failure(), None);
    assert_eq!(perfect.players()[0].achievement(), 1.0);
    let sudden = run(Mods {
        sudden_death: true,
        ..Mods::default()
    });
    assert_eq!(sudden.mod_failure(), None);

    // Identical inputs produce byte-identical logs and hashes.
    let a = run(Mods::default());
    let b = run(Mods::default());
    assert_eq!(a.log().hash(), b.log().hash());
    assert_eq!(a.log().to_text(), b.log().to_text());
}

fn note_slider_x(runtime: &Runtime, elapsed: f32) -> f32 {
    runtime.notes()[0].slider_x_at(elapsed).unwrap()
}

#[test]
fn head_miss_keeps_actor_alive_and_recovers_on_points() {
    let runtime = Runtime::build(&follow_chart(), 29, 1).unwrap();
    let arrival = runtime.notes()[0].arrival();
    let mut sim = Sim::new(runtime.clone(), 0, Box::new(OnTimeOpponent));

    // Head miss triggers at c0 <= -10: c0 at judge time on frame f is arrival - f + 1.
    let head_miss_frame = arrival + 11;
    for f in 0..=arrival + 250 {
        let touches = if f >= head_miss_frame {
            sim.actors()
                .iter()
                .find(|a| a.note_index == 0 && a.alive)
                .map(|actor| vec![Touch::hold(actor.x, actor.y)])
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        sim.step(&touches).unwrap();
        if f < head_miss_frame {
            assert!(sim.log().events().is_empty());
        }
        if f == head_miss_frame {
            let actor = sim.actors().iter().find(|a| a.note_index == 0).unwrap();
            assert!(actor.alive, "head miss does not kill slider actor");
            assert!(actor.head_done);
            assert!(actor.long.head_missed);
        }
    }

    let events = sim.log().events();
    let head_misses = events
        .iter()
        .filter(|e| e.kind == EventKind::HeadMiss)
        .count();
    assert_eq!(head_misses, 1, "HeadMiss emitted exactly once");
    let point_keeps = events
        .iter()
        .filter(|e| e.kind == EventKind::PointKeep)
        .count();
    assert_eq!(
        point_keeps, 2,
        "later slider points can be caught after a missed head"
    );
    let p = &sim.players()[0];
    assert!(p.counters[4] >= 1);
    assert!(
        p.counters[0] >= 2,
        "subsequent points are JUST after re-contact"
    );
    assert!(p.achievement() > 0.0 && p.achievement() < 1.0);
}

#[test]
fn release_causes_tick_and_point_miss_then_recovers_on_repress() {
    let runtime = Runtime::build(&follow_chart(), 31, 1).unwrap();
    let arrival = runtime.notes()[0].arrival();
    let mut sim = Sim::new(runtime, 0, Box::new(OnTimeOpponent));

    // Release from frame arrival+25 through arrival+110 (past point 1 due at arrival+90 + 9).
    for f in 0..=arrival + 250 {
        let touches = match f {
            0.. if f < arrival => Vec::new(),
            f if f < arrival + 25 => sim
                .actors()
                .iter()
                .find(|a| a.note_index == 0 && a.alive)
                .map(|actor| {
                    if f == arrival {
                        vec![Touch::new_press(actor.x, actor.y)]
                    } else {
                        vec![Touch::hold(actor.x, actor.y)]
                    }
                })
                .unwrap_or_default(),
            f if f <= arrival + 110 => Vec::new(),
            _ => sim
                .actors()
                .iter()
                .find(|a| a.note_index == 0 && a.alive)
                .map(|actor| vec![Touch::hold(actor.x, actor.y)])
                .unwrap_or_default(),
        };
        sim.step(&touches).unwrap();
    }

    let events = sim.log().events();
    let tick_keeps = events
        .iter()
        .filter(|e| e.kind == EventKind::TickKeep)
        .count();
    let tick_misses = events
        .iter()
        .filter(|e| e.kind == EventKind::TickMiss)
        .count();
    let point_misses: Vec<_> = events
        .iter()
        .filter(|e| e.kind == EventKind::PointMiss)
        .collect();
    let point_keeps: Vec<_> = events
        .iter()
        .filter(|e| e.kind == EventKind::PointKeep)
        .collect();

    assert!(
        tick_keeps >= 1,
        "initial hold keeps early ticks: got {tick_keeps}"
    );
    assert!(
        tick_misses >= 2,
        "release misses ticks after 6-frame contact grace: got {tick_misses}"
    );
    assert_eq!(point_misses.len(), 1, "point 1 expires at offset > 9");
    assert_eq!(point_misses[0].grade, Grade::Miss);
    assert_eq!(point_misses[0].c0, 9);
    assert_eq!(point_keeps.len(), 1, "point 2 is re-caught after repress");
    assert_eq!(point_keeps[0].grade, Grade::Just);
    assert!(sim.actors().iter().all(|a| !a.alive));
    assert!(
        sim.players()[0].max_combo >= 3,
        "combo recovers after repress"
    );
}

#[test]
fn autoplay_relax_and_cpu_opponent_handle_sliders() {
    let chart = sample_slider_chart();
    // AutoPlay keeps both halves at 100%.
    let mut auto = Sim::new_autoplay(Runtime::build(&chart, 37, 1).unwrap(), 0);
    for _ in 0..600 {
        auto.step(&[]).unwrap();
    }
    assert_eq!(auto.players()[0].achievement(), 1.0);
    assert_eq!(auto.players()[0].counters[4], 0);
    assert_eq!(auto.players()[0].max_combo, auto.player_units(0));
    assert_eq!(auto.players()[0].judged_total(), auto.player_units(0));

    // Relax: a touch resting on the target line hits the head at c0 == 1 and keeps the body.
    let relax_rt = Runtime::build(&chart, 41, 1).unwrap();
    let target = relax_rt.notes()[0].target_point().unwrap();
    let mut relax = Sim::new(relax_rt, 0, Box::new(OnTimeOpponent));
    relax.set_mods(Mods {
        relax: true,
        ..Mods::default()
    });
    for _ in 0..600 {
        let touches = relax
            .actors()
            .iter()
            .find(|a| a.note_index == 0 && a.alive)
            .map(|actor| {
                if actor.head_done {
                    Touch::hold(actor.x, actor.y)
                } else {
                    Touch::hold(target.0, target.1)
                }
            });
        let touches: Vec<Touch> = touches.into_iter().collect();
        relax.step(&touches).unwrap();
    }
    assert_eq!(
        relax.players()[0].counters[4],
        0,
        "relax never misses when following"
    );
    assert_eq!(relax.players()[0].achievement(), 1.0);

    // CpuOpponent level 10 hits and holds the opponent-side slider perfectly.
    let mut cpu_chart = sample_slider_chart();
    cpu_chart.notes[0].side = 0;
    cpu_chart.notes.push(make_note(Kind::Slider, 4, 7000, 1000));
    cpu_chart.notes[1].side = 1;
    cpu_chart.notes[1].id = 1;
    cpu_chart
        .sopoints
        .extend([so(1, 1, 5, 8500, 1000), so(1, 2, 1, 9000, 1000)]);
    cpu_chart.numnotes = 2;
    cpu_chart.numsopoints = 5;
    let mut cpu = Sim::new(
        Runtime::build(&cpu_chart, 43, 1).unwrap(),
        0,
        Box::new(rbsim::CpuOpponent::new(10)),
    );
    for _ in 0..900 {
        cpu.step(&[]).unwrap();
    }
    assert_eq!(
        cpu.players()[1].counters[4],
        0,
        "level-10 CPU slider never misses"
    );
    assert_eq!(cpu.players()[1].achievement(), 1.0);
}

fn run_real_autoplay(path: PathBuf) {
    let text = std::fs::read_to_string(&path).expect("read real chart json");
    let chart = Chart::from_json(&text).expect("parse real chart json");
    let runtime = Runtime::build(&chart, 17, 1).expect("Runtime::build real chart");
    let units_expected: u32 = runtime
        .notes()
        .iter()
        .map(|n| n.judgement_units() as u32)
        .sum();
    let last_frame = runtime
        .notes()
        .iter()
        .map(|n| n.finish_slot_frame().max(n.arrival()))
        .max()
        .unwrap_or(0);
    let mut sim = Sim::new_autoplay(runtime, -120);
    while sim.frame() <= last_frame + 120 {
        sim.step(&[]).expect("autoplay step");
    }
    for player in 0..2 {
        let p = &sim.players()[player];
        assert_eq!(p.counters[4], 0, "{path:?} player {player} has MISS");
        assert_eq!(
            p.judged_total(),
            sim.player_units(player),
            "{path:?} player {player} unit total"
        );
        assert_eq!(
            p.achievement(),
            1.0,
            "{path:?} player {player} achievement must be exactly 1.0"
        );
    }
    assert!(units_expected > 0);
}

#[test]
fn real_chart_autoplay_smoke_via_env() {
    // Optional external smoke fixture: platform-separated chart JSON paths.
    let Some(paths) = std::env::var_os("RB_SLIDER_SMOKE_CHARTS") else {
        eprintln!("skipping real chart smoke (RB_SLIDER_SMOKE_CHARTS unset)");
        return;
    };
    for path in std::env::split_paths(&paths) {
        if !path.as_os_str().is_empty() {
            run_real_autoplay(path);
        }
    }
}
