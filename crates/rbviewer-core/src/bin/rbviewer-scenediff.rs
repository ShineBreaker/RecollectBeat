//! Device-vs-host scene diff: replay an Android debug dump on the host and compare the
//! visible scene object by object.
//!
//! The playback core is deterministic, so a host replay with the dump's own inputs must
//! reproduce the same positions bit for bit. `scene-match` means remaining visual differences
//! are in the renderer (surface, skin, scaling); `scene-diverged` means the device is not
//! running the inputs it reports (config echo mismatch, stale build, input routing).
//!
//! The dump is written by the Android debug mode (`nativeDebugJson`); the chart must be the
//! same community JSON file the device loaded.

use std::env;
use std::fs;

use rbviewer_core::{Mode, Options, Playback};
use serde_json::{json, Value};

fn usage() -> ! {
    eprintln!("usage: rbviewer-scenediff <dump.json> --chart <chart.json>");
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let Some(dump_path) = args.get(1) else {
        usage()
    };
    let mut chart_path: Option<&String> = None;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--chart" => {
                let Some(value) = args.get(i + 1) else {
                    usage()
                };
                chart_path = Some(value);
                i += 2;
            }
            other => {
                eprintln!("unknown argument: {other}");
                usage();
            }
        }
    }
    let Some(chart_path) = chart_path else {
        usage()
    };

    let dump_text = fs::read_to_string(dump_path).unwrap_or_else(|error| {
        eprintln!("cannot read {dump_path}: {error}");
        std::process::exit(1);
    });
    let dump: Value = serde_json::from_str(&dump_text).unwrap_or_else(|error| {
        eprintln!("dump is not valid JSON: {error}");
        std::process::exit(1);
    });
    let session = &dump["session"];
    if session.is_null() {
        eprintln!("dump has no session object (the playfield may have been idle)");
        std::process::exit(1);
    }

    let options = Options {
        seed: session["seed"].as_u64().unwrap_or(0) as u32,
        player_side: session["player_side"].as_u64().unwrap_or(0) as u8,
        show_opponent: session["show_opponent"].as_bool().unwrap_or(false),
        mode: Mode::parse(session["mode"].as_str().unwrap_or("game")).unwrap_or_else(|| {
            eprintln!("unknown mode in dump");
            std::process::exit(1);
        }),
        fall_mode: rbviewer_core::FallMode::Arcade,
        hi_speed: session["hi_speed"].as_f64().unwrap_or(1.0) as f32,
        gauge_mode: match session["gauge"].as_str().unwrap_or("standard") {
            "hard" => rbsim::GaugeMode::Hard,
            _ => rbsim::GaugeMode::Standard,
        },
        // Dumps written before the judgement-area feature carry no value; they were recorded
        // with the arcade rectangle.
        judge_area_percent: session["judge_area_percent"].as_u64().unwrap_or(100) as u16,
        mods: Default::default(),
    };

    let chart_text = fs::read_to_string(chart_path).unwrap_or_else(|error| {
        eprintln!("cannot read {chart_path}: {error}");
        std::process::exit(1);
    });
    let mut playback = Playback::from_json(&chart_text, options).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(1);
    });
    let chart_time = session["chart_time"].as_f64().unwrap_or(0.0);
    playback.advance_to(chart_time).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(1);
    });

    // Per-index runtime facts the dump carries alongside the scene position.
    let dump_notes = session["notes"].as_array().cloned().unwrap_or_default();
    let host_notes = playback
        .scene()
        .notes
        .iter()
        .map(|note| {
            let runtime = playback.runtime().notes().get(note.index as usize);
            json!({
                "index": note.index,
                "x": note.x,
                "y": note.y,
                "c0": note.c0,
                "top": note.top,
                "local": note.local,
                "kind": note.kind,
                "head_done": note.head_done,
                "waiting": note.waiting,
                "entry": runtime.map(|note| note.entry),
                "target": runtime.map(|note| note.target_point()),
                "final_slot": runtime.map(|note| note.final_slot),
                "route_side": runtime.map(|note| note.route_side),
            })
        })
        .collect::<Vec<_>>();

    let host_by_index: std::collections::HashMap<u64, &Value> = host_notes
        .iter()
        .filter_map(|note| note["index"].as_u64().map(|index| (index, note)))
        .collect();
    let dump_index_set: std::collections::HashSet<u64> = dump_notes
        .iter()
        .filter_map(|note| note["index"].as_u64())
        .collect();
    let host_index_set: std::collections::HashSet<u64> = host_by_index.keys().copied().collect();

    let fields = [
        "x",
        "y",
        "c0",
        "top",
        "local",
        "kind",
        "head_done",
        "waiting",
        "entry",
        "target",
        "final_slot",
        "route_side",
    ];
    let mut mismatches: Vec<Value> = Vec::new();
    let mut mismatch_total = 0usize;
    for dump_note in &dump_notes {
        let Some(index) = dump_note["index"].as_u64() else {
            continue;
        };
        let Some(host_note) = host_by_index.get(&index) else {
            continue;
        };
        for field in fields {
            if dump_note[field] != host_note[field] {
                mismatch_total += 1;
                if mismatches.len() < 50 {
                    mismatches.push(json!({
                        "index": index,
                        "field": field,
                        "device": dump_note[field],
                        "host": host_note[field],
                    }));
                }
            }
        }
    }

    let missing_in_host: Vec<u64> = dump_index_set
        .difference(&host_index_set)
        .copied()
        .collect();
    let missing_in_device: Vec<u64> = host_index_set
        .difference(&dump_index_set)
        .copied()
        .collect();
    let compared = dump_index_set.intersection(&host_index_set).count();

    let dump_frame = session["playback_frame"].as_i64().unwrap_or(-1);
    let host_frame = i64::from(playback.frame());
    let verdict = if mismatch_total == 0
        && missing_in_host.is_empty()
        && missing_in_device.is_empty()
        && dump_frame == host_frame
    {
        "scene-match"
    } else {
        "scene-diverged"
    };

    let report = json!({
        "verdict": verdict,
        "echo": {
            "title": session["title"],
            "difficulty": session["difficulty"],
            "player_side": options.player_side,
            "seed": options.seed,
            "hi_speed": options.hi_speed,
            "show_opponent": options.show_opponent,
            "gauge": options.gauge_mode.as_str(),
            "chart_time": chart_time,
        },
        "frame": {
            "device": dump_frame,
            "host": host_frame,
            "delta": host_frame - dump_frame,
        },
        "counts": {
            "device": dump_index_set.len(),
            "host": host_index_set.len(),
            "compared": compared,
        },
        "missing_in_host": missing_in_host,
        "missing_in_device": missing_in_device,
        "mismatch_total": mismatch_total,
        "mismatches": mismatches,
        "renderer": dump["renderer"],
        "visual": dump["visual"],
        "skin_loaded": dump["skin_loaded"],
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&report).unwrap_or_else(|_| report.to_string())
    );
    if verdict == "scene-match" {
        std::process::exit(0);
    }
    std::process::exit(1);
}
