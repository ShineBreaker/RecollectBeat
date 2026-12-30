//! The real audio sink: decoded song -> mixer -> device output, with DAC anchors for the clock.

use std::cell::Cell;
use std::sync::Arc;

use log::{info, warn};
use rbaudio::{AudioError, Mixer, Output, Pcm, PitchMode, StreamAnchor};
use rbtime::{Anchor, MonotonicNs, TempoMap};

use crate::session::AudioSink;

use crate::sfx_bank::Sample;
pub use crate::sfx_bank::SfxBank;

pub struct Sink {
    mixer: Arc<Mixer>,
    output: Output,
    pcm: Arc<Pcm>,
    lead_s: f64,
    sfx_bank: Arc<SfxBank>,
    tempo: TempoMap,
    pitch: PitchMode,
    muted: bool,
    /// `frames_submitted` of the last anchor handed to the clock.
    seen_stream_frames: Cell<Option<u64>>,
    /// Transport generation of the current play/resume; older stream anchors are ignored.
    generation: Cell<u64>,
    /// Whether the first measured output latency has been logged yet.
    latency_logged: Cell<bool>,
}

impl Sink {
    /// Decoded song plus lead-in; opens the default output device matching the song's format.
    pub fn new(pcm: Arc<Pcm>, lead_s: f64, sfx_bank: Arc<SfxBank>) -> Result<Sink, AudioError> {
        Self::new_with_tempo(
            pcm,
            lead_s,
            sfx_bank,
            TempoMap::identity(),
            PitchMode::Preserve,
            false,
        )
    }

    /// Decoded song plus lead-in, tempo map, pitch policy and mute state; opens the default
    /// output device matching the song's format.
    pub fn new_with_tempo(
        pcm: Arc<Pcm>,
        lead_s: f64,
        sfx_bank: Arc<SfxBank>,
        tempo: TempoMap,
        pitch: PitchMode,
        muted: bool,
    ) -> Result<Sink, AudioError> {
        let mixer = Arc::new(Mixer::new(pcm.rate, pcm.channels));
        preload_bank(&mixer, &sfx_bank);
        let output = Output::open(Arc::clone(&mixer))?;
        info!(
            "audio output open: {} Hz / {} ch, latency {} frames",
            pcm.rate,
            pcm.channels,
            output
                .latency_frames()
                .map_or_else(|| "?".to_owned(), |f| f.to_string())
        );
        mixer.set_song_muted(muted);
        Ok(Sink {
            mixer,
            output,
            pcm,
            lead_s,
            sfx_bank,
            tempo,
            pitch,
            muted,
            seen_stream_frames: Cell::new(None),
            generation: Cell::new(0),
            latency_logged: Cell::new(false),
        })
    }

    fn sample(&self, key: &str) -> Option<Sample> {
        self.sfx_bank
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn mixer_anchor(&self, anchor: &StreamAnchor) -> Anchor {
        Anchor {
            monotonic_ns: anchor.playback_ns,
            audio_frames: anchor.song_frames,
        }
    }

    /// The newest callback anchor rendered by the current transport generation.
    fn current_output_anchor(&self) -> Option<StreamAnchor> {
        self.output
            .anchor()
            .filter(|anchor| anchor.playing && anchor.generation == self.generation.get())
    }

    /// Nominal anchor for the mixer write head before the next DAC callback arrives.
    ///
    /// The write head is queued behind the device's output buffer, so pairing it with `now`
    /// would make the chart clock lead the audible song by the output latency. The first real
    /// callback anchor replaces this estimate, but resume needs the estimate to be close from
    /// the first frame because notes can already be due.
    fn nominal_anchor(&self, now_ns: MonotonicNs, audio_frames: u64) -> Anchor {
        let latency_ns = self.output.latency_frames().map_or(0, |frames| {
            u128::from(frames) * 1_000_000_000 / u128::from(self.mixer.rate().max(1))
        });
        // The next callback renders from the current write head. While its projected first-frame
        // time is still in the future it is more accurate than `now + latency`; once the
        // projection has passed, the callback is late and `now + latency` is the closer estimate.
        let monotonic_ns = self
            .current_output_anchor()
            .map(|anchor| anchor.next_playback_ns)
            .filter(|next| *next >= now_ns)
            .unwrap_or_else(|| now_ns.saturating_add(latency_ns));
        Anchor {
            monotonic_ns,
            audio_frames,
        }
    }
}

impl AudioSink for Sink {
    /// The real mixer stream reports DAC anchors into the clock, so the audio position drives
    /// chart time on a device.
    fn drives_clock(&self) -> bool {
        true
    }

    /// Buffer underrun/overrun callbacks reported by the output stream (Phase 0 telemetry).
    fn xruns(&self) -> u64 {
        self.output.xruns()
    }

    fn trigger_sfx(&self, key: &str, gain: f32) -> bool {
        let Some(sample) = self.sample(key) else {
            return false;
        };
        let gain = gain * sample.gain;
        // A muted override is present; do not fall through to a different voice.
        if gain <= 0.0 {
            return true;
        }
        let pcm = sample.pcm;
        // One-shots go through SoundPool when registered: a mixer voice would queue
        // behind the song stream's whole output buffer (the tap lags on devices
        // whose AAudio path stays on the legacy, deep-buffer route). Queueing is
        // non-blocking — the JNI upcall runs on the hit-sound thread, never on
        // this (render) thread. The mixer entry rides along as the fallback for
        // slots SoundPool has not loaded yet.
        let fallback = Some((Arc::clone(&self.mixer), Arc::clone(&pcm)));
        if gain <= 1.0
            && !matches!(key, "fc" | "exc")
            && crate::jni_bridge::queue_hit_via_pool(key, gain, fallback)
        {
            return true;
        }
        self.mixer.trigger_gain(pcm, gain);
        true
    }

    fn schedule_sfx(&self, key: &str, gain: f32, stream_frame: u64) -> bool {
        let Some(sample) = self.sample(key) else {
            return false;
        };
        let gain = gain * sample.gain;
        if gain > 0.0 {
            self.mixer.schedule_gain_at(sample.pcm, gain, stream_frame);
        }
        true
    }

    fn loop_sfx(&self, loop_id: &str, key: &str, gain: f32) {
        self.schedule_loop_sfx(loop_id, key, gain, self.mixer.position_frames());
    }

    fn schedule_loop_sfx(&self, loop_id: &str, key: &str, gain: f32, stream_frame: u64) {
        if let Some(sample) = self.sample(key) {
            let gain = gain * sample.gain;
            if gain > 0.0 {
                self.mixer
                    .schedule_loop_at(loop_id, sample.pcm, gain, stream_frame);
            }
        }
    }

    fn release_sfx_loop(&self, loop_id: &str) {
        self.mixer.release_loop(loop_id);
    }

    fn release_sfx_loop_at(&self, loop_id: &str, stream_frame: u64) {
        self.mixer.release_loop_at(loop_id, stream_frame);
    }

    fn release_all_sfx_loops(&self) {
        self.mixer.release_all_loops();
    }

    fn set_song_muted(&self, muted: bool) {
        self.mixer.set_song_muted(muted);
    }

    fn set_nightcore_beats(&self, beats: &[(f64, u8)], lead_s: f64, tempo: TempoMap) {
        self.mixer.set_nightcore_beats(beats, lead_s, tempo);
    }

    fn sample_rate(&self) -> u32 {
        self.mixer.rate()
    }

    fn prepare(&mut self) {
        preload_bank(&self.mixer, &self.sfx_bank);
        self.mixer
            .set_song_with_tempo(Arc::clone(&self.pcm), self.lead_s, self.tempo, self.pitch);
        self.mixer.set_song_muted(self.muted);
        // Only a new transport schedules this voice. Pause/resume retains its sample cursor;
        // stop and the next set_song both discard pending and active voices.
        if let Some(cue) = self.sample("countdown").filter(|cue| cue.gain > 0.0) {
            self.mixer
                .schedule_start_cue(cue.pcm, cue.gain, cue.end_at_song_start, cue.offset_ms);
        }
    }

    fn start(&mut self, now_ns: MonotonicNs) -> Anchor {
        self.generation.set(self.mixer.play());
        self.nominal_anchor(now_ns, 0)
    }

    fn latest_anchor(&self) -> Option<Anchor> {
        let anchor = self.current_output_anchor()?;
        if self.seen_stream_frames.get() == Some(anchor.frames_submitted) {
            return None;
        }
        self.seen_stream_frames.set(Some(anchor.frames_submitted));
        if !self.latency_logged.get() {
            self.latency_logged.set(true);
            if let Some(frames) = self.output.latency_frames() {
                let ms = u128::from(frames) * 1000 / u128::from(anchor.rate.max(1));
                info!("audio output latency {frames} frames (~{ms} ms)");
            }
        }
        Some(self.mixer_anchor(&anchor))
    }

    fn pause(&mut self) {
        self.mixer.pause();
    }

    fn resume(&mut self, now_ns: MonotonicNs, _chart_frames: u64) -> Anchor {
        // The mixer kept its position across the pause, so the song resumes exactly where it
        // stopped; the first DAC anchor after this corrects the nominal one.
        self.generation.set(self.mixer.play());
        self.nominal_anchor(now_ns, self.mixer.position_frames())
    }

    fn stop(&mut self) {
        self.mixer.stop();
    }
}

fn preload_bank(mixer: &Mixer, sfx_bank: &SfxBank) {
    let preload = {
        let bank = sfx_bank
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        bank.values()
            .map(|sample| Arc::clone(&sample.pcm))
            .collect::<Vec<_>>()
    };
    for sfx in preload {
        if !mixer.preload_sfx(sfx) {
            warn!("hit sfx preload skipped an empty or invalid sample");
        }
    }
}

/// Builds the best available sink for a decoded song: the device when it accepts the song's
/// format, otherwise silence with a logged reason.
pub fn sink_for(pcm: Option<Arc<Pcm>>, lead_s: f64, sfx_bank: Arc<SfxBank>) -> Box<dyn AudioSink> {
    sink_for_with_tempo(
        pcm,
        lead_s,
        sfx_bank,
        TempoMap::identity(),
        PitchMode::Preserve,
        false,
    )
}

/// Same as [`sink_for`], with the tempo map, pitch policy and mute state applied to the song.
pub fn sink_for_with_tempo(
    pcm: Option<Arc<Pcm>>,
    lead_s: f64,
    sfx_bank: Arc<SfxBank>,
    tempo: TempoMap,
    pitch: PitchMode,
    muted: bool,
) -> Box<dyn AudioSink> {
    match pcm {
        Some(pcm) => {
            match Sink::new_with_tempo(pcm, lead_s, sfx_bank, tempo, pitch, muted) {
                Ok(sink) => Box::new(sink),
                Err(error) => {
                    warn!("audio unavailable ({error}); the chart runs on the monotonic clock in silence");
                    Box::new(super::session::SilentSink::new(48_000))
                }
            }
        }
        None => Box::new(super::session::SilentSink::new(48_000)),
    }
}
