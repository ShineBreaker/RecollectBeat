//! Strict validation for song package manifests.

use super::{SongManifest, PACKAGE_FORMAT};

impl SongManifest {
    /// Validation rules from `docs/chart-format.md` §2.6.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.format != PACKAGE_FORMAT {
            problems.push(format!(
                "package format {} is not supported (expected {PACKAGE_FORMAT})",
                self.format
            ));
        }
        if self.id.trim().is_empty() {
            problems.push("id must not be empty".to_owned());
        }
        if self.title.trim().is_empty() {
            problems.push("title must not be empty".to_owned());
        }
        if self.charts.is_empty() {
            problems.push("charts must contain at least one difficulty".to_owned());
        }
        for (difficulty, filename) in &self.charts {
            if !safe_file_name(filename) {
                problems.push(format!(
                    "charts.{} must be a plain file name inside the package, got {filename:?}",
                    difficulty.key()
                ));
            } else if filename != difficulty.file_name() {
                problems.push(format!(
                    "charts.{} must be {}, got {}",
                    difficulty.key(),
                    difficulty.file_name(),
                    filename
                ));
            }
        }
        for difficulty in self.levels.keys() {
            if !self.charts.contains_key(difficulty) {
                problems.push(format!(
                    "levels.{} has no corresponding chart",
                    difficulty.key()
                ));
            }
        }
        for difficulty in self.type4.keys() {
            if !self.charts.contains_key(difficulty) {
                problems.push(format!(
                    "type4.{} has no corresponding chart",
                    difficulty.key()
                ));
            }
        }
        for (label, value) in [("cover", &self.cover), ("audio", &self.audio)] {
            if let Some(name) = value {
                if !safe_file_name(name) {
                    problems.push(format!(
                        "{label} must be a plain file name inside the package, got {name:?}"
                    ));
                }
            }
        }
        problems
    }
}

fn safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
}
