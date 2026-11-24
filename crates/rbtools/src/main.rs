//! Development tools for RecollectBeat.
//!
//! Subcommands:
//!   ply2json <in.ply> <out.json>     arcade chart -> community JSON (lossless, validated)
//!   verify <chart.json>              parse and validate a chart, print a summary
//!   golden <in.ply> <chart.json>     check that a JSON chart equals the .ply it came from
//!   batch <src-dir> <out-dir>        convert every *.ply below a directory, mirroring the tree
//!   stats <src-dir> [--ply]          coverage report over *.json (or *.ply) files
//!
//! Every command exits non-zero on any problem and prints what was wrong; nothing is guessed.
//! The `.ply` reader itself lives in the library part (`rbtools::ply`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rbchart::Chart;
use rbtools::ply::parse_ply;

fn usage() -> &'static str {
    "usage: rbtools <command>\n\
     \n\
     ply2json <in.ply> <out.json>     convert one arcade chart, validated\n\
     verify <chart.json>              parse and validate a community chart\n\
     golden <in.ply> <chart.json>     compare a chart JSON against its .ply\n\
     batch <src-dir> <out-dir>        convert every .ply below src-dir\n\
     stats <dir> [--ply]              coverage report over .json (or .ply) files\n"
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("ply2json") if args.len() == 3 => ply2json(Path::new(&args[1]), Path::new(&args[2])),
        Some("verify") if args.len() == 2 => verify(Path::new(&args[1])),
        Some("golden") if args.len() == 3 => golden(Path::new(&args[1]), Path::new(&args[2])),
        Some("batch") if args.len() == 3 => batch(Path::new(&args[1]), Path::new(&args[2])),
        Some("stats") if args.len() == 2 || args.len() == 3 => stats(
            Path::new(&args[1]),
            args.get(2).map(String::as_str) == Some("--ply"),
        ),
        _ => {
            print!("{}", usage());
            return ExitCode::from(2);
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn read_ply(path: &Path) -> Result<Chart, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_ply(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn ply2json(src: &Path, dst: &Path) -> Result<(), String> {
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

fn verify(path: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let chart = Chart::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{}: OK", path.display());
    print_summary(&chart);
    Ok(())
}

fn golden(ply_path: &Path, json_path: &Path) -> Result<(), String> {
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

fn batch(src: &Path, dst: &Path) -> Result<(), String> {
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

fn stats(src: &Path, as_ply: bool) -> Result<(), String> {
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
        for n in &c.notes {
            notes_total += 1;
            *kinds.entry(n.kind).or_insert(0usize) += 1;
            *sides.entry(n.side).or_insert(0usize) += 1;
            *magic.entry(n.magicnumber).or_insert(0usize) += 1;
            if n.istop == 1 {
                top += 1;
            }
            if n.position < 0 && n.istop == 0 {
                random_lane += 1;
            }
            if n.magicnumber & 0x08 != 0 {
                chained += 1;
            }
            if n.magicnumber & 0x10 != 0 {
                sources += 1;
            }
            if n.source >= 0 {
                reflected += 1;
            }
            if n.kind == 4 {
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
