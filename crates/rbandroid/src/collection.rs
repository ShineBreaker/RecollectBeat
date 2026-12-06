//! The render thread owns the single active stage and serializes completed results.
use rbviewer_core::{CollectionRecord, Playback};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Default, serde::Serialize)]
pub(super) struct CollectionResult {
    pub just: [u32; 2],
    pub total: [u32; 2],
    pub gained: u32,
    pub show_gain: bool,
}

pub(super) struct SavedCollection {
    path: PathBuf,
    pub record: CollectionRecord,
    pub enabled: bool,
    other_just: [u32; 2],
}

fn read(path: &Path) -> io::Result<CollectionRecord> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(CollectionRecord::default()),
        Err(error) => Err(error),
    }
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn record_paths(
    records: &Path,
    song: &Path,
    difficulty: &str,
    chart: &rbchart::Chart,
) -> [PathBuf; 3] {
    let key = CollectionRecord::chart_key(&song.to_string_lossy(), chart.to_json().as_bytes());
    [0, 1, 2].map(|side| records.join(format!("{key}-{difficulty}-{side}.json")))
}

/// K188. A chart with no targets on a side has zero collection rate there.
#[cfg(any(test, target_os = "android"))]
pub(super) fn card_complete(
    paths: &[PathBuf; 3],
    chart: &rbchart::Chart,
    dual: bool,
) -> io::Result<bool> {
    let sides = if dual { [2, 2] } else { [0, 1] };
    if sides.iter().any(|&i| !paths[i].is_file()) {
        return Ok(false);
    }
    let runtime = rbsim::Runtime::build(chart, 0, 0);
    let (a, total) = read(&paths[sides[0]])?.counts(&runtime);
    let b = if dual {
        a
    } else {
        read(&paths[1])?.counts(&runtime).0
    };
    Ok(total[0] > 0 && total[1] > 0 && a[0] == total[0] && b[1] == total[1])
}

impl SavedCollection {
    pub fn load(
        path: PathBuf,
        other: Option<&Path>,
        enabled: bool,
        play: &Playback,
    ) -> io::Result<Self> {
        let record = read(&path)?;
        let other_just = if let Some(path) = other {
            let (mut just, _) = read(path)?.counts(play.runtime());
            just[usize::from(play.options().player_side)] = 0;
            just
        } else {
            [0; 2]
        };
        Ok(Self {
            path,
            record,
            other_just,
            enabled,
        })
    }

    pub fn finish(&mut self, play: &Playback) -> io::Result<CollectionResult> {
        let (before, total) = self.record.counts(play.runtime());
        let mut next = self.record.clone();
        if next.merge_play(play) {
            if let Some(dir) = self.path.parent() {
                fs::create_dir_all(dir)?;
            }
            let temp = self.path.with_extension("tmp");
            fs::write(&temp, serde_json::to_vec(&next)?)?;
            fs::rename(temp, &self.path)?;
            self.record = next;
        }
        let (local, _) = self.record.counts(play.runtime());
        let just = std::array::from_fn(|i| local[i] + self.other_just[i]);
        let gained = local
            .iter()
            .sum::<u32>()
            .saturating_sub(before.iter().sum());
        Ok(CollectionResult {
            just,
            total,
            gained,
            show_gain: gained > 0
                && before.iter().sum::<u32>() + self.other_just.iter().sum::<u32>() > 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_base_requires_complete_records_for_both_sides_in_the_selected_mode() {
        let chart = rbchart::Chart::from_json(include_str!(
            "../../../viewer/tests/fixtures/synthetic.json"
        ))
        .unwrap();
        let dir = std::env::temp_dir().join(format!("rb-card-complete-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let paths = record_paths(&dir, &dir, "m", &chart);
        let good = serde_json::Value::Object(
            chart
                .notes
                .iter()
                .map(|note| {
                    let count = chart
                        .sopoints
                        .iter()
                        .filter(|point| point.noteid == note.id)
                        .count()
                        + 1;
                    (note.id.to_string(), serde_json::json!(vec![1; count]))
                })
                .collect(),
        );
        for path in &paths {
            let _ = fs::remove_file(path);
        }
        assert!(!card_complete(&paths, &chart, false).unwrap());
        for side in [0, 1] {
            fs::write(&paths[side], good.to_string()).unwrap();
            assert_eq!(card_complete(&paths, &chart, false).unwrap(), side == 1);
            assert!(!card_complete(&paths, &chart, true).unwrap());
        }
        let mut partial = good.clone();
        let note = chart.notes.iter().find(|n| n.side == 1).unwrap();
        partial[note.id.to_string()][0] = 2.into();
        fs::write(&paths[1], partial.to_string()).unwrap();
        fs::write(&paths[2], good.to_string()).unwrap();
        assert!(!card_complete(&paths, &chart, false).unwrap());
        assert!(card_complete(&paths, &chart, true).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }
}
