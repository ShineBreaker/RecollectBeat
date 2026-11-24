//! Playback tests on the committed synthetic chart.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rbchart::Chart;
use rbviewer_core::{frame_at_time, time_at_frame, Mode, Options, Playback};

const FIXTURE: &str = include_str!("../../../tests/fixtures/synthetic.json");
const PINNED: &str = include_str!("../../../tests/fixtures/synthetic.game-hash.txt");

#[test]
fn fixture_hash_matches_the_pinned_native_value() {
    let pinned: serde_json::Value = serde_json::from_str(PINNED).unwrap();
    let mut playback = Playback::new(chart(), Options::default()).unwrap();
    let hash = playback.run_to_end().expect("game mode hash");
    assert_eq!(
        format!("0x{hash:016x}"),
        pinned["hash"].as_str().unwrap(),
        "regenerate tests/fixtures/synthetic.game-hash.json only for an intended rule change"
    );
    assert_eq!(playback.frame(), pinned["frame"].as_i64().unwrap() as i32);
    assert_eq!(
        playback.game_state().unwrap().events,
        pinned["events"].as_u64().unwrap() as usize
    );
}

fn chart() -> Chart {
    Chart::from_json(FIXTURE).expect("synthetic fixture must validate")
}

fn options(mode: Mode, show_opponent: bool) -> Options {
    Options {
        mode,
        show_opponent,
        ..Options::default()
    }
}

fn scene_positions(playback: &Playback) -> BTreeMap<u32, (i32, i32)> {
    playback
        .scene()
        .notes
        .iter()
        .map(|n| (n.index, (n.x as i32, n.y as i32)))
        .collect()
}

#[test]
fn fixture_is_valid_and_complete() {
    let chart = chart();
    assert_eq!(chart.notes.len(), 20);
    assert_eq!(chart.sopoints.len(), 4);
    assert_eq!(chart.numgeneratednotes, 19);
    let info = rbviewer_core::ChartInfo::from_chart(&chart);
    assert_eq!(info.kinds.tap, 11);
    assert_eq!(info.kinds.long, 4);
    assert_eq!(info.kinds.slide, 3);
    assert_eq!(info.kinds.switch_long, 2);
    assert_eq!(info.sides, [11, 9]);
    assert!(info.has_switch_long);
    assert_eq!(info.time_markers, 1);
    assert_eq!(info.bpm_changes, 1);
}

#[test]
fn bounds_cover_the_pre_roll_and_the_tail() {
    let playback = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    // Note 11 starts at -100 ms and the loader truncates to -6 steps.
    assert_eq!(playback.first_frame(), -6);
    assert!((playback.first_time() - (-0.1)).abs() < 1e-9);
    // The chart is 6 s; the last switch point ends at 5.8 s and the viewer keeps a 2 s tail.
    assert_eq!(playback.end_frame(), 540);
    assert!((playback.end_time() - 9.0).abs() < 1e-9);
}

#[test]
fn judgement_events_are_exposed_for_sound() {
    let mut playback = Playback::new(chart(), options(Mode::Auto, true)).unwrap();
    playback.run_to_end();
    let events = playback.judgement_events();
    assert!(!events.is_empty());
    assert!(events.iter().any(|event| event.kind.as_str() == "hit"));
    assert!(events
        .iter()
        .all(|event| event.frame >= playback.first_frame()));
}

#[test]
fn timeline_density_covers_every_runtime_note() {
    let playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    for bins in [1, 7, 64, 512] {
        let density = playback.note_density(bins);
        assert_eq!(density.len(), bins);
        assert_eq!(
            density.iter().copied().sum::<u32>() as usize,
            playback.runtime().len(),
            "every runtime note must land in exactly one bin"
        );
    }
    assert!(playback.note_density(64).iter().any(|&count| count > 0));
}

#[test]
fn preview_object_reaches_its_target_pixel() {
    let mut playback = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    let note = playback.runtime().note(1).clone();
    let (tx, ty) = note.target_point();
    playback.advance_to(time_at_frame(note.arrival()));
    let scene = playback.scene();
    let seen = scene
        .notes
        .iter()
        .find(|n| n.index == 1)
        .expect("note 1 must be visible at its arrival");
    assert!(
        (seen.x - tx as f32).abs() <= 2.0 && (seen.y - ty as f32).abs() <= 2.0,
        "note 1 at ({}, {}), target ({tx}, {ty})",
        seen.x,
        seen.y
    );
    assert_eq!(seen.kind, 0);
    assert!(!seen.local);
}

#[test]
fn sampling_rate_does_not_change_the_result() {
    let reference = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    let end = reference.end_time();
    let mut hashes = Vec::new();

    for hz in [60.0_f64, 90.0, 120.0, 144.0, 165.0] {
        let mut playback = Playback::new(chart(), options(Mode::Game, false)).unwrap();
        let mut t = playback.first_time();
        while t < end {
            playback.advance_to(t);
            t += 1.0 / hz;
        }
        playback.advance_to(end);
        let hash = playback.hash().expect("game mode has a hash");
        assert_eq!(playback.frame(), playback.end_frame());
        hashes.push((hz, hash));
    }
    let first = hashes[0].1;
    for (hz, hash) in &hashes {
        assert_eq!(
            *hash, first,
            "sampling at {hz} Hz produced a different hash"
        );
    }

    let mut one_go = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    assert_eq!(one_go.run_to_end(), Some(first));
}

#[test]
fn seeking_back_rebuilds_the_same_state() {
    let mut playback = Playback::new(chart(), options(Mode::Game, true)).unwrap();
    playback.advance_to(2.0);
    let frame = playback.frame();
    let hash = playback.hash();
    let positions = scene_positions(&playback);
    assert!(!positions.is_empty());

    playback.advance_to(5.0);
    playback.advance_to(2.0);
    assert_eq!(playback.frame(), frame);
    assert_eq!(playback.hash(), hash);
    assert_eq!(scene_positions(&playback), positions);
}

#[test]
fn preview_shows_both_halves_and_game_hides_the_opponent() {
    let mut preview = Playback::new(chart(), options(Mode::Preview, true)).unwrap();
    // 2.4 s: note 7 (local) is in flight and note 8 (opponent) just spawned.
    preview.advance_to(2.4);
    let scene = preview.scene();
    assert!(scene.notes.iter().any(|n| n.local));
    assert!(scene.notes.iter().any(|n| !n.local));

    let mut game = Playback::new(chart(), options(Mode::Game, false)).unwrap();
    game.advance_to(2.4);
    assert!(game.scene().notes.iter().all(|n| n.local));

    let mut both = Playback::new(chart(), options(Mode::Game, true)).unwrap();
    both.advance_to(2.4);
    assert!(both.scene().notes.iter().any(|n| !n.local));
}

#[test]
fn invalid_side_is_rejected() {
    let options = Options {
        player_side: 2,
        ..Options::default()
    };
    let err = match Playback::new(chart(), options) {
        Ok(_) => panic!("player_side 2 must be rejected"),
        Err(err) => err,
    };
    assert!(err.contains("player_side"));
}

#[test]
fn frame_mapping_is_stable_across_samples() {
    assert_eq!(frame_at_time(0.0), 0);
    assert_eq!(frame_at_time(time_at_frame(1234)), 1234);
    assert_eq!(frame_at_time(-0.1), -6);
}

/// Optional integration test against real charts: point `RB_CHART_DIR` at the converted corpus.
#[test]
fn real_charts_load_and_finish() {
    let Ok(dir) = std::env::var("RB_CHART_DIR") else {
        eprintln!("RB_CHART_DIR not set: real-chart playback test skipped");
        return;
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("RB_CHART_DIR must be readable")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no JSON charts under {dir}");
    for file in files.into_iter().take(3) {
        let text = std::fs::read_to_string(&file).unwrap();
        let chart = Chart::from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let mut playback = Playback::new(chart, Options::default())
            .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let hash = playback.run_to_end();
        assert!(hash.is_some(), "{}: no hash", file.display());
        eprintln!(
            "{}: {} notes, frame {}, hash {:016x}",
            file.file_name().unwrap().to_string_lossy(),
            playback.info().notes,
            playback.frame(),
            hash.unwrap()
        );
    }
}
