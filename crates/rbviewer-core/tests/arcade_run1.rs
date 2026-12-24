//! Route-level comparison with the uncapped run1a capture (1,060 notes).
//!
//! Run1a has slides, top objects, chains, reflected objects and random lanes, so it exercises the
//! parts of the route model that run4 (226 bottom-only taps/longs/slides) does not. The run was not
//! frame-limited, so only the route-level check is meaningful; it uses the game's own `c0m` and
//! route counter.
//!
//! Fixtures are outside the repository; set `RB_FIXTURE_DIR`. `obs-run1a.tsv` is exported from
//! `.agents/workfile/main/analysis/run1/song-song1.jsonl.gz` with the same columns as the run4
//! fixture (frame/idx/stamp/c0/x/y/c0m/counter/scale/progress/judged19c).

use std::fs;

use rbchart::Chart;
use rbviewer_core::{Mode, Options, Playback};

mod common;

use common::{fixture_dir, load_observations};

#[test]
fn route_model_covers_the_uncapped_run1a_capture() {
    let Some(dir) = fixture_dir() else {
        eprintln!("RB_FIXTURE_DIR not set: run1a comparison skipped");
        return;
    };
    let songs = fs::read_to_string(dir.join("songs.tsv")).expect("songs.tsv");
    let row = songs
        .lines()
        .find(|line| line.starts_with("run1a\t"))
        .expect("run1a row");
    let fields: Vec<&str> = row.split('\t').collect();
    let seed = u32::from_str_radix(fields[4], 16).expect("seed");
    let player_side: u8 = fields[5].parse().expect("player_side");
    let chart_name = fields[6];
    let chart_text =
        fs::read_to_string(dir.join(format!("{chart_name}.json"))).expect("fixture chart");
    let chart = Chart::from_json(&chart_text).expect("fixture chart validation");
    let observations = load_observations(&dir.join("obs-run1a.tsv"));
    assert_eq!(observations.len(), 114_004, "run1a observation count");
    assert_eq!(
        observations
            .iter()
            .map(|o| o.note)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        942,
        "run1a observed object count"
    );

    let playback = Playback::new(
        chart,
        Options {
            seed,
            player_side,
            show_opponent: true,
            mode: Mode::Game,
            fall_mode: rbviewer_core::FallMode::Arcade,
            // Arcade comparisons are pinned to the original geometry: the
            // capture verification only covers hi_speed 1.0.
            hi_speed: 1.0,

            gauge_mode: Default::default(),
            // The capture was recorded with the arcade rectangle.
            judge_area_percent: 100,
            mods: Default::default(),
        },
    )
    .expect("playback");
    // : the child of a reflection takes two route steps on its first
    // movement update even with no inherited touch. The uncapped capture can
    // contain that update on the same counter frame as the spawn.
    for (id, spawn, first_frame) in [(25, 80, 80), (37, 133, 134)] {
        let note = playback.runtime().note(id);
        let first = observations
            .iter()
            .find(|o| o.note == id as u32 && o.frame == first_frame)
            .expect("first movement of reflected tap");
        let mut actor = rbsim::Actor::spawn(note, spawn).expect("spawn reflected tap");
        actor.waiting = false;
        assert_eq!(actor.c0, first.c0m as i32);
        actor
            .advance(spawn + 1, playback.runtime().bpm_at(note.arrival()))
            .expect("advance reflected tap");
        assert_eq!((actor.x, actor.y), (first.x, first.y), "note {id}");
        assert_eq!(actor.route_counter(), first.counter);
    }
    check_just_reflec_routes(&playback, &observations);
    let report = playback
        .compare_route_float(&observations)
        .expect("run1a capture");
    println!(
        "run1a route(float): rows {} judged {} lag {:?} resting {} route-rewrite {} {:?} waiting {}/{} unexplained {}",
        report.rows,
        report.judged_rows,
        report.route_lag,
        report.route_resting,
        report.route_rewrite_rows,
        report.route_rewrite_notes,
        report.route_waiting_ok,
        report.route_waiting_ok + report.route_waiting_bad,
        report.route_unexplained
    );
    for example in report.route_examples.iter().take(12) {
        println!("  {example}");
    }

    let moving: usize = report.route_lag.iter().sum::<usize>()
        + report.route_resting
        + report.route_rewrite_rows
        + report.route_unexplained;
    assert_eq!(
        moving + report.route_waiting_ok + report.route_waiting_bad,
        report.rows - report.judged_rows,
        "every unjudged observation must be classified"
    );
    assert_eq!(
        report.route_unexplained, 0,
        "unexplained float observations"
    );
    // Pinned from the fixed run1a fixture (uncapped, player_side=1, seed ). The route
    // tables in the same capture show that the normal reflection template head is the source
    // object's *target point* (467/468 tables; ), so the model is right for ordinary playback.
    // The 276 route-rewrite rows are two rare in-place rebuilds: note 883 uses the hit-rewrite
    // template (head at its current pixel, two mid slots 17/6), note 200 rebuilds with the head at
    // its current pixel and no mid slot. The remaining rows are the game's 0/1/2-step render-loop
    // lag.
    assert_eq!(report.judged_rows, 1_748);
    assert_eq!(report.route_lag, [97_096, 4_917, 17, 0, 0, 0, 0, 0, 0]);
    assert_eq!(report.route_resting, 0);
    assert_eq!(report.route_rewrite_rows, 276);
    assert_eq!(report.route_rewrite_notes, vec![200, 883]);
    assert_eq!(report.route_waiting_ok, 9_950);
    assert_eq!(report.route_waiting_bad, 0);
    assert_eq!(report.route_unexplained, 0);
}

/// : replay the two measured activations with each route's own budget and
/// counter. The capture stores the rounded template head and float accumulator
/// separately. Actor and route pages can be sampled one update apart.
fn check_just_reflec_routes(playback: &Playback, observations: &[rbviewer_core::CaptureObs]) {
    use rbsim::route::{build_route, segments, ReflecRoute, Route};
    for (id, frame, gesture, expected_slots, count, lagged) in [
        (200, 1203, ReflecRoute::Straight, [None, None], 125, 6),
        (883, 5948, ReflecRoute::Side, [Some(17), Some(6)], 153, 2),
    ] {
        let mut rows = observations
            .iter()
            .filter(|o| o.note == id && o.frame >= frame);
        let start = rows.next().expect("activation");
        assert_eq!((start.frame, start.counter), (frame, 0));
        let note = playback.runtime().note(id as usize);
        let slots = gesture.slots(
            note.final_slot,
            start.x,
            note.route_side,
            rbsim::RouteHand::Right,
        );
        assert_eq!(slots, expected_slots);
        let (points, cmds) = build_route(
            (start.x, start.y),
            note.final_slot,
            slots.into_iter().flatten(),
            note.route_side,
            note.kind,
            note.object_position(),
            note.t190,
            &note.geo,
        )
        .expect("build reflected route");
        let mut route =
            Route::new(segments(&points, &cmds, start.c0m as i32).expect("reflected segments"));
        let (mut x, mut y) = (start.ax, start.ay);
        let mut previous = (x, y);
        let mut one_step_late = 0;
        let mut max_error = 0.0f32;
        let mut samples = 1;
        for row in rows {
            assert_eq!(row.c0m, start.c0m);
            while route.counter() < row.counter {
                let (vx, vy) = route.step();
                previous = (x, y);
                x += vx;
                y += vy;
            }
            let error = |(px, py): (f32, f32)| (px - row.ax).abs().max((py - row.ay).abs());
            let current_error = error((x, y));
            let prior_error = error(previous);
            if prior_error < current_error {
                one_step_late += 1;
            }
            max_error = max_error.max(current_error.min(prior_error));
            samples += 1;
        }
        println!("Just Reflec {id}: {samples} samples, {one_step_late} one step late, max error {max_error:.6} px");
        assert_eq!(samples, count);
        assert_eq!(one_step_late, lagged);
        assert!(max_error < 0.001);
    }
}
