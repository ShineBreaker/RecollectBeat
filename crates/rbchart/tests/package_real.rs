//! Validate the exported `fumens/*/song.json` packages when a local library is available.
//!
//! Skipped unless `RB_LIBRARY_DIR` points at the directory produced by
//! `RecollectBeatViewer/scripts/export_library.py`.

use std::env;
use std::fs;
use std::path::Path;

use rbchart::SongManifest;

#[test]
fn exported_library_manifests_are_valid() {
    let Ok(root) = env::var("RB_LIBRARY_DIR") else {
        eprintln!("RB_LIBRARY_DIR not set: exported package validation skipped");
        return;
    };
    let fumens = Path::new(&root).join("fumens");
    if !fumens.is_dir() {
        eprintln!("{} does not contain fumens/: skipped", fumens.display());
        return;
    }

    let mut songs = 0;
    let mut charts = 0;
    for entry in fs::read_dir(&fumens).expect("read fumens directory") {
        let entry = entry.expect("read directory entry");
        let folder = entry.path();
        if !folder.is_dir() {
            continue;
        }
        let manifest_path = folder.join("song.json");
        if !manifest_path.is_file() {
            continue;
        }
        let text = fs::read_to_string(&manifest_path).expect("read song.json");
        let manifest = SongManifest::from_json(&text)
            .unwrap_or_else(|error| panic!("{}: {error}", manifest_path.display()));
        for (difficulty, filename) in &manifest.charts {
            let chart = folder.join(filename);
            assert!(
                chart.is_file(),
                "{}: charts.{} points at missing {}",
                manifest_path.display(),
                difficulty.key(),
                chart.display()
            );
            charts += 1;
        }
        if let Some(cover) = &manifest.cover {
            assert!(
                folder.join(cover).is_file(),
                "{}: cover {cover} missing",
                manifest_path.display()
            );
        }
        if let Some(audio) = &manifest.audio {
            assert!(
                folder.join(audio).is_file(),
                "{}: audio {audio} missing",
                manifest_path.display()
            );
        }
        songs += 1;
    }

    assert!(songs >= 600, "only {songs} packages discovered");
    assert!(charts >= 2000, "only {charts} charts discovered");
    eprintln!("validated {songs} packages and {charts} chart files");
}
