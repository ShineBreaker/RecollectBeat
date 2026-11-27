//! Native determinism helper: run a chart to the end and print the judgement hash.
//!
//! The browser smoke test calls `Viewer::run_to_end()` on the same chart and compares against the
//! value printed here. This is the native/wasm parity check for the shared core and the pinned
//! fixture hash.

use std::env;
use std::fs;

use rbviewer_core::{Mode, Options, Playback};
use serde_json::json;

fn usage() -> ! {
    eprintln!(
        "usage: rbviewer-hash <chart.json> [--seed N|0xN] [--side 0|1] [--opponent] [--preview] [--hi-speed K]"
    );
    std::process::exit(2);
}

fn parse_seed(text: &str) -> u32 {
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16)
    } else {
        text.parse::<u32>()
    };
    value.unwrap_or_else(|_| {
        eprintln!("invalid seed: {text}");
        std::process::exit(2);
    })
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let Some(path) = args.get(1) else { usage() };

    let mut options = Options::default();
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => {
                let Some(value) = args.get(i + 1) else {
                    usage()
                };
                options.seed = parse_seed(value);
                i += 2;
            }
            "--side" => {
                let Some(value) = args.get(i + 1) else {
                    usage()
                };
                options.player_side = match value.as_str() {
                    "0" => 0,
                    "1" => 1,
                    _ => {
                        eprintln!("side must be 0 or 1");
                        std::process::exit(2);
                    }
                };
                i += 2;
            }
            "--opponent" => {
                options.show_opponent = true;
                i += 1;
            }
            "--preview" => {
                options.mode = Mode::Preview;
                i += 1;
            }
            "--hi-speed" => {
                let Some(value) = args.get(i + 1) else {
                    usage()
                };
                options.hi_speed = value.parse::<f32>().unwrap_or_else(|_| {
                    eprintln!("invalid hi-speed: {value}");
                    std::process::exit(2);
                });
                i += 2;
            }
            other => {
                eprintln!("unknown argument: {other}");
                usage();
            }
        }
    }

    let text = fs::read_to_string(path).unwrap_or_else(|error| {
        eprintln!("cannot read {path}: {error}");
        std::process::exit(1);
    });
    let mut playback = Playback::from_json(&text, options).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(1);
    });
    let hash = playback.run_to_end();
    let state = playback.game_state();
    let value = json!({
        "hash": hash.map(|h| format!("0x{h:016x}")),
        "frame": playback.frame(),
        "events": state.as_ref().map(|s| s.events),
        "notes": playback.info().notes,
        "options": {
            "seed": options.seed,
            "seed_hex": format!("0x{:08x}", options.seed),
            "player_side": options.player_side,
            "show_opponent": options.show_opponent,
            "mode": options.mode.as_str(),
            "hi_speed": options.hi_speed,
        },
    });
    println!("{}", serde_json::to_string_pretty(&value).unwrap());
}
