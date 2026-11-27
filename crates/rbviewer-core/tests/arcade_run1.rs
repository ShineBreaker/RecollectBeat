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
    let (ax, ay) = (col("ax"), col("ay"));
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
            ax: cells[ax].parse().unwrap(),
            ay: cells[ay].parse().unwrap(),
            c0m: cells[c0m].parse().unwrap(),
            counter: cells[counter].parse().unwrap(),
            judged: cells[judged].parse::<i32>().unwrap() != 0,
        });
    }
    out
}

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
            // Arcade comparisons are pinned to the original geometry: the
            // capture verification only covers hi_speed 1.0.
            hi_speed: 1.0,
        },
    )
    .expect("playback");
    let report = playback.compare_route_float(&observations);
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
    // Pinned from the fixed run1a fixture (uncapped, player_side=1, seed 0x6b0461d1). The route
    // tables in the same capture show that the normal reflection template head is the source
    // object's *target point* (467/468 tables; K81), so the model is right for ordinary playback.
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
