//! `fumens/<song>/song.json` manifest (package format 1).
//!
//! The manifest is the metadata half of the community-style song package documented in
//! `docs/chart-format.md` §2.6:
//!
//! ```text
//! fumens/<song title>/
//!     song.json
//!     cover.png
//!     audio.ogg
//!     notes_basic.json
//!     notes_medium.json
//!     notes_hard.json
//!     notes_special.json
//!     notes_white_hard.json
//! ```
//!
//! This crate deliberately does not touch the file system: the game/import layer lists the
//! directory, reads `song.json`, calls [`SongManifest::from_json`], and then loads each declared
//! `notes_*.json` with [`Chart::from_json`](crate::Chart::from_json).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

mod validate;

/// Package format version written by the viewer's exporter.
pub const PACKAGE_FORMAT: u32 = 1;

/// One difficulty slot. The serialized key is the arcade convention `b/m/h/s/w`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Difficulty {
    #[serde(rename = "b")]
    Basic,
    #[serde(rename = "m")]
    Medium,
    #[serde(rename = "h")]
    Hard,
    #[serde(rename = "s")]
    Special,
    #[serde(rename = "w")]
    WhiteHard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 5] = [
        Difficulty::Basic,
        Difficulty::Medium,
        Difficulty::Hard,
        Difficulty::Special,
        Difficulty::WhiteHard,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Difficulty::Basic => "b",
            Difficulty::Medium => "m",
            Difficulty::Hard => "h",
            Difficulty::Special => "s",
            Difficulty::WhiteHard => "w",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Difficulty::Basic => "BASIC",
            Difficulty::Medium => "MEDIUM",
            Difficulty::Hard => "HARD",
            Difficulty::Special => "SPECIAL",
            Difficulty::WhiteHard => "WHITE HARD",
        }
    }

    /// The canonical chart filename inside the package.
    pub fn file_name(self) -> &'static str {
        match self {
            Difficulty::Basic => "notes_basic.json",
            Difficulty::Medium => "notes_medium.json",
            Difficulty::Hard => "notes_hard.json",
            Difficulty::Special => "notes_special.json",
            Difficulty::WhiteHard => "notes_white_hard.json",
        }
    }
}

/// Parsed `song.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongManifest {
    pub format: u32,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub version_name: String,
    #[serde(default)]
    pub levels: BTreeMap<Difficulty, Option<u8>>,
    /// Optional per-chart skill coefficient (K187).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skill_coefficients: BTreeMap<Difficulty, u16>,
    #[serde(default)]
    pub type4: BTreeMap<Difficulty, bool>,
    /// Difficulty -> chart filename. At least one entry is required.
    pub charts: BTreeMap<Difficulty, String>,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub audio: Option<String>,
    /// Song genre index, 0..=6 (`exporter` taxonomy). Absent in custom and older packages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre_id: Option<u8>,
    /// Song genre name as exported; the client falls back to its own taxonomy table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    /// Song BPM (the HARD chart's startbpm), fractional on the arcade. Files can be
    /// reread, so this is metadata for browsing, never gameplay input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
}

impl SongManifest {
    /// Parse and validate a `song.json` document.
    pub fn from_json(text: &str) -> Result<SongManifest, String> {
        let manifest: SongManifest =
            serde_json::from_str(text).map_err(|error| format!("invalid song.json: {error}"))?;
        let problems = manifest.validate();
        if problems.is_empty() {
            Ok(manifest)
        } else {
            Err(format!(
                "song.json validation failed:\n{}",
                problems.join("\n")
            ))
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("manifest serialization cannot fail")
    }

    /// Chart filename for a difficulty, if the package has it.
    pub fn chart_file(&self, difficulty: Difficulty) -> Option<&str> {
        self.charts.get(&difficulty).map(String::as_str)
    }
}

impl fmt::Display for Difficulty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "format": 1,
        "id": "1k01",
        "title": "カラフルミニッツ",
        "artist": "Qrispy Joybox feat.mao",
        "version": 1,
        "version_name": "REFLEC BEAT",
        "levels": {"b": 2, "m": 7, "h": 9, "w": 10},
        "type4": {"b": false, "m": false, "h": false, "w": true},
        "charts": {
            "b": "notes_basic.json",
            "m": "notes_medium.json",
            "h": "notes_hard.json",
            "w": "notes_white_hard.json"
        },
        "cover": "cover.png",
        "audio": "audio.ogg",
        "genre_id": 3,
        "genre": "原创",
        "bpm": 148.28
    }"#;

    #[test]
    fn parses_the_package_manifest() {
        let manifest = SongManifest::from_json(SAMPLE).unwrap();
        assert_eq!(manifest.format, PACKAGE_FORMAT);
        assert_eq!(
            manifest.chart_file(Difficulty::Hard),
            Some("notes_hard.json")
        );
        assert_eq!(manifest.charts.len(), 4);
        assert_eq!(manifest.levels[&Difficulty::WhiteHard], Some(10));
        assert!(manifest.type4[&Difficulty::WhiteHard]);
        assert_eq!(manifest.cover.as_deref(), Some("cover.png"));
        assert_eq!(manifest.audio.as_deref(), Some("audio.ogg"));
        assert_eq!(manifest.genre_id, Some(3));
        assert_eq!(manifest.genre.as_deref(), Some("原创"));
        assert_eq!(manifest.bpm, Some(148.28));
        assert_eq!(Difficulty::Special.file_name(), "notes_special.json");
    }

    #[test]
    fn rejects_traversal_and_wrong_file_names() {
        let mut manifest: SongManifest = serde_json::from_str(SAMPLE).unwrap();
        manifest
            .charts
            .insert(Difficulty::Hard, "../../notes_hard.json".to_owned());
        let problems = manifest.validate();
        assert!(problems
            .iter()
            .any(|problem| problem.contains("plain file name")));

        manifest
            .charts
            .insert(Difficulty::Hard, "hard.json".to_owned());
        let problems = manifest.validate();
        assert!(problems
            .iter()
            .any(|problem| problem.contains("must be notes_hard.json")));

        manifest.charts.remove(&Difficulty::Hard);
        let problems = manifest.validate();
        assert!(problems.iter().any(|problem| problem.contains("levels.h")));
        assert!(problems.iter().any(|problem| problem.contains("type4.h")));
    }

    #[test]
    fn rejects_empty_packages_and_unsafe_assets() {
        let mut manifest: SongManifest = serde_json::from_str(SAMPLE).unwrap();
        manifest.format = 2;
        manifest.charts.clear();
        manifest.levels.clear();
        manifest.type4.clear();
        manifest.cover = Some("../cover.png".to_owned());
        manifest.audio = Some("/tmp/audio.ogg".to_owned());
        manifest.genre_id = Some(7);
        manifest.bpm = Some(f64::NAN);
        let problems = manifest.validate();
        assert!(problems
            .iter()
            .any(|problem| problem.contains("package format 2")));
        assert!(problems
            .iter()
            .any(|problem| problem.contains("at least one")));
        assert!(problems.iter().any(|problem| problem.contains("cover")));
        assert!(problems.iter().any(|problem| problem.contains("audio")));
        assert!(problems
            .iter()
            .any(|problem| problem.contains("genre_id 7")));
        assert!(problems.iter().any(|problem| problem.contains("bpm")));
    }
}
