//! Synthesized Nightcore electronic drum accompaniment ("kick - hat - clap - hat").
//!
//! Pure procedural DSP with no external audio assets: four compact mono one-shot buffers
//! (kick, hi-hat, clap, phrase-downbeat finish) are generated once at the mixer output rate
//! when Nightcore is loaded, then mixed directly into the realtime callback at their exact
//! output stream frames with zero allocations.

use rbtime::TempoMap;

/// Beat voice codes matching `rbsim::runtime::NIGHTCORE_*`.
pub const NIGHTCORE_KICK: u8 = 0;
pub const NIGHTCORE_HAT: u8 = 1;
pub const NIGHTCORE_CLAP: u8 = 2;
pub const NIGHTCORE_FINISH: u8 = 3;

const VOICE_COUNT: usize = 4;
const NIGHTCORE_MIX_GAIN: f32 = 0.28;

/// Pre-synthesized Nightcore drum kit plus a sorted schedule of output-stream trigger frames.
pub(crate) struct NightcoreTrack {
    voices: [Vec<f32>; VOICE_COUNT],
    hits: Vec<(u64, u8)>,
    max_len: u64,
}

impl NightcoreTrack {
    /// Build a Nightcore accompaniment track from chart-time `(chart_s, voice_code)` beat hits.
    pub(crate) fn new(
        beats: &[(f64, u8)],
        rate: u32,
        lead_s: f64,
        tempo: TempoMap,
    ) -> Option<Self> {
        if beats.is_empty() || rate == 0 {
            return None;
        }
        let lead_s = if lead_s.is_finite() && lead_s > 0.0 {
            lead_s
        } else {
            0.0
        };
        let mut hits: Vec<(u64, u8)> = beats
            .iter()
            .filter_map(|&(chart_s, kind)| {
                if !chart_s.is_finite() || usize::from(kind) >= VOICE_COUNT {
                    return None;
                }
                let real_s = tempo.real_time_from(-lead_s, chart_s);
                if !real_s.is_finite() || real_s < 0.0 {
                    return None;
                }
                let frame = (real_s * f64::from(rate)).round().max(0.0) as u64;
                Some((frame, kind))
            })
            .collect();
        if hits.is_empty() {
            return None;
        }
        hits.sort_unstable_by_key(|&(frame, kind)| (frame, kind));

        let voices = [
            synth_kick(rate),
            synth_hat(rate),
            synth_clap(rate),
            synth_finish(rate),
        ];
        let max_len = voices.iter().map(|v| v.len() as u64).max().unwrap_or(0);
        Some(Self {
            voices,
            hits,
            max_len,
        })
    }

    /// Mix all drum hits overlapping `[start_frame, start_frame + frames)` into interleaved `out`.
    pub(crate) fn mix_block(
        &self,
        start_frame: u64,
        frames: usize,
        channels: usize,
        gain: f32,
        out: &mut [f32],
    ) {
        if frames == 0 || channels == 0 || gain <= 0.0 || !gain.is_finite() || self.hits.is_empty()
        {
            return;
        }
        let end_frame = start_frame.saturating_add(frames as u64);
        let earliest = start_frame.saturating_sub(self.max_len);
        let first = self.hits.partition_point(|&(frame, _)| frame < earliest);
        let scale = gain * NIGHTCORE_MIX_GAIN;

        for &(hit_frame, kind) in &self.hits[first..] {
            if hit_frame >= end_frame {
                break;
            }
            let samples = &self.voices[usize::from(kind)];
            let voice_end = hit_frame.saturating_add(samples.len() as u64);
            if voice_end <= start_frame {
                continue;
            }
            let mix_start = start_frame.max(hit_frame);
            let mix_end = end_frame.min(voice_end);
            for pos in mix_start..mix_end {
                let sample = samples[(pos - hit_frame) as usize] * scale;
                let base = (pos - start_frame) as usize * channels;
                for ch in 0..channels {
                    out[base + ch] += sample;
                }
            }
        }
    }
}

/// Deterministic xorshift32 white noise in `[-1.0, 1.0]`.
fn next_noise(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Punchy 4-on-the-floor EDM kick (165 Hz -> 46 Hz sweep + snappy click transient).
fn synth_kick(rate: u32) -> Vec<f32> {
    let len = ((u64::from(rate) * 155) / 1000).max(1) as usize;
    let sr = f64::from(rate);
    let mut phase = 0.0_f64;
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let t = i as f64 / sr;
        let freq = 46.0 + 119.0 * (-t / 0.032).exp();
        phase += std::f64::consts::TAU * freq / sr;
        let body = phase.sin() * (-t / 0.068).exp();
        let click = (std::f64::consts::TAU * 1350.0 * t).sin() * (-t / 0.0045).exp() * 0.42;
        let attack = (t / 0.0015).min(1.0);
        let raw = ((body * 1.35 + click) * attack).tanh() * 0.92;
        out.push(raw as f32);
    }
    out
}

/// Crisp electronic off-beat closed hi-hat (high-passed noise + bright metallic shimmer).
fn synth_hat(rate: u32) -> Vec<f32> {
    let len = ((u64::from(rate) * 52) / 1000).max(1) as usize;
    let sr = f64::from(rate);
    let mut rng = 0x51a7_9e31_u32;
    let mut prev = 0.0_f32;
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let t = i as f64 / sr;
        let n = next_noise(&mut rng);
        let hp = n - prev * 0.85;
        prev = n;
        let metal = ((std::f64::consts::TAU * 7120.0 * t).sin()
            + (std::f64::consts::TAU * 10_480.0 * t).sin()) as f32
            * 0.22;
        let env = ((t / 0.001).min(1.0) * (-t / 0.017).exp()) as f32;
        out.push(((hp * 0.72 + metal) * env * 0.65).clamp(-1.0, 1.0));
    }
    out
}

/// Snappy Nightcore clap/snare on beats 2 & 4 with subtle 4-on-the-floor kick pulse underneath.
fn synth_clap(rate: u32) -> Vec<f32> {
    let len = ((u64::from(rate) * 150) / 1000).max(1) as usize;
    let sr = f64::from(rate);
    let mut rng = 0x73c9_2b4d_u32;
    let mut prev = 0.0_f32;
    let mut lp = 0.0_f32;
    let mut kick_phase = 0.0_f64;
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let t = i as f64 / sr;
        let n = next_noise(&mut rng);
        // Simple band-pass shaping for bright hand-clap crack.
        let hp = n - prev * 0.72;
        prev = n;
        lp += 0.42 * (hp - lp);

        let mut clap_env = 0.0_f64;
        for &(offset, weight, decay) in &[
            (0.000, 0.95, 0.011),
            (0.010, 0.85, 0.013),
            (0.021, 1.00, 0.036),
        ] {
            if t >= offset {
                let dt = t - offset;
                clap_env += weight * (-(dt / decay)).exp();
            }
        }
        let snare_body = (std::f64::consts::TAU * 195.0 * t).sin() * (-t / 0.022).exp() * 0.28;

        // Subtle underlying kick pulse keeps the classic 4-on-the-floor dance drive.
        let kick_freq = 48.0 + 105.0 * (-t / 0.028).exp();
        kick_phase += std::f64::consts::TAU * kick_freq / sr;
        let kick = kick_phase.sin() * (-t / 0.055).exp() * 0.52;

        let sample = (f64::from(lp) * clap_env * 0.82 + snare_body + kick).tanh() * 0.90;
        out.push(sample as f32);
    }
    out
}

/// Downbeat kick + airy crash shimmer every 2 bars (8 beats).
fn synth_finish(rate: u32) -> Vec<f32> {
    let kick = synth_kick(rate);
    let len = ((u64::from(rate) * 320) / 1000).max(kick.len() as u64) as usize;
    let sr = f64::from(rate);
    let mut rng = 0x9e37_79b9_u32;
    let mut prev = 0.0_f32;
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let t = i as f64 / sr;
        let n = next_noise(&mut rng);
        let hp = n - prev * 0.88;
        prev = n;
        let shimmer = (hp * ((t / 0.003).min(1.0) * (-t / 0.11).exp()) as f32) * 0.34;
        let k = kick.get(i).copied().unwrap_or(0.0);
        out.push((k + shimmer).clamp(-1.0, 1.0));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nightcore_voices_are_finite_non_silent_and_bounded() {
        for (idx, voice) in [
            synth_kick(48_000),
            synth_hat(48_000),
            synth_clap(48_000),
            synth_finish(48_000),
        ]
        .iter()
        .enumerate()
        {
            assert!(!voice.is_empty(), "voice {idx} must be non-empty");
            let peak = voice.iter().fold(0.0_f32, |acc, &s| {
                assert!(s.is_finite(), "voice {idx} sample must be finite");
                acc.max(s.abs())
            });
            assert!(
                peak > 0.1 && peak <= 1.0,
                "voice {idx} peak {peak} out of expected range"
            );
        }
    }

    #[test]
    fn track_mixes_hits_at_tempo_mapped_stream_frames_and_respects_gain() {
        let tempo = TempoMap::constant(1.5);
        // Beat at chart_s = 0.0 with lead_s = 1.5 -> real_s = 1.5 / 1.5 = 1.0s -> frame 48_000.
        let track =
            NightcoreTrack::new(&[(0.0, NIGHTCORE_KICK)], 48_000, 1.5, tempo).expect("valid track");

        let mut before = vec![0.0_f32; 512 * 2];
        track.mix_block(0, 512, 2, 1.0, &mut before);
        assert!(before.iter().all(|&s| s == 0.0), "silent before hit frame");

        let mut at_hit = vec![0.0_f32; 512 * 2];
        track.mix_block(48_000, 512, 2, 1.0, &mut at_hit);
        let peak = at_hit.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()));
        assert!(peak > 0.05, "kick must be audible at frame 48_000: {peak}");

        let mut muted = vec![0.0_f32; 512 * 2];
        track.mix_block(48_000, 512, 2, 0.0, &mut muted);
        assert!(muted.iter().all(|&s| s == 0.0), "gain=0 silences beat");
    }
}
