//! Song directory loading in the package layout of `docs/chart-format.md` §2.6: `song.json`
//! names the chart file per difficulty and the audio file, both relative to the directory.
//!
//! Loading happens on the calling (JNI) thread so the render thread never blocks on decoding;
//! the result is handed over as one command.

use std::path::{Path, PathBuf};

use rbchart::{Chart, Difficulty, SongManifest};

pub struct LoadedSong {
    pub summary: SongSummary,
    pub chart: Chart,
    pub audio_path: Option<PathBuf>,
}

/// What the UI shows before play; serialized to the Kotlin side as JSON.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SongSummary {
    pub title: String,
    pub artist: String,
    pub difficulty: String,
    pub level: Option<u8>,
    pub notes: usize,
    pub duration_s: f64,
}

pub fn parse_difficulty(key: &str) -> Option<Difficulty> {
    Difficulty::ALL
        .into_iter()
        .find(|difficulty| difficulty.key() == key)
}

pub fn load_dir(dir: &Path, difficulty_key: &str) -> Result<LoadedSong, String> {
    let difficulty = parse_difficulty(difficulty_key)
        .ok_or_else(|| format!("unknown difficulty key {difficulty_key:?} (b/m/h/s/w)"))?;
    let manifest_path = dir.join("song.json");
    let manifest_text = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
    let manifest: SongManifest =
        SongManifest::from_json(&manifest_text).map_err(|e| format!("song.json: {e}"))?;
    let chart_file = manifest
        .charts
        .get(&difficulty)
        .ok_or_else(|| format!("{} has no {difficulty_key:?} chart", manifest.title))?;
    let chart_path = dir.join(chart_file);
    let chart_text = std::fs::read_to_string(&chart_path)
        .map_err(|e| format!("read {}: {e}", chart_path.display()))?;
    let chart = Chart::from_json(&chart_text).map_err(|e| format!("{}: {e}", chart_file))?;
    let audio_path = manifest.audio.as_ref().map(|name| dir.join(name));
    if let Some(path) = &audio_path {
        if !path.is_file() {
            return Err(format!("audio file missing: {}", path.display()));
        }
    }
    let summary = SongSummary {
        title: manifest.title.clone(),
        artist: manifest.artist.clone(),
        difficulty: difficulty_key.to_owned(),
        level: manifest.levels.get(&difficulty).copied().flatten(),
        notes: chart.numnotes as usize,
        duration_s: f64::from(chart.length) / 1000.0,
    };
    Ok(LoadedSong {
        summary,
        chart,
        audio_path,
    })
}
