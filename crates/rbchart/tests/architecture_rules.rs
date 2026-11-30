//! Production-source checks for semantic ownership rules.
//!
//! The dependency test protects crate boundaries. These checks protect the smaller contracts
//! inside those crates, so a later feature cannot quietly reintroduce raw-field interpretation in
//! a consumer after a canonical semantic method has been established.

use std::fs;
use std::path::{Path, PathBuf};

struct Rule {
    label: &'static str,
    needle: &'static str,
    allowed_files: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule {
        label: "chart top marker",
        needle: "istop == 1",
        allowed_files: &["crates/rbchart/src/chart.rs"],
    },
    Rule {
        label: "chart source magic bit",
        needle: "magicnumber & 0x10",
        allowed_files: &["crates/rbchart/src/chart.rs"],
    },
    Rule {
        label: "chart chain magic bit",
        needle: "magicnumber & 0x08",
        allowed_files: &["crates/rbchart/src/chart.rs", "crates/rbtools/src/ply.rs"],
    },
    Rule {
        label: "chart source sentinel",
        needle: "source >= 0",
        allowed_files: &[
            "crates/rbchart/src/chart.rs",
            "crates/rbsim/src/runtime/contract.rs",
        ],
    },
    Rule {
        label: "chart chain successor sentinel",
        needle: "chainnextid >= 0",
        allowed_files: &["crates/rbchart/src/chart.rs"],
    },
    Rule {
        label: "runtime chain predecessor sentinel",
        needle: "chain_last != -1",
        allowed_files: &["crates/rbsim/src/runtime/contract.rs"],
    },
    Rule {
        label: "runtime chain successor sentinel",
        needle: "chain_next != -1",
        allowed_files: &["crates/rbsim/src/runtime/contract.rs"],
    },
    Rule {
        label: "player identity index",
        needle: "player_index() == 1",
        allowed_files: &[],
    },
    Rule {
        label: "player identity index",
        needle: "player_index() != 1",
        allowed_files: &[],
    },
    Rule {
        label: "scene chain sentinel",
        needle: "chain_next < 0",
        allowed_files: &[],
    },
    Rule {
        label: "hold tick timing",
        needle: "-15 - 10 *",
        allowed_files: &["crates/rbsim/src/runtime.rs"],
    },
    Rule {
        label: "long tail keep timing",
        needle: "-(body_frames + 1)",
        allowed_files: &["crates/rbsim/src/runtime.rs"],
    },
    Rule {
        label: "long tail miss timing",
        needle: "-(body_frames + 6)",
        allowed_files: &["crates/rbsim/src/runtime.rs"],
    },
    Rule {
        label: "arcade runway literal",
        needle: "822.0",
        allowed_files: &[],
    },
    Rule {
        label: "switch point B upper bound",
        needle: "point_c0 > 5",
        allowed_files: &[],
    },
    Rule {
        label: "switch point timing range",
        needle: "(-9..=9)",
        allowed_files: &[],
    },
    Rule {
        label: "long head miss threshold",
        needle: "c0 <= -10",
        allowed_files: &[],
    },
    Rule {
        label: "switch tail miss timing",
        needle: "-(last + 6)",
        allowed_files: &[],
    },
    Rule {
        label: "runtime conflict tail offset",
        needle: "if top { 7 } else { 9 }",
        allowed_files: &[],
    },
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
        for rule in RULES {
            if source.contains(rule.needle)
                && !rule.allowed_files.iter().any(|file| *file == relative)
            {
                violations.push(format!(
                    "{} uses `{}` in {}",
                    relative, rule.needle, rule.label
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
