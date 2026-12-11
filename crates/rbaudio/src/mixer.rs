use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::Pcm;

const MAX_SFX_VOICES: usize = 64;

/// Fixed-format mixer shared by the UI thread and the cpal callback.
///
/// The callback reads atomic transport state, clones the current song handle briefly, and mixes
/// from fixed-format buffers prepared by [`Mixer::set_song`] and [`Mixer::trigger`]. It performs
/// no heap allocation.
pub struct Mixer {
    pub(crate) rate: u32,
    pub(crate) channels: u16,
    playing: AtomicBool,
    position_frames: AtomicU64,
    song: Mutex<Option<Arc<Song>>>,
    sfx: Mutex<Vec<SfxVoice>>,
}

struct Song {
    samples: SongSamples,
    frames: usize,
    channels: u16,
    lead_frames: u64,
}

enum SongSamples {
    Shared(Arc<Pcm>),
    Converted(Vec<f32>),
}

impl Song {
    fn new(pcm: Arc<Pcm>, rate: u32, channels: u16, lead_s: f64) -> Option<Self> {
        if pcm.rate == 0 || pcm.channels == 0 {
            return None;
        }

        let (samples, frames) = if pcm.rate == rate && pcm.channels == channels {
            let frames = pcm.samples.len() / usize::from(channels);
            (SongSamples::Shared(pcm), frames)
        } else {
            let converted = convert_pcm(&pcm, rate, channels);
            let frames = converted.len() / usize::from(channels);
            (SongSamples::Converted(converted), frames)
        };

        Some(Self {
            samples,
            frames,
            channels,
            lead_frames: seconds_to_frames(lead_s, rate),
        })
    }

    fn sample(&self, frame: usize, channel: usize) -> f32 {
        let channels = usize::from(self.channels);
        let index = frame * channels + channel;
        match &self.samples {
            SongSamples::Shared(pcm) => pcm.samples[index],
            SongSamples::Converted(samples) => samples[index],
        }
    }
}

struct SfxVoice {
    samples: Vec<f32>,
    frames: usize,
    position: usize,
    gain: f32,
    /// Keyed looping voices play until released (long-note keep sounds); one-shot voices
    /// have `loop_key` empty and end at their last frame.
    loop_key: String,
    release_after_loop: bool,
}

impl Mixer {
    /// Create a mixer with a fixed output format.
    ///
    /// # Panics
    ///
    /// Panics if `rate` or `channels` is zero. These are invalid cpal configurations; callers
    /// should reject them before constructing a mixer.
    pub fn new(rate: u32, channels: u16) -> Self {
        assert!(rate > 0, "mixer output rate must be non-zero");
        assert!(channels > 0, "mixer output channels must be non-zero");
        Self {
            rate,
            channels,
            playing: AtomicBool::new(false),
            position_frames: AtomicU64::new(0),
            song: Mutex::new(None),
            sfx: Mutex::new(Vec::new()),
        }
    }

    /// Install a song that starts after `lead_s` seconds of silence.
    ///
    /// The song is converted to the mixer's rate and channel count now, not in the audio callback.
    /// Installing a song stops playback, resets the position to zero and drops pending effects.
    /// Negative, NaN or infinite lead values are treated as zero.
    pub fn set_song(&self, pcm: Arc<Pcm>, lead_s: f64) {
        let song = Song::new(pcm, self.rate, self.channels, lead_s).map(Arc::new);
        if let Ok(mut slot) = self.song.lock() {
            *slot = song;
        }
        self.position_frames.store(0, Ordering::Release);
        self.playing.store(false, Ordering::Release);
        self.clear_sfx();
    }

    /// Drop the current song, reset the position and clear pending effects.
    pub fn clear_song(&self) {
        if let Ok(mut slot) = self.song.lock() {
            *slot = None;
        }
        self.position_frames.store(0, Ordering::Release);
        self.playing.store(false, Ordering::Release);
        self.clear_sfx();
    }

    pub fn play(&self) {
        self.playing.store(true, Ordering::Release);
    }

    pub fn pause(&self) {
        self.playing.store(false, Ordering::Release);
    }

    /// Stop playback and return to the start of the lead-in.
    pub fn stop(&self) {
        self.playing.store(false, Ordering::Release);
        self.position_frames.store(0, Ordering::Release);
        self.clear_sfx();
    }

    /// Queue a one-shot effect. It is mixed with the song until its samples run out.
    pub fn trigger(&self, sfx: Arc<Pcm>) {
        self.trigger_gain(sfx, 1.0);
    }

    /// Queue a one-shot effect with a linear gain applied at mix time.
    ///
    /// Negative, NaN or infinite gains are treated as silence. The gain is applied per-sample
    /// in the callback; a gain of zero still consumes a voice slot for simplicity — the effect
    /// is inaudible either way.
    ///
    /// A full table steals the oldest one-shot for the new effect: the voice triggered now is
    /// the one the player is listening for, while the arcade hit samples ring for more than a
    /// second and pile up in dense patterns. Keyed loops are never stolen; when they fill the
    /// whole table the new effect is dropped.
    pub fn trigger_gain(&self, sfx: Arc<Pcm>, gain: f32) {
        if sfx.rate == 0 || sfx.channels == 0 {
            return;
        }
        let samples = convert_pcm(&sfx, self.rate, self.channels);
        if samples.is_empty() {
            return;
        }
        let frames = samples.len() / usize::from(self.channels);
        if let Ok(mut voices) = self.sfx.lock() {
            if voices.len() >= MAX_SFX_VOICES {
                let Some(oldest) = voices.iter().position(|voice| voice.loop_key.is_empty()) else {
                    return;
                };
                voices.remove(oldest);
            }
            voices.push(SfxVoice {
                samples,
                frames,
                position: 0,
                gain: if gain.is_finite() { gain.max(0.0) } else { 0.0 },
                loop_key: String::new(),
                release_after_loop: false,
            });
        }
    }

    /// Start a keyed looping effect. Re-keying an active loop is a no-op, so callers may
    /// re-assert the loop every frame without stacking voices. No-op when the slot cap is hit.
    pub fn trigger_loop(&self, key: &str, sfx: Arc<Pcm>, gain: f32) {
        if sfx.rate == 0 || sfx.channels == 0 {
            return;
        }
        let samples = convert_pcm(&sfx, self.rate, self.channels);
        if samples.is_empty() {
            return;
        }
        let frames = samples.len() / usize::from(self.channels);
        if let Ok(mut voices) = self.sfx.lock() {
            if voices
                .iter()
                .any(|voice| voice.loop_key == key && !voice.release_after_loop)
            {
                return;
            }
            if voices.len() >= MAX_SFX_VOICES {
                return;
            }
            voices.push(SfxVoice {
                samples,
                frames,
                position: 0,
                gain: if gain.is_finite() { gain.max(0.0) } else { 0.0 },
                loop_key: key.to_string(),
                release_after_loop: false,
            });
        }
    }

    /// Mark a loop for release: it keeps playing to the end of the current iteration and then
    /// retires, which avoids a hard mid-sample click. Unknown keys are ignored.
    pub fn release_loop(&self, key: &str) {
        if let Ok(mut voices) = self.sfx.lock() {
            for voice in voices.iter_mut() {
                if voice.loop_key == key {
                    voice.release_after_loop = true;
                }
            }
        }
    }

    /// Drop every keyed loop at once (session end/restart). One-shots keep ringing.
    pub fn release_all_loops(&self) {
        if let Ok(mut voices) = self.sfx.lock() {
            voices.retain(|voice| voice.loop_key.is_empty());
        }
    }

    /// Number of output frames consumed since the last reset.
    ///
    /// This includes the lead-in silence. Pausing stops advancement; stopping resets to zero.
    pub fn position_frames(&self) -> u64 {
        self.position_frames.load(Ordering::Acquire)
    }
    /// Output sample rate this mixer renders at.
    pub fn rate(&self) -> u32 {
        self.rate
    }
    /// Output channel count this mixer renders at.
    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Acquire)
    }

    /// Fill `out` with interleaved output samples.
    ///
    /// Called by the cpal callback. Paused or stopped mixers write silence. The final trailing
    /// samples (when `out.len()` is not a multiple of the channel count) are zeroed.
    pub(crate) fn render(&self, out: &mut [f32]) {
        let channels = usize::from(self.channels);
        let frames = out.len() / channels;
        if frames == 0 {
            out.fill(0.0);
            return;
        }
        if !self.playing.load(Ordering::Acquire) {
            out.fill(0.0);
            return;
        }

        let start_frame = self.position_frames.load(Ordering::Acquire);
        let song = self
            .song
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().cloned());
        // The effect list lock is held for one callback buffer; only trigger/clear write to it.
        let mut voices = match self.sfx.lock() {
            Ok(voices) => voices,
            Err(poisoned) => poisoned.into_inner(),
        };

        for frame in 0..frames {
            let position = start_frame.saturating_add(frame as u64);
            for channel in 0..channels {
                let mut mixed = 0.0;
                if let Some(song) = song.as_ref() {
                    if position >= song.lead_frames {
                        let song_frame = position - song.lead_frames;
                        if song_frame < song.frames as u64 {
                            mixed += song.sample(song_frame as usize, channel);
                        }
                    }
                }
                for voice in voices.iter() {
                    if voice.position < voice.frames {
                        mixed += voice.samples[voice.position * channels + channel] * voice.gain;
                    }
                }
                out[frame * channels + channel] = soft_clip(mixed);
            }
            for voice in voices.iter_mut() {
                if voice.position < voice.frames {
                    voice.position += 1;
                }
            }
            for voice in voices.iter_mut() {
                if voice.position >= voice.frames
                    && !voice.loop_key.is_empty()
                    && !voice.release_after_loop
                {
                    // Keyed loops wrap immediately so the next mixed frame reads position 0 —
                    // the boundary frame never outputs silence. Released loops fall through
                    // and retire in the retain below (their last iteration plays out fully).
                    voice.position = 0;
                }
            }
        }

        voices.retain(|voice| {
            voice.position < voice.frames
                || (!voice.loop_key.is_empty() && !voice.release_after_loop)
        });
        out[frames * channels..].fill(0.0);
        self.position_frames
            .fetch_add(frames as u64, Ordering::AcqRel);
    }

    fn clear_sfx(&self) {
        if let Ok(mut voices) = self.sfx.lock() {
            voices.clear();
        }
    }
}

fn seconds_to_frames(seconds: f64, rate: u32) -> u64 {
    if !seconds.is_finite() || seconds <= 0.0 {
        0
    } else {
        (seconds * f64::from(rate)).round() as u64
    }
}

fn soft_clip(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.tanh()
    } else {
        0.0
    }
}

/// Convert `pcm` to the mixer format with linear interpolation and deterministic channel folding.
///
/// Channel rules (local, not arcade-verified):
/// - mono output averages all input channels;
/// - mono input is duplicated to every output channel;
/// - wider/the same output copies source channels modulo the source count;
/// - narrower multi-channel output averages source channels that share an output index.
fn convert_pcm(pcm: &Pcm, out_rate: u32, out_channels: u16) -> Vec<f32> {
    let in_channels = usize::from(pcm.channels);
    let in_frames = pcm.samples.len() / in_channels;
    if in_frames == 0 {
        return Vec::new();
    }

    let out_channels = usize::from(out_channels);
    let out_frames = if pcm.rate == out_rate {
        in_frames
    } else {
        ((in_frames as f64) * f64::from(out_rate) / f64::from(pcm.rate)).round() as usize
    };
    let mut out = Vec::with_capacity(out_frames.saturating_mul(out_channels));

    for frame in 0..out_frames {
        let source_position = if pcm.rate == out_rate {
            frame as f64
        } else {
            frame as f64 * f64::from(pcm.rate) / f64::from(out_rate)
        };
        let source0 = (source_position.floor() as usize).min(in_frames - 1);
        let source1 = (source0 + 1).min(in_frames - 1);
        let fraction = (source_position - source0 as f64) as f32;

        for channel in 0..out_channels {
            let first = channel_sample(pcm, in_channels, source0, channel, out_channels);
            let second = channel_sample(pcm, in_channels, source1, channel, out_channels);
            out.push(first + (second - first) * fraction);
        }
    }

    out
}

fn channel_sample(
    pcm: &Pcm,
    in_channels: usize,
    frame: usize,
    out_channel: usize,
    out_channels: usize,
) -> f32 {
    if out_channels == 1 && in_channels > 1 {
        let base = frame * in_channels;
        let sum: f32 = pcm.samples[base..base + in_channels].iter().sum();
        return sum / in_channels as f32;
    }
    if in_channels == 1 {
        return pcm.samples[frame];
    }
    if out_channels >= in_channels {
        return pcm.samples[frame * in_channels + out_channel % in_channels];
    }

    let base = frame * in_channels;
    let mut sum = 0.0;
    let mut count = 0;
    let mut source = out_channel;
    while source < in_channels {
        sum += pcm.samples[base + source];
        count += 1;
        source += out_channels;
    }
    sum / count as f32
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::Mixer;
    use crate::Pcm;

    fn pcm(rate: u32, channels: u16, samples: Vec<f32>) -> Arc<Pcm> {
        Arc::new(Pcm {
            rate,
            channels,
            samples,
        })
    }

    #[test]
    fn silence_and_pause_write_zero() {
        let mixer = Mixer::new(48_000, 2);
        let mut out = [1.0f32; 8];
        mixer.render(&mut out);
        assert!(out.iter().all(|sample| *sample == 0.0));

        mixer.play();
        mixer.render(&mut out);
        assert!(out.iter().all(|sample| *sample == 0.0));
        assert_eq!(mixer.position_frames(), 4);

        mixer.pause();
        let position = mixer.position_frames();
        mixer.render(&mut out);
        assert!(out.iter().all(|sample| *sample == 0.0));
        assert_eq!(mixer.position_frames(), position);
    }

    #[test]
    fn song_starts_after_lead_and_position_advances() {
        let mixer = Mixer::new(1000, 1);
        mixer.set_song(pcm(1000, 1, vec![1.0; 10]), 0.1);
        mixer.play();

        let mut lead = vec![0.0f32; 100];
        mixer.render(&mut lead);
        assert_eq!(mixer.position_frames(), 100);
        assert!(lead.iter().all(|sample| *sample == 0.0));

        let mut body = vec![0.0f32; 20];
        mixer.render(&mut body);
        assert_eq!(mixer.position_frames(), 120);
        assert!(body[..10].iter().all(|sample| *sample > 0.5));
        assert!(body[10..].iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn resamples_44100_to_48000_with_correct_length() {
        let mixer = Mixer::new(48_000, 1);
        mixer.set_song(pcm(44_100, 1, vec![1.0; 44_100]), 0.0);
        mixer.play();

        let mut out = vec![0.0f32; 48_000];
        mixer.render(&mut out);
        assert!(out.iter().all(|sample| *sample > 0.5));
        assert_eq!(mixer.position_frames(), 48_000);

        let mut tail = [0.0f32; 1];
        mixer.render(&mut tail);
        assert!(tail[0].abs() < 1.0e-6);
    }

    #[test]
    fn sfx_mixes_and_soft_clip_stays_in_range() {
        let mixer = Mixer::new(1000, 1);
        mixer.set_song(pcm(1000, 1, vec![1.0; 5]), 0.0);
        mixer.play();
        mixer.trigger(pcm(1000, 1, vec![1.0; 5]));

        let mut out = vec![0.0f32; 10];
        mixer.render(&mut out);
        assert!(out.iter().all(|sample| sample.abs() <= 1.0));
        assert!(out[..5].iter().all(|sample| *sample > 0.9));
        assert!(out[5..].iter().all(|sample| *sample == 0.0));
    }
    #[test]
    fn loop_voice_wraps_and_releases_after_current_iteration() {
        let mixer = Mixer::new(1000, 1);
        mixer.set_song(pcm(1000, 1, vec![0.0; 500]), 0.0);
        mixer.play();
        // A 10-frame loop keyed "keep42": after 25 rendered frames it must have wrapped
        // (still audible past its own length).
        mixer.trigger_loop("keep42", pcm(1000, 1, vec![1.0; 10]), 1.0);

        let mut out = vec![0.0f32; 25];
        mixer.render(&mut out);
        assert!(
            out.iter().all(|sample| *sample > 0.0),
            "a wrapping loop is audible in every frame: {out:?}"
        );

        // Re-triggering the same key must not stack a second voice: with two voices the
        // mixed sample would double (gain 1.0 + 1.0 clipped at 1.0 either way, so assert on
        // the release behaviour instead — a released loop must fall silent after at most one
        // full iteration, while an active one never does).
        mixer.trigger_loop("keep42", pcm(1000, 1, vec![1.0; 10]), 1.0);
        mixer.release_loop("keep42");
        // The release takes effect at the loop boundary: after 11 more frames the voice must
        // be retired regardless of where inside the iteration the release landed.
        let mut tail = vec![1.0f32; 11];
        mixer.render(&mut tail);
        assert!(
            tail.contains(&0.0),
            "released loop must end at its iteration boundary: {tail:?}"
        );
        let mut after = vec![9.0f32; 4];
        mixer.render(&mut after);
        assert!(
            after.iter().all(|sample| *sample == 0.0),
            "the loop must stay retired: {after:?}"
        );
    }

    #[test]
    fn release_all_loops_drops_every_keyed_voice() {
        let mixer = Mixer::new(1000, 1);
        mixer.set_song(pcm(1000, 1, vec![0.0; 500]), 0.0);
        mixer.play();
        mixer.trigger_loop("a", pcm(1000, 1, vec![1.0; 8]), 1.0);
        mixer.trigger_loop("b", pcm(1000, 1, vec![1.0; 8]), 1.0);
        mixer.release_all_loops();

        let mut out = vec![1.0f32; 12];
        mixer.render(&mut out);
        assert!(
            out.iter().all(|sample| *sample == 0.0),
            "release_all must silence every loop immediately: {out:?}"
        );
    }

    #[test]
    fn a_full_table_steals_the_oldest_one_shot_for_the_new_effect() {
        let mixer = Mixer::new(1000, 1);
        mixer.set_song(pcm(1000, 1, vec![0.0; 4_000]), 0.0);
        mixer.play();
        // One keyed loop plus 63 one-shots fill the table. The oldest one-shot is the only
        // audible voice of the 63, so whether it survives is readable from the output.
        mixer.trigger_loop("keep1", pcm(1000, 1, vec![0.0; 10]), 1.0);
        mixer.trigger_gain(pcm(1000, 1, vec![1.0; 100]), 1.0);
        for _ in 1..63 {
            mixer.trigger_gain(pcm(1000, 1, vec![1.0; 100]), 0.0);
        }

        // The 65th effect is the hit the player just made: it must be heard, and it replaces
        // the oldest one-shot rather than being dropped (0.5 soft-clipped, not 1.0 + 0.5).
        mixer.trigger_gain(pcm(1000, 1, vec![0.5; 100]), 1.0);
        let mut out = vec![0.0f32; 100];
        mixer.render(&mut out);
        let expected = 0.5f32.tanh();
        assert!(
            out.iter().all(|sample| (sample - expected).abs() < 1.0e-4),
            "the new effect must replace the oldest one-shot: {out:?}"
        );
    }

    #[test]
    fn a_full_table_of_loops_still_drops_the_new_effect() {
        let mixer = Mixer::new(1000, 1);
        mixer.set_song(pcm(1000, 1, vec![0.0; 4_000]), 0.0);
        mixer.play();
        for index in 0..64 {
            mixer.trigger_loop(&format!("keep{index}"), pcm(1000, 1, vec![0.0; 10]), 1.0);
        }
        mixer.trigger_gain(pcm(1000, 1, vec![0.5; 100]), 1.0);

        let mut out = vec![1.0f32; 100];
        mixer.render(&mut out);
        assert!(
            out.iter().all(|sample| *sample == 0.0),
            "keyed loops are never stolen, so the one-shot is dropped: {out:?}"
        );
    }
}
