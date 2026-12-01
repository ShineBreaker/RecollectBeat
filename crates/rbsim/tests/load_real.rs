//! Load-time verification against the real game: every runtime note record of the sampled songs
//! must match field by field.
//!
//! Skips when `RB_FIXTURE_DIR` is unset (the fixtures are derived from the arcade data and are not
//! part of the repository).

mod common;

use rbsim::Runtime;

fn check_song(dir: &std::path::Path, song: &common::SongInfo) {
    let chart = common::chart(dir, &song.chart);
    let rows = common::notes(dir, &song.key);
    assert_eq!(rows.len(), song.numnotes, "{}: note count", song.key);

    let has_random_lanes = chart.notes.iter().any(|n| !n.is_top() && n.position < 0);
    let seed = match song.seed {
        Some(s) => s,
        None => {
            // A chart without random-lane objects produces the same lanes for every seed; a chart
            // that does have them cannot be verified without the recorded seed.
            assert!(
                !has_random_lanes,
                "{}: no recorded seed but the chart has random-lane objects",
                song.key
            );
            0x6b04_d9dc
        }
    };
    let runtime = Runtime::build(&chart, seed, song.player_side);
    assert_eq!(runtime.len(), rows.len());

    let mut failures: Vec<String> = Vec::new();
    let mut counts: Vec<(&str, usize)> = Vec::new();
    let check = |name: &str,
                 expected: i32,
                 got: i32,
                 note: &common::NoteRow,
                 failures: &mut Vec<String>| {
        if expected != got {
            failures.push(format!(
                "{}: note {} {}: game {} / sim {}",
                song.key, note.idx, name, expected, got
            ));
        }
    };

    for (i, row) in rows.iter().enumerate() {
        let note = runtime.note(i);
        check(
            "startF",
            row.start_frames,
            note.start_frames,
            row,
            &mut failures,
        );
        check("flyF", row.fly_frames, note.fly_frames, row, &mut failures);
        check("lolF", row.lol_frames, note.lol_frames, row, &mut failures);
        check("lane160", row.lane160, note.lane160, row, &mut failures);
        check("t190", row.t190, note.t190, row, &mut failures);
        check("lane184", row.lane184, note.lane184, row, &mut failures);
        check("f154", row.f154, note.dur154, row, &mut failures);
        check(
            "eff168",
            row.final_slot,
            note.final_slot,
            row,
            &mut failures,
        );
        check("rnd16c", row.rnd16c, note.rnd16c, row, &mut failures);
        check(
            "rndpos170",
            row.rndpos170,
            note.rndpos170,
            row,
            &mut failures,
        );
        let expected_f148 = i32::from(note.side != song.player_side);
        check(
            "f148",
            expected_f148,
            i32::from(note.f148),
            row,
            &mut failures,
        );
        counts.push(("notes checked", i + 1));
    }
    // The route side is a derived rule: local objects use screen half 1.
    for (i, row) in rows.iter().enumerate() {
        let note = runtime.note(i);
        let expected = i32::from(note.f148 == 0);
        check(
            "route_side",
            expected,
            note.route_side as i32,
            row,
            &mut failures,
        );
    }
    // ---- entry points ---------------------------------------------------------------------
    // A source object appears at its entry point; a reflected object appears at its source's
    // target point (one or two logic steps along at the uncapped 74.7 Hz rate, hence the small
    // distance tolerance). The captured 60 Hz run has only source objects.
    let mut source_exact = 0usize;
    let mut source_total = 0usize;
    let mut reflected_near = 0usize;
    let mut reflected_total = 0usize;
    let mut reflected_max = 0.0f64;
    for (i, row) in rows.iter().enumerate() {
        if row.first_x < 0 {
            continue;
        }
        let note = runtime.note(i);
        if note.source_index().is_none() {
            source_total += 1;
            if (row.first_x, row.first_y) == note.entry {
                source_exact += 1;
            } else if failures.len() < 40 {
                failures.push(format!(
                    "{}: note {} first seen at ({}, {}) but entry is {:?}",
                    song.key, row.idx, row.first_x, row.first_y, note.entry
                ));
            }
        } else {
            reflected_total += 1;
            let dx = f64::from(row.first_x - note.entry.0);
            let dy = f64::from(row.first_y - note.entry.1);
            let d = (dx * dx + dy * dy).sqrt();
            reflected_max = reflected_max.max(d);
            if d <= 25.0 {
                reflected_near += 1;
            }
        }
    }
    println!(
        "{}: source entry positions {}/{} exact; reflected entries within 25 px {}/{} (max {:.1} px)",
        song.key, source_exact, source_total, reflected_near, reflected_total, reflected_max
    );
    assert!(
        source_total == 0 || source_exact as f64 / source_total as f64 >= 0.9,
        "{}: only {}/{} source entry points exact",
        song.key,
        source_exact,
        source_total
    );
    assert!(
        reflected_total == 0 || reflected_near as f64 / reflected_total as f64 >= 0.85,
        "{}: only {}/{} reflected entries within 25 px",
        song.key,
        reflected_near,
        reflected_total
    );

    println!(
        "{}: {} notes, seed {}, player side {} -> {} mismatches",
        song.key,
        rows.len(),
        match song.seed {
            Some(s) => format!("0x{s:08x}"),
            None => "unrecorded (chart has no random lanes)".to_string(),
        },
        song.player_side,
        failures.len()
    );
    if !failures.is_empty() {
        for f in failures.iter().take(40) {
            println!("  {f}");
        }
        panic!("{} field mismatches", failures.len());
    }
}

#[test]
fn runtime_table_matches_the_game() {
    let Some(dir) = common::fixture_dir() else {
        eprintln!("RB_FIXTURE_DIR not set; skipping real-data load test");
        return;
    };
    let songs = common::songs(&dir);
    assert_eq!(songs.len(), 4, "expected run4 + two run3 songs + run1");
    for song in &songs {
        check_song(&dir, song);
    }
}
