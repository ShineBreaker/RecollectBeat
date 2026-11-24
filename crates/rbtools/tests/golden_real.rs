//! Golden test against the real arcade data.
//!
//! Skipped unless `RB_ARCADE_PLY_DIR` points at the `data/sound/ply2` directory of the game data
//! (data version `MBR:J:A:A:2019121100`); nothing from the game ships in this repository. With it
//! set, every chart must parse, convert to JSON, read back and compare equal, and the whole corpus
//! must have the known size and fingerprint (FNV-1a over all file bytes, so a different data version
//! cannot pass by accident).

use std::path::PathBuf;

fn ply_files() -> Vec<PathBuf> {
    let dir = match std::env::var("RB_ARCADE_PLY_DIR") {
        Ok(d) => PathBuf::from(d),
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    collect(&dir, &mut out);
    out.sort();
    out
}

fn collect(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().map(|e| e == "ply").unwrap_or(false) {
            out.push(p);
        }
    }
}

fn fnv1a(bytes: &[u8], hash: &mut u64) {
    for b in bytes {
        *hash ^= u64::from(*b);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

#[test]
fn every_shipped_chart_round_trips() {
    let files = ply_files();
    if files.is_empty() {
        eprintln!("RB_ARCADE_PLY_DIR not set: real-data golden test skipped");
        return;
    }
    let mut failures = Vec::new();
    let mut notes = 0usize;
    let mut bytes_total = 0usize;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for f in &files {
        let raw = match std::fs::read(f) {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!("{}: {e}", f.display()));
                continue;
            }
        };
        bytes_total += raw.len();
        fnv1a(&raw, &mut hash);
        let chart = match rbtools::ply::parse_ply(&raw) {
            Ok(c) => c,
            Err(e) => {
                failures.push(format!("{}: {e}", f.display()));
                continue;
            }
        };
        notes += chart.notes.len();
        match rbchart::Chart::from_json(&chart.to_json()) {
            Ok(back) if back == chart => {}
            Ok(_) => failures.push(format!("{}: JSON round trip differs", f.display())),
            Err(e) => failures.push(format!("{}: {e}", f.display())),
        }
    }
    assert!(
        failures.is_empty(),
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

    // MBR:J:A:A:2019121100 (fingerprint = FNV-1a 64 over every file's bytes, sorted by path)
    assert_eq!(files.len(), 2315, "chart count of this data version");
    assert_eq!(notes, 1_818_146, "object count of this data version");
    assert_eq!(bytes_total, 79_266_114, "total bytes of this data version");
    assert_eq!(hash, 0x24ff_4acd_392b_6762, "FNV-1a of this data version");
}
