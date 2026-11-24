//! Reading the fixture tables exported from the real game captures.
//!
//! The tables live outside the crate (they are derived from the original data and must not be
//! committed): point `RB_FIXTURE_DIR` at `.agents/workfile/worker/m2core/fixtures/`. Every test
//! that needs them skips when the variable is unset, so `cargo test` passes on a clean checkout.

#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn fixture_dir() -> Option<PathBuf> {
    std::env::var_os("RB_FIXTURE_DIR").map(PathBuf::from)
}

/// One row of `songs.tsv`.
#[derive(Debug, Clone)]
pub struct SongInfo {
    pub key: String,
    pub log: String,
    pub song_index: i32,
    pub numnotes: usize,
    pub seed: Option<u32>,
    pub player_side: u8,
    pub chart: String,
    pub win_a: [i32; 8],
    pub win_b: [i32; 8],
    pub geo: [i32; 12],
}

/// Generic TSV reader: a header line and string cells.
pub fn read_tsv(path: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let mut lines = text.lines();
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let columns: Vec<&str> = header.split('\t').collect();
    let mut rows = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let cells: Vec<String> = line.split('\t').map(|c| c.to_string()).collect();
        assert_eq!(
            cells.len(),
            columns.len(),
            "{}: row has {} cells, header {}",
            path.display(),
            cells.len(),
            columns.len()
        );
        rows.push(cells);
    }
    rows
}

/// A row with named columns.
pub struct Table {
    pub columns: HashMap<String, usize>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn read(path: &Path) -> Table {
        let text = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let mut lines = text.lines();
        let header = lines.next().unwrap_or("");
        let names: Vec<&str> = header.split('\t').collect();
        let columns = names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.to_string(), i))
            .collect();
        let mut rows = Vec::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let cells: Vec<String> = line.split('\t').map(|c| c.to_string()).collect();
            assert_eq!(cells.len(), names.len(), "{}: bad row", path.display());
            rows.push(cells);
        }
        Table { columns, rows }
    }

    pub fn col(&self, name: &str) -> usize {
        *self
            .columns
            .get(name)
            .unwrap_or_else(|| panic!("column {name} missing"))
    }

    pub fn i32(&self, row: &[String], name: &str) -> i32 {
        row[self.col(name)].parse().unwrap()
    }

    pub fn i64(&self, row: &[String], name: &str) -> i64 {
        row[self.col(name)].parse().unwrap()
    }

    pub fn f64(&self, row: &[String], name: &str) -> f64 {
        row[self.col(name)].parse().unwrap()
    }

    pub fn str<'a>(&self, row: &'a [String], name: &str) -> &'a str {
        &row[self.col(name)]
    }
}

pub fn songs(dir: &Path) -> Vec<SongInfo> {
    let table = Table::read(&dir.join("songs.tsv"));
    let mut out = Vec::new();
    for row in &table.rows {
        let seed = table.str(row, "seed");
        let seed = if seed == "-1" {
            None
        } else {
            Some(u32::from_str_radix(seed, 16).expect("seed"))
        };
        let parse8 = |name: &str| {
            let mut a = [0i32; 8];
            for (i, v) in table.str(row, name).split(' ').enumerate() {
                a[i] = v.parse().expect("window value");
            }
            a
        };
        let mut geo = [0i32; 12];
        for (i, v) in table.str(row, "geo").split(' ').enumerate() {
            geo[i] = v.parse().expect("geo value");
        }
        out.push(SongInfo {
            key: table.str(row, "key").to_string(),
            log: table.str(row, "log").to_string(),
            song_index: table.i32(row, "song_index"),
            numnotes: table.i32(row, "numnotes") as usize,
            seed,
            player_side: table.i32(row, "player_side") as u8,
            chart: table.str(row, "chart").to_string(),
            win_a: parse8("winA"),
            win_b: parse8("winB"),
            geo,
        });
    }
    out
}

/// One runtime note record (the game's 0x194-byte record, fields named after the offsets).
#[derive(Debug, Clone)]
pub struct NoteRow {
    pub idx: usize,
    pub id: i32,
    pub src: i32,
    pub nref: i32,
    pub side: i32,
    pub istop: i32,
    pub kind: i32,
    pub lol_ms: i32,
    pub pos: i32,
    pub magic: i32,
    pub start_frames: i32,
    pub fly_frames: i32,
    pub lol_frames: i32,
    pub lane160: i32,
    pub f154: i32,
    pub final_slot: i32,
    pub rnd16c: i32,
    pub rndpos170: i32,
    pub lane184: i32,
    pub t190: i32,
    /// First frame at which the game's sampler saw a live actor of this note, and its pixel.
    pub first_frame: i32,
    pub first_x: i32,
    pub first_y: i32,
}

fn u32_as_i32(v: i64) -> i32 {
    if v > i64::from(i32::MAX) {
        (v - (1i64 << 32)) as i32
    } else {
        v as i32
    }
}

pub fn notes(dir: &Path, key: &str) -> Vec<NoteRow> {
    let table = Table::read(&dir.join(format!("notes-{key}.tsv")));
    table
        .rows
        .iter()
        .map(|r| NoteRow {
            idx: table.i32(r, "idx") as usize,
            id: table.i32(r, "id"),
            src: table.i32(r, "src"),
            nref: table.i32(r, "nref"),
            side: table.i32(r, "side"),
            istop: table.i32(r, "istop"),
            kind: table.i32(r, "type"),
            lol_ms: table.i32(r, "lol_ms"),
            pos: table.i32(r, "pos"),
            magic: table.i32(r, "magic"),
            start_frames: table.i32(r, "startF"),
            fly_frames: table.i32(r, "flyF"),
            lol_frames: table.i32(r, "lolF"),
            lane160: table.i32(r, "lane160"),
            f154: table.i32(r, "f154"),
            final_slot: table.i32(r, "eff168"),
            rnd16c: u32_as_i32(table.i64(r, "rnd16c")),
            rndpos170: u32_as_i32(table.i64(r, "rndpos170")),
            lane184: table.i32(r, "lane184"),
            t190: table.i32(r, "t190"),
            first_frame: table.i32(r, "first_frame"),
            first_x: table.i32(r, "first_x"),
            first_y: table.i32(r, "first_y"),
        })
        .collect()
}

/// Per-frame motion observation of one live, unjudged object.
#[derive(Debug, Clone)]
pub struct Obs {
    pub frame: i32,
    pub note: usize,
    pub stamp: i32,
    pub c0: i32,
    pub x: i32,
    pub y: i32,
    pub c0m: f64,
    pub counter: i32,
    pub scale: f64,
    pub progress: f64,
}

pub fn observations(dir: &Path, key: &str) -> Vec<Obs> {
    let table = Table::read(&dir.join(format!("obs-{key}.tsv")));
    table
        .rows
        .iter()
        .map(|r| Obs {
            frame: table.i32(r, "frame"),
            note: table.i32(r, "idx") as usize,
            stamp: table.i32(r, "stamp"),
            c0: table.i32(r, "c0"),
            x: table.i32(r, "x"),
            y: table.i32(r, "y"),
            c0m: table.f64(r, "c0m"),
            counter: table.i32(r, "counter"),
            scale: table.f64(r, "scale"),
            progress: table.f64(r, "progress"),
        })
        .collect()
}

/// Both player structs, one row per frame and side.
#[derive(Debug, Clone, Default)]
pub struct PlayerFrame {
    pub frame: i32,
    pub counters: [u32; 5],
    pub buckets: [u32; 8],
    pub combo: u32,
    pub max_combo: u32,
    pub total: u32,
    pub long_events: u32,
    pub gauge: i32,
}

pub fn player_frames(dir: &Path, key: &str) -> Vec<(PlayerFrame, PlayerFrame)> {
    let table = Table::read(&dir.join(format!("players-{key}.tsv")));
    let mut by_frame: HashMap<i32, (Option<PlayerFrame>, Option<PlayerFrame>)> = HashMap::new();
    for r in &table.rows {
        let side = table.i32(r, "side") as usize;
        let mut buckets = [0u32; 8];
        for (i, b) in buckets.iter_mut().enumerate() {
            *b = table.i32(r, &format!("b{i}")) as u32;
        }
        let pf = PlayerFrame {
            frame: table.i32(r, "frame"),
            counters: [
                table.i32(r, "just") as u32,
                table.i32(r, "great") as u32,
                table.i32(r, "good") as u32,
                table.i32(r, "keep") as u32,
                table.i32(r, "miss") as u32,
            ],
            buckets,
            combo: table.i32(r, "combo") as u32,
            max_combo: table.i32(r, "maxcombo") as u32,
            total: table.i32(r, "total") as u32,
            long_events: table.i32(r, "x14") as u32,
            gauge: table.i32(r, "gauge"),
        };
        let entry = by_frame.entry(pf.frame).or_default();
        if side == 0 {
            entry.0 = Some(pf);
        } else {
            entry.1 = Some(pf);
        }
    }
    let mut frames: Vec<i32> = by_frame.keys().copied().collect();
    frames.sort_unstable();
    frames
        .into_iter()
        .filter_map(|f| {
            let (a, b) = by_frame.get(&f)?;
            Some((a.clone()?, b.clone()?))
        })
        .collect()
}

/// One probe tap.
#[derive(Debug, Clone)]
pub struct Tap {
    pub note: usize,
    pub planned_off: i32,
    pub c0_at_write: i32,
    pub c0_after_write: i32,
    pub frame_seen: i32,
    pub game_x: i32,
    pub game_y: i32,
    pub grade: String,
    /// The step at which the game's object disappeared from the pool (its judgement step).
    pub judged_frame: i32,
}

pub fn taps(dir: &Path, key: &str) -> Vec<Tap> {
    let table = Table::read(&dir.join(format!("taps-{key}.tsv")));
    table
        .rows
        .iter()
        .filter(|r| table.str(r, "grade") != "SKIP" && !table.str(r, "grade").is_empty())
        .map(|r| Tap {
            note: table.i32(r, "note") as usize,
            planned_off: table.i32(r, "planned_off"),
            c0_at_write: table.i32(r, "c0_at_write"),
            c0_after_write: table.i32(r, "c0_after_write"),
            frame_seen: table.i32(r, "frame_seen"),
            game_x: table.i32(r, "game_x"),
            game_y: table.i32(r, "game_y"),
            grade: table.str(r, "grade").to_string(),
            judged_frame: table.i32(r, "judged_frame"),
        })
        .collect()
}

/// Load the chart JSON that sits next to the fixtures.
pub fn chart(dir: &Path, name: &str) -> rbchart::Chart {
    let path = dir.join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    rbchart::Chart::from_json(&text)
        .unwrap_or_else(|e| panic!("invalid chart {}: {e}", path.display()))
}
