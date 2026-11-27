//! Debug helper: replay the probe taps against the fixture and print what the simulation did
//! around one tap.
//!
//! ```text
//! RB_FIXTURE_DIR=... cargo run -p rbsim --example trace_tap -- <note> <latency>
//! ```
//!
//! This is a development tool, not part of the simulation contract.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rbchart::Kind;
use rbsim::judge::point_in_rect;
use rbsim::sim::{OnTimeOpponent, Sim, Touch};
use rbsim::Runtime;

fn table(path: &Path) -> Vec<HashMap<String, String>> {
    let text = std::fs::read_to_string(path).expect("read tsv");
    let mut lines = text.lines();
    let header: Vec<String> = lines
        .next()
        .expect("header")
        .split('\t')
        .map(|s| s.to_string())
        .collect();
    lines
        .filter(|l| !l.is_empty())
        .map(|line| {
            line.split('\t')
                .zip(header.iter())
                .map(|(v, k)| (k.clone(), v.to_string()))
                .collect()
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let note: usize = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(55);
    let latency: i32 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(2);
    let dir = PathBuf::from(
        std::env::var_os("RB_FIXTURE_DIR").expect("set RB_FIXTURE_DIR to the fixture directory"),
    );
    let text = std::fs::read_to_string(dir.join("2l01_zankokunatenshi_b.json")).expect("chart");
    let chart = rbchart::Chart::from_json(&text).expect("valid chart");
    let runtime = Runtime::build(&chart, 0x6b04_d9dc, 0);
    let taps: Vec<HashMap<String, String>> = table(&dir.join("taps-run4.tsv"))
        .into_iter()
        .filter(|r| r.get("grade").map(|g| g != "SKIP").unwrap_or(false))
        .collect();
    let mut press: Vec<(usize, i32, i32, i32, String)> = Vec::new();
    for t in &taps {
        let n: usize = t["note"].parse().unwrap();
        let c0w: i32 = t["c0_at_write"].parse().unwrap();
        let gx: i32 = t["game_x"].parse().unwrap();
        let gy: i32 = t["game_y"].parse().unwrap();
        let arrival = runtime.note(n).arrival();
        press.push((n, arrival - c0w + latency, gx, gy, t["grade"].clone()));
    }
    let target = press
        .iter()
        .find(|p| p.0 == note)
        .expect("target tap")
        .clone();
    println!(
        "target note {} press frame {} tap ({}, {}) game {}",
        target.0, target.1, target.2, target.3, target.4
    );
    let min_start = runtime
        .notes()
        .iter()
        .map(|n| n.start_frames)
        .min()
        .unwrap_or(-150);
    let start = min_start - 2;
    let mut sim = Sim::new(runtime, start, Box::new(OnTimeOpponent));
    let mut frame = start;
    let last = target.1 + 8;
    while frame <= last {
        let mut touches: Vec<Touch> = Vec::new();
        for (_, s, gx, gy, _) in &press {
            if frame == *s {
                touches.push(Touch::new_press(*gx, *gy));
            } else if frame == s + 1 || frame == s + 2 {
                touches.push(Touch::hold(*gx, *gy));
            }
        }
        sim.step(&touches);
        if frame >= target.1 - 4 {
            let actor = sim
                .actors()
                .iter()
                .find(|a| a.note_index == note)
                .map(|a| {
                    format!(
                        "c0 {} at ({}, {}) waiting {} alive {}",
                        a.c0, a.x, a.y, a.waiting, a.alive
                    )
                })
                .unwrap_or_else(|| "no actor".to_string());
            let events: Vec<String> = sim
                .log()
                .events()
                .iter()
                .filter(|e| e.frame == frame)
                .map(|e| {
                    format!(
                        "n{} p{} {} {} c0 {} ({}, {})",
                        e.note_index,
                        e.player,
                        e.kind.as_str(),
                        e.grade.as_str(),
                        e.c0,
                        e.x,
                        e.y
                    )
                })
                .collect();
            let hit_by: Vec<String> = sim
                .actors()
                .iter()
                .filter(|a| a.alive)
                .filter(|a| {
                    let n = sim.runtime().note(a.note_index);
                    let kind = Kind::from_code(n.kind.code()).unwrap_or(Kind::Tap);
                    point_in_rect(
                        kind,
                        n.top,
                        n.t190,
                        a.x,
                        a.y,
                        target.2,
                        target.3,
                        sim.runtime().geo().judge_line(n.route_side),
                    )
                })
                .map(|a| format!("n{} c0 {} ({}, {})", a.note_index, a.c0, a.x, a.y))
                .collect();
            println!("frame {frame}: {actor} | events {events:?} | rect contains tap: {hit_by:?}");
        }
        frame += 1;
    }
}
