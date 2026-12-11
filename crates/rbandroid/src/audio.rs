//! The real audio sink: decoded song -> mixer -> device output, with DAC anchors for the clock.

use std::cell::Cell;
use std::sync::Arc;

use log::{info, warn};
use rbaudio::{AudioError, Mixer, Output, Pcm, StreamAnchor};
use rbtime::{Anchor, MonotonicNs};

use crate::session::AudioSink;

/// Decoded judgement sounds keyed by slot name (`hit_just`, …), shared with JNI installs
/// through an `Arc` so `nativeInstallHitSfx` can replace entries at any time.
pub type SfxBank = std::sync::RwLock<std::collections::HashMap<String, Arc<Pcm>>>;

pub struct Sink {
    mixer: Arc<Mixer>,
    output: Output,
    pcm: Arc<Pcm>,
    lead_s: f64,
    sfx_bank: Arc<SfxBank>,
    /// `frames_submitted` of the last anchor handed to the clock.
    seen_stream_frames: Cell<Option<u64>>,
}

impl Sink {
    /// Decoded song plus lead-in; opens the default output device matching the song's format.
    pub fn new(pcm: Arc<Pcm>, lead_s: f64, sfx_bank: Arc<SfxBank>) -> Result<Sink, AudioError> {
        let mixer = Arc::new(Mixer::new(pcm.rate, pcm.channels));
        let output = Output::open(Arc::clone(&mixer))?;
        info!(
            "audio output open: {} Hz / {} ch, latency {} frames",
            pcm.rate,
            pcm.channels,
            output
                .latency_frames()
                .map_or_else(|| "?".to_owned(), |f| f.to_string())
        );
        Ok(Sink {
            mixer,
            output,
            pcm,
            lead_s,
            sfx_bank,
            seen_stream_frames: Cell::new(None),
        })
    }

    /// Skip the anchor currently stored by the output: it describes the previous run (or the
    /// pause), and feeding it to the freshly reset clock would map "now" to the old song
    /// position for one frame.
    fn prime_seen_anchor(&self) {
        self.seen_stream_frames
            .set(self.output.anchor().map(|anchor| anchor.frames_submitted));
    }

    fn mixer_anchor(&self, anchor: &StreamAnchor) -> Anchor {
        Anchor {
            monotonic_ns: anchor.playback_ns,
            audio_frames: anchor.song_frames,
        }
    }
}

impl AudioSink for Sink {
    fn trigger_sfx(&self, key: &str, gain: f32) -> bool {
        // A bank lock poisoned by a failed install must not silence every later hit.
        let bank = self
            .sfx_bank
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(pcm) = bank.get(key).cloned() else {
            return false;
        };
        self.mixer.trigger_gain(pcm, gain);
        true
    }

    fn loop_sfx(&self, loop_id: &str, key: &str, gain: f32) {
        let bank = self
            .sfx_bank
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(pcm) = bank.get(key).cloned() {
            self.mixer.trigger_loop(loop_id, pcm, gain);
        }
    }

    fn release_sfx_loop(&self, loop_id: &str) {
        self.mixer.release_loop(loop_id);
    }

    fn release_all_sfx_loops(&self) {
        self.mixer.release_all_loops();
    }

    fn sample_rate(&self) -> u32 {
        self.mixer.rate()
    }

    fn begin(&mut self, now_ns: MonotonicNs) -> Anchor {
        self.mixer.set_song(Arc::clone(&self.pcm), self.lead_s);
        self.mixer.play();
        self.prime_seen_anchor();
        // Nominal anchor until the output's first callback reports the DAC position.
        Anchor {
            monotonic_ns: now_ns,
            audio_frames: 0,
        }
    }

    fn latest_anchor(&self) -> Option<Anchor> {
        let anchor = self.output.anchor()?;
        if self.seen_stream_frames.get() == Some(anchor.frames_submitted) {
            return None;
        }
        self.seen_stream_frames.set(Some(anchor.frames_submitted));
        Some(self.mixer_anchor(&anchor))
    }

    fn pause(&mut self) {
        self.mixer.pause();
    }

    fn resume(&mut self, now_ns: MonotonicNs, _chart_frames: u64) -> Anchor {
        // The mixer kept its position across the pause, so the song resumes exactly where it
        // stopped; the first DAC anchor after this corrects the nominal one.
        self.mixer.play();
        self.prime_seen_anchor();
        Anchor {
            monotonic_ns: now_ns,
            audio_frames: self.mixer.position_frames(),
        }
    }

    fn stop(&mut self) {
        self.mixer.stop();
    }
}

/// Builds the best available sink for a decoded song: the device when it accepts the song's
/// format, otherwise silence with a logged reason.
pub fn sink_for(pcm: Option<Arc<Pcm>>, lead_s: f64, sfx_bank: Arc<SfxBank>) -> Box<dyn AudioSink> {
    match pcm {
        Some(pcm) => {
            match Sink::new(pcm, lead_s, sfx_bank) {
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
