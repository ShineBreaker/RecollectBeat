//! Repository-wide dependency direction checks.
//!
//! This test lives with the format crate because every other product crate depends on it. The
//! allowed workspace edges are deliberately explicit so adding a new edge requires an architecture
//! review and a corresponding update here.

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use serde_json::Value;

const ALLOWED_WORKSPACE_DEPS: &[(&str, &[&str])] = &[
    ("rbafp", &[]),
    ("rbchart", &[]),
    ("rbskin", &[]),
    ("rbtools", &["rbchart", "rbskin"]),
    ("rbsim", &["rbchart"]),
    ("rbviewer-core", &["rbchart", "rbsim"]),
    // Presentation: the shared wgpu pipeline sits between the playback core and the platform
    // shells; it never depends on a shell.
    ("rbrender", &["rbviewer-core", "rbafp"]),
    ("rbviewer-web", &["rbrender", "rbviewer-core", "rbskin"]),
    // Time: pure clock arithmetic, no workspace dependencies.
    ("rbtime", &[]),
    // Audio: decoding, mixing, device output and tempo stretching over the shared clock model.
    ("rbaudio", &["rbtime"]),
    // Platform shells sit on the presentation layer and never become dependencies of it.
    (
        "rbandroid",
        &[
            "rbchart",
            "rbaudio",
            "rbrender",
            "rbsim",
            "rbskin",
            "rbtime",
            "rbviewer-core",
        ],
    ),
];

fn workspace_dependencies() -> BTreeMap<String, BTreeSet<String>> {
    let output = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata must be available while running workspace tests");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value =
        serde_json::from_slice(&output.stdout).expect("cargo metadata must return JSON");
    let workspace_packages: BTreeSet<&str> = metadata["packages"]
        .as_array()
        .expect("metadata packages")
        .iter()
        .filter_map(|package| package["name"].as_str())
        .collect();
    let mut dependencies = BTreeMap::new();
    for package in metadata["packages"].as_array().expect("metadata packages") {
        let name = package["name"].as_str().expect("package name");
        let direct = package["dependencies"]
            .as_array()
            .expect("package dependencies")
            .iter()
            .filter_map(|dependency| dependency["name"].as_str())
            .filter(|dependency| workspace_packages.contains(dependency))
            .map(str::to_owned)
            .collect();
        dependencies.insert(name.to_owned(), direct);
    }
    dependencies
}

fn assert_acyclic(dependencies: &BTreeMap<String, BTreeSet<String>>) {
    let mut remaining = dependencies.clone();
    while !remaining.is_empty() {
        let removable: Vec<String> = remaining
            .iter()
            .filter(|(_, dependencies)| {
                dependencies
                    .iter()
                    .all(|dependency| !remaining.contains_key(dependency))
            })
            .map(|(package, _)| package.clone())
            .collect();
        assert!(
            !removable.is_empty(),
            "workspace dependency graph contains a cycle: {:?}",
            remaining.keys().collect::<Vec<_>>()
        );
        for package in removable {
            remaining.remove(&package);
        }
    }
}

#[test]
fn workspace_dependencies_follow_the_layered_architecture() {
    let actual = workspace_dependencies();
    let expected: BTreeMap<String, BTreeSet<String>> = ALLOWED_WORKSPACE_DEPS
        .iter()
        .map(|(package, dependencies)| {
            (
                (*package).to_owned(),
                dependencies
                    .iter()
                    .map(|dependency| (*dependency).to_owned())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(actual, expected, "workspace dependency direction changed");
    assert_acyclic(&actual);
}
