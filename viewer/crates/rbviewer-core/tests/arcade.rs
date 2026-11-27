//! Direct comparison with the original arcade run4 capture.
//!
//! The fixtures are derived from the original game and live outside the repository; point
//! `RB_FIXTURE_DIR` at `.agents/workfile/worker/m2core/fixtures/` in the RecollectBeat checkout.
//! The capture supplies the chart JSON, the loader seed and the per-frame object positions.

use std::fs;
use std::path::PathBuf;

use rbchart::Chart;
use rbviewer_core::{CaptureObs, Mode, Options, Playback};

fn fixture_dir() -> Option<PathBuf> {
    std::env::var_os("RB_FIXTURE_DIR").map(PathBuf::from)
}

fn load_observations(path: &PathBuf) -> Vec<CaptureObs> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().expect("header").split('\t').collect();
    let col = |name: &str| {
        header
            .iter()
            .position(|c| *c == name)
            .unwrap_or_else(|| panic!("column {name}"))
    };
    let (frame, note, x, y) = (col("frame"), col("idx"), col("x"), col("y"));
    let (c0m, counter, judged) = (col("c0m"), col("counter"), col("judged19c"));
    let mut out = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let cells: Vec<&str> = line.split('\t').collect();
        out.push(CaptureObs {
            frame: cells[frame].parse().unwrap(),
            note: cells[note].parse().unwrap(),
            x: cells[x].parse().unwrap(),
            y: cells[y].parse().unwrap(),
            ax: cells[x].parse().unwrap(),
            ay: cells[y].parse().unwrap(),
            c0m: cells[c0m].parse().unwrap(),
            counter: cells[counter].parse().unwrap(),
            judged: cells[judged].parse::<i32>().unwrap() != 0,
        });
    }
    out
}

#[test]
fn web_viewer_core_matches_the_arcade_run4_capture() {
    let Some(dir) = fixture_dir() else {
        eprintln!("RB_FIXTURE_DIR not set: arcade comparison skipped");
        return;
    };
    let songs = fs::read_to_string(dir.join("songs.tsv")).expect("songs.tsv");
    let row = songs
        .lines()
        .find(|line| line.starts_with("run4\t"))
        .expect("run4 row");
    let fields: Vec<&str> = row.split('\t').collect();
    let seed = u32::from_str_radix(fields[4], 16).expect("seed");
    let player_side: u8 = fields[5].parse().expect("player_side");
    let chart_name = fields[6];
    let chart_text =
        fs::read_to_string(dir.join(format!("{chart_name}.json"))).expect("fixture chart");
    let chart = Chart::from_json(&chart_text).expect("fixture chart validation");
    let observations = load_observations(&dir.join("obs-run4.tsv"));
    assert_eq!(observations.len(), 32_862, "run4 observation count");

    let mut best: Option<(i64, i32, rbviewer_core::CaptureReport)> = None;
    for offset in -2..=2 {
        let mut playback = Playback::new(
            chart.clone(),
            Options {
                seed,
                player_side,
                show_opponent: true,
                mode: Mode::Game,
                // Arcade comparisons are pinned to the original geometry: the
                // capture verification only covers hi_speed 1.0.
                hi_speed: 1.0,
            },
        )
        .expect("playback");
        let report = playback.compare_capture(&observations, offset);
        println!(
            "offset {offset}: rows {} judged {} frames {} exact {} late {} early {} subpixel {} missing {} unexplained {}",
            report.rows,
            report.judged_rows,
            report.frames,
            report.exact,
            report.late_one,
            report.early_one,
            report.subpixel,
            report.missing,
            report.unexplained
        );
        println!(
            "  route: exact {} late {} early {} subpixel {} waiting {}/{} unexplained {}",
            report.route_exact,
            report.route_late_one,
            report.route_early_one,
            report.route_subpixel,
            report.route_waiting_ok,
            report.route_waiting_ok + report.route_waiting_bad,
            report.route_unexplained
        );
        for example in report.examples.iter().take(4) {
            println!("  frame-level: {example}");
        }
        for example in report.route_examples.iter().take(4) {
            println!("  route-level: {example}");
        }
        let score = report.exact as i64 * 1000
            + report.late_one as i64 * 500
            + report.early_one as i64 * 500
            + report.subpixel as i64 * 100
            - report.missing as i64 * 20_000
            - report.unexplained as i64 * 20_000;
        if best
            .as_ref()
            .map(|(best_score, _, _)| score > *best_score)
            .unwrap_or(true)
        {
            best = Some((score, offset, report));
        }
    }

    let (_, offset, report) = best.expect("at least one offset");
    println!("best offset: {offset}");
    assert_eq!(
        report.exact
            + report.late_one
            + report.early_one
            + report.subpixel
            + report.missing
            + report.unexplained,
        report.rows - report.judged_rows,
        "every unjudged observation must be classified"
    );

    // Model-level: every observation the native motion test uses must be exact, one step off, or
    // within one pixel. This is the consistency claim for the route/motion model.
    let moving = report.route_exact
        + report.route_late_one
        + report.route_early_one
        + report.route_subpixel
        + report.route_unexplained;
    assert_eq!(
        report.route_unexplained, 0,
        "unexplained route observations"
    );
    assert!(
        report.route_waiting_bad <= 5,
        "{} waiting observations disagree with the entry point",
        report.route_waiting_bad
    );
    assert!(
        report.route_exact as f64 / moving as f64 >= 0.99,
        "route exact share {:.2}% below 99%",
        100.0 * report.route_exact as f64 / moving as f64
    );

    // Frame-level: the original run has 0.16% counter frames with 0/2 object steps and one MISS
    // removal edge per note, so a strict same-frame position comparison cannot be 100% even
    // though the route model is. Keep these residuals bounded and reported.
    assert!(
        report.unexplained <= report.rows / 100,
        "{} frame-level observations are not explained by a one-step window",
        report.unexplained
    );
    assert!(
        report.missing <= 300,
        "{} observations refer to notes absent from every compared step",
        report.missing
    );

    // Pin the fixed run4 capture. The route-level numbers are identical to the native
    // `motion_real` test (25,767 exact + 235 one-step sampler races out of 26,002 moving rows,
    // 6,860/6,860 waiting rows at the entry point, 0 unexplained). The frame-level residuals are
    // the original's 0/2-object-step counter frames (0.16%) and judgement/removal edges; they are
    // reported, not hidden. See docs/verification.md.
    assert_eq!(report.offset, 0);
    assert_eq!(report.judged_rows, 166);
    assert_eq!(report.route_exact, 25_767);
    assert_eq!(report.route_late_one, 235);
    assert_eq!(report.route_early_one, 0);
    assert_eq!(report.route_subpixel, 0);
    assert_eq!(report.route_waiting_ok, 6_860);
    assert_eq!(report.route_waiting_bad, 0);
    assert_eq!(report.route_unexplained, 0);
    // Long-note pinning (the head freezes at the target once c0 <= 0, hit or not; ledger
    // K62⑤) moved ten hold-phase rows from unexplained/late into exact: 31,850 vs the
    // 31,840 of the unpinned model. The improvement is the point of the rule change.
    assert_eq!(report.exact, 31_850);
    assert_eq!(report.late_one, 441);
    assert_eq!(report.early_one, 14);
    assert_eq!(report.subpixel, 61);
    assert_eq!(report.missing, 198);
    assert_eq!(report.unexplained, 132);
}
