//! Load every converted chart of the test corpus into the runtime model.
//!
//! Skipped unless `RB_CHART_DIR` points at a directory of community JSON charts (the output of
//! `rbtools batch`). Every file must parse, validate and build a `Runtime` for both player sides;
//! this is the full-corpus "the simulator core reads what the converter writes" check.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use rbchart::{Chart, Kind};
use rbsim::runtime::Runtime;

fn json_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            json_files(&p, out);
        } else if p.extension().map(|e| e == "json").unwrap_or(false) {
            out.push(p);
        }
    }
}

#[test]
fn original_tempo_change_matches_the_sampled_ring_pulse() {
    let Some(dir) = std::env::var_os("RB_CHART_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("2l01_zankokunatenshi_b.json");
    if !path.is_file() {
        return;
    }
    let chart = Chart::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let runtime = Runtime::build(&chart, 7, 0);
    // K103. Each frame and value were read from the same clock structure.
    for (frame, expected) in [
        (2825, 0.9772186),
        (-60, 1.0),
        (888, 0.5133343),
        (1373, 0.60388947),
        (393, 0.3758335),
    ] {
        assert_eq!(runtime.beat_pulse(frame), expected);
    }
    assert_eq!(runtime.beat_pulse(910), runtime.beat_pulse(911));
}

#[test]
fn every_converted_chart_loads() {
    let dir = match std::env::var("RB_CHART_DIR") {
        Ok(d) => PathBuf::from(d),
        Err(_) => {
            eprintln!("RB_CHART_DIR not set: full-corpus load test skipped");
            return;
        }
    };
    let mut files = Vec::new();
    json_files(&dir, &mut files);
    files.sort();
    assert!(!files.is_empty(), "no .json files under {}", dir.display());

    // The seed only affects random-lane assignment; any value exercises the same code path.
    let seed = 0x6b04_d9dc;
    let mut failures = Vec::new();
    let mut notes = 0usize;
    let mut counts = [0usize; 5]; // by note type; index 2 is unused, 0/1/3/4 are the kinds
    let mut type4_charts = 0usize;

    for f in &files {
        let text = match std::fs::read_to_string(f) {
            Ok(t) => t,
            Err(e) => {
                failures.push(format!("{}: {e}", f.display()));
                continue;
            }
        };
        let chart = match Chart::from_json(&text) {
            Ok(c) => c,
            Err(e) => {
                failures.push(format!("{}: {e}", f.display()));
                continue;
            }
        };
        notes += chart.notes.len();
        let mut has_type4 = false;
        for n in &chart.notes {
            counts[n.kind as usize] += 1;
            has_type4 |= Kind::from_code(n.kind) == Some(Kind::SwitchLong);
        }
        if has_type4 {
            type4_charts += 1;
        }
        for side in [0u8, 1] {
            let built = catch_unwind(AssertUnwindSafe(|| {
                let _ = Runtime::build(&chart, seed, side);
            }));
            if built.is_err() {
                failures.push(format!(
                    "{}: runtime build panicked for player_side {side}",
                    f.display()
                ));
            }
        }
    }

    println!(
        "loaded {} files, {} notes; types 0={} 1={} 3={} 4={}; {} charts contain type 4",
        files.len(),
        notes,
        counts[0],
        counts[1],
        counts[3],
        counts[4],
        type4_charts
    );
    if !failures.is_empty() {
        panic!(
            "{} of {} charts failed:\n{}",
            failures.len(),
            files.len(),
            failures
                .iter()
                .take(20)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}
