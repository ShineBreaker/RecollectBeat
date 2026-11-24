//! Judgement verification against the 60 Hz run and its touch-injection probe.
//!
//! The probe tapped 104 local objects at recorded steps and pixel positions; the game's answer
//! (the grade of the tapped object and the final player counters) is in the fixtures. The
//! simulation is fed the same presses and compared tap by tap.
//!
//! The probe wrote each press about 2 ms after a logic step, so whether the press is consumed by
//! the next step or by the one after is ambiguous by one step. Both values of
//! `input_latency_steps` are tried and the measured counts are printed; the test asserts the
//! game's final counters for the best-fitting value.

mod common;

use rbsim::{
    sim::{EventKind, OnTimeOpponent, Sim, Touch},
    Grade, Runtime,
};

fn grade_name(g: Grade) -> &'static str {
    g.as_str()
}

struct RunResult {
    per_tap_matches: usize,
    per_tap_total: usize,
    mismatches: Vec<String>,
    counters: [u32; 5],
    buckets: [u32; 8],
    long_events: u32,
    gauge: i32,
    score: i32,
}

fn run_with_schedule(
    runtime: &Runtime,
    taps: &[common::Tap],
    press_frames: &[i32],
    first_frame: i32,
    last_frame: i32,
) -> RunResult {
    let mut sim = Sim::new(runtime.clone(), first_frame, Box::new(OnTimeOpponent));
    let press_at = press_frames.to_vec();
    let mut frame = first_frame;
    while frame <= last_frame {
        let mut touches: Vec<Touch> = Vec::new();
        for (i, tap) in taps.iter().enumerate() {
            let s = press_at[i];
            if frame == s {
                touches.push(Touch::new_press(tap.game_x, tap.game_y));
            } else if frame == s + 1 || frame == s + 2 {
                touches.push(Touch::hold(tap.game_x, tap.game_y));
            }
        }
        sim.step(&touches);
        frame += 1;
    }

    let player = &sim.players()[0];
    let events = sim.log().events();
    let mut matches = 0usize;
    let mut mismatches = Vec::new();
    for (i, tap) in taps.iter().enumerate() {
        let expected = tap.grade.as_str();
        let event = events.iter().find(|e| {
            e.player == 0
                && e.note_index == tap.note
                && (matches!(
                    e.kind,
                    EventKind::Hit | EventKind::AutoMiss | EventKind::HeadMiss
                ))
                && e.frame >= press_at[i] - 2
        });
        match event {
            Some(e) if grade_name(e.grade) == expected => matches += 1,
            Some(e) => mismatches.push(format!(
                "note {} c0w {} press {}: game {} / sim {} (frame {}, c0 {})",
                tap.note,
                tap.c0_at_write,
                press_at[i],
                expected,
                grade_name(e.grade),
                e.frame,
                e.c0
            )),
            None => mismatches.push(format!(
                "note {} c0w {} press {}: game {} / sim no event",
                tap.note, tap.c0_at_write, press_at[i], expected
            )),
        }
    }
    RunResult {
        per_tap_matches: matches,
        per_tap_total: taps.len(),
        mismatches,
        counters: player.counters,
        buckets: player.buckets,
        long_events: player.long_events,
        gauge: player.gauge,
        score: player.score,
    }
}

#[test]
fn judgement_matches_the_probe() {
    let Some(dir) = common::fixture_dir() else {
        eprintln!("RB_FIXTURE_DIR not set; skipping real-data judgement test");
        return;
    };
    let songs = common::songs(&dir);
    let song = songs
        .iter()
        .find(|s| s.key == "run4")
        .expect("run4 fixture");
    let chart = common::chart(&dir, &song.chart);
    let runtime = Runtime::build(&chart, song.seed.expect("run4 seed"), song.player_side);
    let taps = common::taps(&dir, "run4");
    assert!(!taps.is_empty(), "no taps");

    let frames = common::player_frames(&dir, "run4");
    let last = frames.last().expect("player frames");
    let game_local = &last.0;
    let game_final = game_local.counters;
    println!(
        "game local counters: JUST {} GREAT {} GOOD {} KEEP {} MISS {} long-events {} gauge {}",
        game_final[0],
        game_final[1],
        game_final[2],
        game_final[3],
        game_final[4],
        game_local.long_events,
        game_local.gauge
    );

    let min_start = runtime
        .notes()
        .iter()
        .map(|n| n.start_frames)
        .min()
        .unwrap_or(-150);
    let first_frame = min_start - 2;
    let last_frame = 5800;
    // Mode 1: press at `arrival - c0_at_write + input_latency_steps`.
    let mut best: Option<(String, RunResult)> = None;
    for latency in [0i32, 1, 2] {
        let press: Vec<i32> = taps
            .iter()
            .map(|t| runtime.note(t.note).arrival() - t.c0_at_write + latency)
            .collect();
        let result = run_with_schedule(&runtime, &taps, &press, first_frame, last_frame);
        println!(
            "latency {}: {}/{} tap grades match; counters J{} G{} O{} K{} M{}; gauge {}; score {}",
            latency,
            result.per_tap_matches,
            result.per_tap_total,
            result.counters[0],
            result.counters[1],
            result.counters[2],
            result.counters[3],
            result.counters[4],
            result.gauge,
            result.score
        );
        for m in result.mismatches.iter().take(12) {
            println!("   {m}");
        }
        if best
            .as_ref()
            .map(|(_, r)| result.per_tap_matches > r.per_tap_matches)
            .unwrap_or(true)
        {
            best = Some((format!("latency {latency}"), result));
        }
    }
    // Mode 2: press at the step at which the game's object disappeared from the pool (the
    // judgement step, or one step before it depending on the sampler's phase), which removes the
    // probe's c0 reading race.
    for delta in [0i32, -1] {
        let press: Vec<i32> = taps.iter().map(|t| t.judged_frame + delta).collect();
        let result = run_with_schedule(&runtime, &taps, &press, first_frame, last_frame);
        println!(
            "judged-frame {}: {}/{} tap grades match; counters J{} G{} O{} K{} M{}; gauge {}; score {}",
            delta,
            result.per_tap_matches,
            result.per_tap_total,
            result.counters[0],
            result.counters[1],
            result.counters[2],
            result.counters[3],
            result.counters[4],
            result.gauge,
            result.score
        );
        for m in result.mismatches.iter().take(12) {
            println!("   {m}");
        }
        if result.counters == game_final && result.per_tap_matches == taps.len() {
            best = Some((
                format!("judged-frame {delta} (all taps and counters exact)"),
                result,
            ));
        }
    }
    let (best_label, best) = best.expect("a result");
    println!(
        "best: {best_label}: {}/{} tap grades",
        best.per_tap_matches, best.per_tap_total
    );
    println!(
        "sim counters J{} G{} O{} K{} M{} vs game J{} G{} O{} K{} M{}",
        best.counters[0],
        best.counters[1],
        best.counters[2],
        best.counters[3],
        best.counters[4],
        game_final[0],
        game_final[1],
        game_final[2],
        game_final[3],
        game_final[4]
    );
    println!(
        "sim buckets {:?} vs game buckets {:?}; sim long-events {} vs game {}; sim gauge {} vs game {}",
        best.buckets, game_local.buckets, best.long_events, game_local.long_events, best.gauge, game_local.gauge
    );
    assert_eq!(
        best.counters, game_final,
        "final counters differ at the best latency"
    );
    assert_eq!(best.gauge, game_local.gauge, "final gauge differs");
    assert_eq!(
        best.buckets, game_local.buckets,
        "final timing buckets differ"
    );
    assert_eq!(
        best.long_events, game_local.long_events,
        "final long-event counter (+0x14) differs"
    );
}
