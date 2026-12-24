//! Pure-Rust WSOLA time-stretching for pitch-preserved tempo playback.

use rbtime::TempoMap;

const CORRELATION_STRIDE: usize = 4;
const MIN_WINDOW_WEIGHT: f32 = 1e-6;

/// Time-stretch interleaved `f32` samples to the real-time length implied by `tempo`.
///
/// The input is laid out as `samples.len() / channels` frames at `rate` Hz. The output is
/// interleaved with the same channel count and contains the frame count predicted by
/// `tempo.real_at_chart(in_frames / rate) * rate`.
pub fn stretch_interleaved(
    samples: &[f32],
    channels: usize,
    rate: u32,
    tempo: TempoMap,
) -> Vec<f32> {
    if channels == 0 {
        return samples.to_vec();
    }
    let in_frames = samples.len() / channels;
    if in_frames == 0 || rate == 0 || tempo.is_identity() {
        return samples.to_vec();
    }

    let rate_f = f64::from(rate);
    let out_frames = (tempo.real_at_chart(in_frames as f64 / rate_f) * rate_f)
        .round()
        .max(1.0) as usize;

    let mut win = ((rate as usize * 24) / 1000).clamp(256, 2048);
    win &= !1;
    let hop = win / 2;
    let search = (hop / 2).clamp(32, 256);

    if in_frames < win {
        return resample_fallback(samples, channels, in_frames, rate, tempo, out_frames);
    }

    let mono = mono_mix(samples, channels, in_frames);
    let hann = hann_window(win);
    let max_start = in_frames - win;

    let mut out = vec![0.0_f32; out_frames.saturating_mul(channels)];
    let mut weights = vec![0.0_f32; out_frames];
    let mut prev_in: Option<usize> = None;
    let mut out_pos = 0usize;

    while out_pos < out_frames {
        let chart_s = tempo.chart_at_real(out_pos as f64 / rate_f);
        let ideal_in = chart_s * rate_f;
        let center = if ideal_in.is_finite() {
            ideal_in.round().clamp(0.0, max_start as f64) as usize
        } else {
            0
        };

        let chosen = match prev_in {
            None => center,
            Some(prev) => {
                let reference_start = prev + hop;
                if reference_start + hop <= in_frames {
                    let low = center.saturating_sub(search);
                    let high = (center + search).min(max_start);
                    best_window_start(&mono, reference_start, hop, low, high)
                } else {
                    center
                }
            }
        };

        let copy_frames = win.min(out_frames - out_pos);
        let out_base = out_pos * channels;
        for offset in 0..copy_frames {
            let weight = hann[offset];
            weights[out_pos + offset] += weight;
            let input_base = (chosen + offset) * channels;
            let output_base = out_base + offset * channels;
            for channel in 0..channels {
                out[output_base + channel] += samples[input_base + channel] * weight;
            }
        }

        prev_in = Some(chosen);
        out_pos += hop;
    }

    for (frame, &weight) in weights.iter().enumerate() {
        let base = frame * channels;
        if weight > MIN_WINDOW_WEIGHT {
            let inv = 1.0 / weight;
            for channel in 0..channels {
                out[base + channel] = sanitize_sample(out[base + channel] * inv);
            }
        } else {
            out[base..base + channels].fill(0.0);
        }
    }

    out
}

fn mono_mix(samples: &[f32], channels: usize, in_frames: usize) -> Vec<f32> {
    let mut mono = vec![0.0_f32; in_frames];
    let channel_count = channels as f32;
    for (frame, sample) in mono.iter_mut().enumerate() {
        let base = frame * channels;
        let mut sum = 0.0_f32;
        for channel in 0..channels {
            sum += samples[base + channel];
        }
        *sample = sum / channel_count;
    }
    mono
}

fn hann_window(win: usize) -> Vec<f32> {
    let mut window = vec![0.0_f32; win];
    for (index, sample) in window.iter_mut().enumerate() {
        let phase = std::f64::consts::TAU * index as f64 / win as f64;
        *sample = (0.5 * (1.0 - phase.cos())) as f32;
    }
    window
}

fn best_window_start(
    mono: &[f32],
    reference_start: usize,
    match_len: usize,
    low: usize,
    high: usize,
) -> usize {
    let mut best = low;
    let mut best_score = f64::NEG_INFINITY;
    for candidate in low..=high {
        let mut dot = 0.0_f64;
        let mut energy = 0.0_f64;
        for offset in (0..match_len).step_by(CORRELATION_STRIDE) {
            let candidate_sample = f64::from(mono[candidate + offset]);
            let reference_sample = f64::from(mono[reference_start + offset]);
            dot += candidate_sample * reference_sample;
            energy += candidate_sample * candidate_sample;
        }
        let score = if energy > 1e-12 {
            dot / energy.sqrt()
        } else {
            0.0
        };
        if score > best_score {
            best_score = score;
            best = candidate;
        }
    }
    best
}

fn resample_fallback(
    samples: &[f32],
    channels: usize,
    in_frames: usize,
    rate: u32,
    tempo: TempoMap,
    out_frames: usize,
) -> Vec<f32> {
    let mut out = vec![0.0_f32; out_frames.saturating_mul(channels)];
    let rate_f = f64::from(rate);
    for frame in 0..out_frames {
        let chart_s = tempo.chart_at_real(frame as f64 / rate_f);
        let src_pos = chart_s * rate_f;
        if !src_pos.is_finite() || src_pos < 0.0 || src_pos >= in_frames as f64 {
            continue;
        }
        let index = src_pos.floor() as usize;
        let next = (index + 1).min(in_frames - 1);
        let fraction = (src_pos - index as f64) as f32;
        let base = index * channels;
        let next_base = next * channels;
        let out_base = frame * channels;
        for channel in 0..channels {
            let first = samples[base + channel];
            let second = samples[next_base + channel];
            out[out_base + channel] = sanitize_sample(first + (second - first) * fraction);
        }
    }
    out
}

fn sanitize_sample(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, seconds: f64, frequency: f64, channels: usize) -> Vec<f32> {
        let frames = (seconds * f64::from(rate)).round() as usize;
        let mut samples = Vec::with_capacity(frames * channels);
        for frame in 0..frames {
            let sample =
                (std::f64::consts::TAU * frequency * frame as f64 / f64::from(rate)).sin() as f32;
            for _ in 0..channels {
                samples.push(sample);
            }
        }
        samples
    }

    fn zero_crossing_frequency(samples: &[f32], channels: usize, channel: usize, rate: u32) -> f64 {
        let frames = samples.len() / channels;
        let start = (frames / 10).max(1);
        let end = frames - frames / 10;
        let mut crossing_count = 0usize;
        let mut first = None;
        let mut last = None;
        for frame in start..end {
            let previous = samples[(frame - 1) * channels + channel];
            let current = samples[frame * channels + channel];
            if previous <= 0.0 && current > 0.0 {
                if first.is_none() {
                    first = Some(frame);
                }
                last = Some(frame);
                crossing_count += 1;
            }
        }
        match (first, last) {
            (Some(first), Some(last)) if crossing_count >= 2 && last > first => {
                (crossing_count - 1) as f64 * f64::from(rate) / (last - first) as f64
            }
            _ => 0.0,
        }
    }

    #[test]
    fn identity_and_empty_inputs_are_returned_unchanged() {
        let rate = 48_000;
        let input = sine(rate, 0.1, 440.0, 2);
        let out = stretch_interleaved(&input, 2, rate, TempoMap::identity());
        assert_eq!(out, input);

        assert!(stretch_interleaved(&[], 1, rate, TempoMap::constant(0.75)).is_empty());
        assert_eq!(
            stretch_interleaved(&input, 0, rate, TempoMap::constant(0.75)),
            input
        );
    }

    #[test]
    fn output_duration_matches_constant_tempo() {
        let rate = 48_000u32;
        let in_frames = 4_800usize;
        let input: Vec<f32> = (0..in_frames)
            .map(|frame| (frame as f32 / in_frames as f32) * 0.5)
            .collect();

        for (ratio, expected_ratio) in [
            (0.75_f64, in_frames as f64 / 0.75),
            (1.5, in_frames as f64 / 1.5),
        ] {
            let out = stretch_interleaved(&input, 1, rate, TempoMap::constant(ratio));
            let out_frames = out.len();
            assert!(
                (out_frames as f64 - expected_ratio).abs() <= 2.0,
                "ratio={ratio} out_frames={out_frames} expected={expected_ratio}"
            );
            assert!(out.iter().all(|sample| sample.is_finite()));
        }
    }

    #[test]
    fn stretch_preserves_pitch_at_half_time_and_double_time() {
        let rate = 48_000u32;
        let seconds = 2.0;
        let input = sine(rate, seconds, 440.0, 2);
        let in_frames = input.len() / 2;

        for ratio in [0.75, 1.5] {
            let out = stretch_interleaved(&input, 2, rate, TempoMap::constant(ratio));
            let out_frames = out.len() / 2;
            let expected_frames = in_frames as f64 / ratio;
            assert!(
                (out_frames as f64 - expected_frames).abs() <= 2.0,
                "ratio={ratio} out_frames={out_frames} expected={expected_frames}"
            );
            assert!(out.iter().all(|sample| sample.is_finite()));
            let frequency = zero_crossing_frequency(&out, 2, 0, rate);
            assert!(
                (frequency - 440.0).abs() / 440.0 < 0.03,
                "ratio={ratio} measured frequency={frequency}"
            );
        }
    }

    #[test]
    fn tiny_buffers_ramp_tempo_and_mono_stereo_stay_clean() {
        let rate = 48_000u32;
        for channels in [1usize, 2] {
            let input: Vec<f32> = (0..10 * channels)
                .map(|index| index as f32 / (10.0 * channels as f32))
                .collect();
            for ratio in [0.75, 1.5] {
                let out = stretch_interleaved(&input, channels, rate, TempoMap::constant(ratio));
                assert!(!out.is_empty());
                assert_eq!(out.len() % channels, 0);
                assert!(out
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.0));
            }
        }

        let input = sine(rate, 0.5, 220.0, 1);
        for tempo in [
            TempoMap::linear_ramp(1.0, 1.5, 0.25),
            TempoMap::linear_ramp(1.0, 0.75, 0.25),
            TempoMap::linear_ramp(2.0, 0.5, 0.1),
        ] {
            let out = stretch_interleaved(&input, 1, rate, tempo);
            let expected = (tempo.real_at_chart(input.len() as f64 / f64::from(rate))
                * f64::from(rate))
            .round()
            .max(1.0) as usize;
            assert_eq!(out.len(), expected);
            assert!(out
                .iter()
                .all(|sample| sample.is_finite() && sample.abs() <= 1.0));
        }
    }
}
