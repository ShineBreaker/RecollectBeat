//! A complete install replaces the previous preset, including absent optional slots.
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use rbaudio::Pcm;
use serde::Deserialize;

pub type SfxBank = RwLock<HashMap<String, Sample>>;

#[derive(Clone)]
pub struct Sample {
    pub pcm: Arc<Pcm>,
    /// 线性增益；大于 1 的增益由内混通路原样应用（SoundPool 备路上限为 1）。
    pub gain: f32,
    pub end_at_song_start: bool,
    pub offset_ms: i32,
}

/// 打击音实际使用的输出通路。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitRoute {
    /// 低延迟内混：直接进入原生 AAudio 混音器（主通路，高增益也走这里）。
    InMix,
    /// SoundPool 备路：仅在设备拒绝低延迟或实测深缓冲时使用。
    SoundPool,
}

/// 选择打击音通路所需的输出观测；未知就是 `None`，不做猜测。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RouteObservation {
    /// 输出流是否确认低延迟性能模式：`None` 尚未测到、`Some(true)` 已获得、
    /// `Some(false)` 被设备拒绝。
    pub low_latency: Option<bool>,
    /// 实测回调到 DAC 的输出延迟（毫秒）；尚未测到为 `None`。
    pub latency_ms: Option<f64>,
}

/// 实测延迟超过该值视为深缓冲，切到 SoundPool 备路。
pub const DEEP_BUFFER_MS: f64 = 35.0;
/// 实测延迟低于该值视为低延迟，回到内混。
pub const LOW_LATENCY_MS: f64 = 25.0;

/// 低延迟内混优先：未知观测与两条阈值之间都保持上次选择（初始应为 [`HitRoute::InMix`]），
/// 只有设备明确拒绝低延迟或实测深缓冲才切到 SoundPool。
pub fn choose_hit_route(previous: HitRoute, observation: RouteObservation) -> HitRoute {
    if observation.low_latency == Some(false) {
        return HitRoute::SoundPool;
    }
    if let Some(ms) = observation.latency_ms {
        if ms.is_finite() {
            if ms > DEEP_BUFFER_MS {
                return HitRoute::SoundPool;
            }
            if ms < LOW_LATENCY_MS {
                return HitRoute::InMix;
            }
        }
    }
    match observation.low_latency {
        Some(true) => HitRoute::InMix,
        _ => previous,
    }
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
            "boosted": [{"path":path, "gain":2.5}],
            "long_loop": [{"path":""}]
        });
        let selected = install(&bank, &request.to_string()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(selected.len(), 4);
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
            // 高增益不被音库截断：内混通路按原值应用。
            assert_eq!(slots["boosted"].gain, 2.5);
        }
        install(&bank, "{}").unwrap();
        assert!(bank.read().unwrap().is_empty());
    }

    #[test]
    fn unknown_observation_prefers_in_mix() {
        let observation = RouteObservation::default();
        assert_eq!(
            choose_hit_route(HitRoute::InMix, observation),
            HitRoute::InMix
        );
        // 没有观测时保持上次选择，不因为未知就切备路。
        assert_eq!(
            choose_hit_route(HitRoute::SoundPool, observation),
            HitRoute::SoundPool
        );
    }

    #[test]
    fn device_denied_low_latency_switches_to_sound_pool_even_with_low_latency() {
        let observation = RouteObservation {
            low_latency: Some(false),
            latency_ms: Some(5.0),
        };
        assert_eq!(
            choose_hit_route(HitRoute::InMix, observation),
            HitRoute::SoundPool
        );
    }

    #[test]
    fn measured_deep_buffer_switches_to_sound_pool() {
        let observation = RouteObservation {
            low_latency: None,
            latency_ms: Some(41.0),
        };
        assert_eq!(
            choose_hit_route(HitRoute::InMix, observation),
            HitRoute::SoundPool
        );
        // 设备说是低延迟但实测深缓冲：按实测切备路。
        let granted = RouteObservation {
            low_latency: Some(true),
            latency_ms: Some(41.0),
        };
        assert_eq!(
            choose_hit_route(HitRoute::InMix, granted),
            HitRoute::SoundPool
        );
    }

    #[test]
    fn measured_low_latency_returns_to_in_mix() {
        let observation = RouteObservation {
            low_latency: None,
            latency_ms: Some(12.0),
        };
        assert_eq!(
            choose_hit_route(HitRoute::SoundPool, observation),
            HitRoute::InMix
        );
    }

    #[test]
    fn hysteresis_band_keeps_previous_choice_without_a_verdict() {
        let band = RouteObservation {
            low_latency: None,
            latency_ms: Some(30.0),
        };
        assert_eq!(choose_hit_route(HitRoute::InMix, band), HitRoute::InMix);
        assert_eq!(
            choose_hit_route(HitRoute::SoundPool, band),
            HitRoute::SoundPool
        );
        let granted = RouteObservation {
            low_latency: Some(true),
            latency_ms: Some(30.0),
        };
        assert_eq!(
            choose_hit_route(HitRoute::SoundPool, granted),
            HitRoute::InMix
        );
    }

    #[test]
    fn non_finite_latency_is_ignored() {
        let observation = RouteObservation {
            low_latency: Some(true),
            latency_ms: Some(f64::NAN),
        };
        assert_eq!(
            choose_hit_route(HitRoute::InMix, observation),
            HitRoute::InMix
        );
    }
}
