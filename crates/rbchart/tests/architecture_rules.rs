//! Production-source checks for semantic ownership rules.
//!
//! The dependency test protects crate boundaries. These checks protect the smaller contracts
//! inside those crates, so a later feature cannot quietly reintroduce raw-field interpretation in
//! a consumer after a canonical semantic method has been established.

use std::fs;
use std::path::{Path, PathBuf};

const CHART: &str = "crates/rbchart/src/chart.rs";
const CONTRACT: &str = "crates/rbsim/src/runtime/contract.rs";
const RUNTIME: &str = "crates/rbsim/src/runtime.rs";

// Source expression and the files that own it. An empty list forbids all raw uses.
const RULES: &[(&str, &[&str])] = &[
    ("istop == 1", &[CHART]),
    ("magicnumber & 0x10", &[CHART]),
    ("magicnumber & 0x08", &[CHART, "crates/rbtools/src/ply.rs"]),
    ("source >= 0", &[CHART, CONTRACT]),
    ("chainnextid >= 0", &[CHART]),
    ("chain_last != -1", &[CONTRACT]),
    ("chain_next != -1", &[CONTRACT]),
    ("player_index() == 1", &[]),
    ("player_index() != 1", &[]),
    ("chain_next < 0", &[]),
    ("-15 - 10 *", &[RUNTIME]),
    ("-(body_frames + 1)", &[RUNTIME]),
    ("-(body_frames + 6)", &[RUNTIME]),
    ("822.0", &[]),
    ("point_c0 > 5", &[]),
    ("(-9..=9)", &[]),
    ("c0 <= -10", &[]),
    ("-(last + 6)", &[]),
    ("if top { 7 } else { 9 }", &[]),
];

#[test]
fn canonical_semantics_do_not_leak_into_production_consumers() {
    let workspace = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .expect("workspace root must be available");
    let mut sources = Vec::new();
    collect_crate_sources(&workspace.join("crates"), &mut sources);
    sources.sort();

    let mut violations = Vec::new();
    for path in sources {
        let relative = path
            .strip_prefix(&workspace)
            .expect("source must be inside the workspace")
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let source = fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("cannot read production source {}: {error}", path.display())
        });
        let source = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for &(needle, owners) in RULES {
            if source.contains(needle) && !owners.contains(&relative.as_str()) {
                violations.push(format!(
                    "{relative} uses `{needle}` (allowed in {owners:?})"
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "canonical semantic ownership rules were violated:\n{}",
        violations.join("\n")
    );
}

fn collect_crate_sources(crates_dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(crates_dir).unwrap_or_else(|error| {
        panic!(
            "cannot read crate directory {}: {error}",
            crates_dir.display()
        )
    }) {
        let crate_dir = entry
            .unwrap_or_else(|error| panic!("cannot read crate directory entry: {error}"))
            .path();
        let source_dir = crate_dir.join("src");
        if source_dir.is_dir() {
            collect_rust_sources(&source_dir, out);
        }
    }
}

fn collect_rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("cannot read source directory {}: {error}", dir.display()))
    {
        let path = entry
            .unwrap_or_else(|error| panic!("cannot read source directory entry: {error}"))
            .path();
        if path.is_dir() {
            collect_rust_sources(&path, out);
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}
