//! RecollectBeat chart file commands.
//!
//! The binary target only adapts command-line arguments and exit codes. These functions own
//! filesystem access and command behavior so they can be reused by tests and other tooling.
//! They operate on community JSON charts only; converting other chart sources is out of scope
//! for this repository.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rbchart::{Chart, Kind};

fn read_json_chart(path: &Path) -> Result<Chart, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Chart::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn analyze(path: &Path) -> Result<(), String> {
    let features = rbchart::analysis::analyze_chart(&read_json_chart(path)?)?;
    println!(
        "{}",
        serde_json::to_string(&features).map_err(|error| error.to_string())?
    );
    Ok(())
}

pub fn verify(path: &Path) -> Result<(), String> {
    let chart = read_json_chart(path)?;
    println!("{}: OK", path.display());
    print_summary(&chart);
    Ok(())
}

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        if p.is_dir() {
            walk(&p, ext, out)?;
        } else if p.extension().map(|e| e == ext).unwrap_or(false) {
            out.push(p);
        }
    }
    Ok(())
}

pub fn stats(src: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    walk(src, "json", &mut files)?;
    files.sort();
    let mut kinds = BTreeMap::new();
    let mut versions = BTreeMap::new();
    let mut sides = BTreeMap::new();
    let mut magic = BTreeMap::new();
    let mut notes_total = 0usize;
    let mut top = 0usize;
    let mut random_lane = 0usize;
    let mut chained = 0usize;
    let mut sources = 0usize;
    let mut reflected = 0usize;
    let mut so_notes = 0usize;
    let mut slider_notes = 0usize;
    let mut failures = Vec::new();
    for f in &files {
        let c = match read_json_chart(f) {
            Ok(c) => c,
            Err(e) => {
                failures.push(e);
                continue;
            }
        };
        *versions.entry(c.format_type).or_insert(0usize) += 1;
        for n in c
            .ordered_views()
            .map_err(|error| format!("{}: {error}", f.display()))?
        {
            notes_total += 1;
            *kinds.entry(n.kind.code()).or_insert(0usize) += 1;
            *sides.entry(n.side.index() as u8).or_insert(0usize) += 1;
            let raw = &c.notes[n.index];
            *magic.entry(raw.magicnumber).or_insert(0usize) += 1;
            if n.top {
                top += 1;
            }
            if !n.top && n.lane.is_none() {
                random_lane += 1;
            }
            if n.chained {
                chained += 1;
            }
            if n.source {
                sources += 1;
            }
            if n.reflected_from.is_some() {
                reflected += 1;
            }
            if n.kind == Kind::SwitchLong {
                so_notes += 1;
            }
            if n.kind == Kind::Slider {
                slider_notes += 1;
            }
        }
    }
    println!("files: {} ({} failed)", files.len(), failures.len());
    println!("versions: {versions:?}");
    println!("notes: {notes_total}");
    println!("  by type: {kinds:?}  (0 tap, 1 long, 2 slider, 3 slide, 4 switch long)");
    println!("  by side: {sides:?}");
    println!("  top objects: {top}; random-lane: {random_lane}");
    println!("  source objects: {sources}; reflected: {reflected}; chained: {chained}");
    println!("  switch-long heads: {so_notes}; slider heads: {slider_notes}");
    let distinct_magic = magic.len();
    println!("  distinct magic values: {distinct_magic}");
    for f in failures.iter().take(20) {
        eprintln!("  failed: {f}");
    }
    if !failures.is_empty() {
        return Err(format!("{} files failed to parse", failures.len()));
    }
    Ok(())
}

fn print_summary(c: &Chart) {
    let mut kinds = BTreeMap::new();
    for n in &c.notes {
        *kinds.entry(n.kind).or_insert(0usize) += 1;
    }
    println!(
        "  version {}, startbpm {}, length {} ms, {} notes {kinds:?}, {} so points, {} bpm changes",
        c.format_type,
        c.startbpm,
        c.length,
        c.notes.len(),
        c.sopoints.len(),
        c.bpmchanges.len()
    );
}
