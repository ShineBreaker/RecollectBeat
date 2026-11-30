//! RecollectBeat chart file commands.
//!
//! The binary target only adapts command-line arguments and exit codes. These functions own
//! filesystem access and command behavior so they can be reused by tests and future tooling.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::ply::parse_ply;
use rbchart::{Chart, Kind};

fn read_ply(path: &Path) -> Result<Chart, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_ply(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn ply2json(src: &Path, dst: &Path) -> Result<(), String> {
    let chart = read_ply(src)?;
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(dst, chart.to_json()).map_err(|e| format!("{}: {e}", dst.display()))?;
    println!(
        "{} -> {} ({} notes, {} so points, {} bpm changes, version {})",
        src.display(),
        dst.display(),
        chart.notes.len(),
        chart.sopoints.len(),
        chart.bpmchanges.len(),
        chart.format_type
    );
    Ok(())
}

pub fn verify(path: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let chart = Chart::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{}: OK", path.display());
    print_summary(&chart);
    Ok(())
}

pub fn golden(ply_path: &Path, json_path: &Path) -> Result<(), String> {
    let from_ply = read_ply(ply_path)?;
    let text =
        std::fs::read_to_string(json_path).map_err(|e| format!("{}: {e}", json_path.display()))?;
    let from_json = Chart::from_json(&text).map_err(|e| format!("{}: {e}", json_path.display()))?;
    if from_ply == from_json {
        println!(
            "golden OK: {} == {}",
            ply_path.display(),
            json_path.display()
        );
        return Ok(());
    }
    // Report the first difference per section so a failure is actionable.
    let mut diffs = Vec::new();
    let (a, b) = (&from_ply, &from_json);
    for (name, x, y) in [
        ("header", a.header.to_string(), b.header.to_string()),
        ("type", a.format_type.to_string(), b.format_type.to_string()),
        ("startbpm", a.startbpm.to_string(), b.startbpm.to_string()),
        ("length", a.length.to_string(), b.length.to_string()),
    ] {
        if x != y {
            diffs.push(format!("{name}: {x} vs {y}"));
        }
    }
    if a.notes.len() != b.notes.len() {
        diffs.push(format!("note count {} vs {}", a.notes.len(), b.notes.len()));
    }
    for (i, (x, y)) in a.notes.iter().zip(b.notes.iter()).enumerate() {
        if x != y {
            diffs.push(format!("notes[{i}] differs: {x:?} vs {y:?}"));
            break;
        }
    }
    if a.bpmchanges.len() != b.bpmchanges.len() {
        diffs.push(format!(
            "bpm change count {} vs {}",
            a.bpmchanges.len(),
            b.bpmchanges.len()
        ));
    }
    if a.sopoints.len() != b.sopoints.len() {
        diffs.push(format!(
            "so point count {} vs {}",
            a.sopoints.len(),
            b.sopoints.len()
        ));
    }
    for (i, (x, y)) in a.sopoints.iter().zip(b.sopoints.iter()).enumerate() {
        if x != y {
            diffs.push(format!("sopoints[{i}] differs: {x:?} vs {y:?}"));
            break;
        }
    }
    Err(format!(
        "golden mismatch: {} vs {}\n{}",
        ply_path.display(),
        json_path.display(),
        diffs.join("\n")
    ))
}

pub fn batch(src: &Path, dst: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    walk(src, "ply", &mut files)?;
    files.sort();
    let mut ok = 0usize;
    let mut failures = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(src).map_err(|e| e.to_string())?;
        let out = dst.join(rel).with_extension("json");
        let converted = read_ply(f).and_then(|chart| {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
            }
            std::fs::write(&out, chart.to_json()).map_err(|e| format!("{}: {e}", out.display()))
        });
        match converted {
            Ok(()) => ok += 1,
            Err(e) => failures.push(e),
        }
    }
    println!(
        "converted {ok} of {} files into {}",
        files.len(),
        dst.display()
    );
    if !failures.is_empty() {
        for f in &failures {
            eprintln!("  failed: {f}");
        }
        return Err(format!("{} files failed", failures.len()));
    }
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

pub fn stats(src: &Path, as_ply: bool) -> Result<(), String> {
    let mut files = Vec::new();
    walk(src, if as_ply { "ply" } else { "json" }, &mut files)?;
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
    let mut failures = Vec::new();
    for f in &files {
        let chart = if as_ply {
            read_ply(f)
        } else {
            std::fs::read_to_string(f)
                .map_err(|e| format!("{}: {e}", f.display()))
                .and_then(|t| Chart::from_json(&t).map_err(|e| format!("{}: {e}", f.display())))
        };
        let c = match chart {
            Ok(c) => c,
            Err(e) => {
                failures.push(e);
                continue;
            }
        };
        *versions.entry(c.format_type).or_insert(0usize) += 1;
        for n in c.ordered_views() {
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
        }
    }
    println!("files: {} ({} failed)", files.len(), failures.len());
    println!("versions: {versions:?}");
    println!("notes: {notes_total}");
    println!("  by type: {kinds:?}  (0 tap, 1 long, 3 slide, 4 switch long)");
    println!("  by side: {sides:?}");
    println!("  top objects: {top}; random-lane: {random_lane}");
    println!("  source objects: {sources}; reflected: {reflected}; chained: {chained}");
    println!("  switch-long heads: {so_notes}");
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
