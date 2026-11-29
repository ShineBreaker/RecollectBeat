//! Shared readers for external arcade capture fixtures.

use std::fs;
use std::path::{Path, PathBuf};

use rbviewer_core::CaptureObs;

pub fn fixture_dir() -> Option<PathBuf> {
    std::env::var_os("RB_FIXTURE_DIR").map(PathBuf::from)
}

/// Read the capture columns used by both route comparison fixtures.
///
/// The run4 export only contains rounded `x` and `y`; run1a also exports the original float
/// columns as `ax` and `ay`. The comparison model receives both forms, so this reader uses the
/// float columns when present and falls back to the rounded values for the older export.
pub fn load_observations(path: &Path) -> Vec<CaptureObs> {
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
    let ax = header.iter().position(|c| *c == "ax").unwrap_or(x);
    let ay = header.iter().position(|c| *c == "ay").unwrap_or(y);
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
