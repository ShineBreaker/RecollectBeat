//! A complete install replaces the previous preset, including absent optional slots.
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use rbaudio::Pcm;
use serde::Deserialize;

pub type SfxBank = RwLock<HashMap<String, Sample>>;

#[derive(Clone)]
pub struct Sample {
    pub pcm: Arc<Pcm>,
    pub gain: f32,
    pub end_at_song_start: bool,
    pub offset_ms: i32,
}

#[derive(Deserialize)]
struct Candidate {
    path: String,
    gain: Option<f32>,
    align: Option<String>,
    offset_ms: Option<i32>,
}

/// Decode outside the bank lock. Return the actual choices so SoundPool loads exactly the
/// same files, including when a container probes successfully on Android but not in the mixer.
pub fn install(bank: &SfxBank, json: &str) -> Result<HashMap<String, String>, String> {
    let candidates: HashMap<String, Vec<Candidate>> =
        serde_json::from_str(json).map_err(|error| error.to_string())?;
    let mut next = HashMap::new();
    let mut selected = HashMap::new();
    for (key, files) in candidates {
        for file in files {
            match rbaudio::decode_file(file.path.as_ref()) {
                Ok(pcm) => {
                    let sample = Sample {
                        pcm: Arc::new(pcm),
                        gain: file.gain.unwrap_or(1.0).max(0.0),
                        end_at_song_start: file.align.as_deref() == Some("end_at_song_start"),
                        offset_ms: file.offset_ms.unwrap_or(0),
                    };
                    selected.insert(key.clone(), file.path);
                    next.insert(key, sample);
                    break;
                }
                Err(error) => log::warn!("sfx {key} decode failed: {error}"),
            }
        }
    }
    *bank.write().unwrap_or_else(|e| e.into_inner()) = next;
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_each_decodable_choice_and_removes_stale_slots() {
        let path = std::env::temp_dir().join(format!("rb-sfx-bank-{}.wav", std::process::id()));
        // Four mono 16-bit frames at 8 kHz.
        let mut wav = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x08\0\0\0".to_vec();
        wav.extend_from_slice(&[0, 0, 0, 64, 0, 32, 0, 0]);
        std::fs::write(&path, wav).unwrap();
        let bank = SfxBank::default();
        let request = serde_json::json!({
            "countdown": [{"path":path,"gain":0.25,"align":"end_at_song_start","offset_ms":-35}],
            "hit_just": [{"path":"", "gain":0.0}, {"path":path}],
            "rival": [{"path":path, "gain":0.0}],
            "long_loop": [{"path":""}]
        });
        let selected = install(&bank, &request.to_string()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(selected.len(), 3);
        {
            let slots = bank.read().unwrap();
            assert_eq!(slots["hit_just"].gain, 1.0);
            assert_eq!(slots["rival"].gain, 0.0);
            assert!(!slots.contains_key("long_loop"));
            let voice = &slots["countdown"];
            assert_eq!(voice.pcm.samples.len(), 4);
            assert_eq!(voice.gain, 0.25);
            assert!(voice.end_at_song_start);
            assert_eq!(voice.offset_ms, -35);
        }
        install(&bank, "{}").unwrap();
        assert!(bank.read().unwrap().is_empty());
    }
}
