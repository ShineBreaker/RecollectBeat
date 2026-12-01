use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;

use crate::{AudioError, Mixer};

/// The most recent output-callback anchor.
///
/// The last frame in `frames_submitted` is predicted to reach the DAC at `playback_ns`, measured
/// in `CLOCK_MONOTONIC` nanoseconds. `frames_submitted` is cumulative for the stream, including
/// callbacks that rendered silence before the mixer was started. `song_frames` is the mixer's
/// position after this callback (song frames consumed since the last `play`, lead silence
/// included, 0 while stopped), which is what a play clock needs: it tracks the song rather than
/// the device, and goes backwards exactly when the song is restarted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamAnchor {
    pub playback_ns: u128,
    pub frames_submitted: u64,
    pub song_frames: u64,
    pub rate: u32,
    pub channels: u16,
}

struct AnchorStore {
    anchor: Mutex<Option<StreamAnchor>>,
    frames_submitted: AtomicU64,
    latency_frames: AtomicU64,
}

impl AnchorStore {
    fn new() -> Self {
        Self {
            anchor: Mutex::new(None),
            frames_submitted: AtomicU64::new(0),
            latency_frames: AtomicU64::new(u64::MAX),
        }
    }
}

/// Open output stream and its shared anchor.
///
/// Dropping the value closes the cpal stream.
pub struct Output {
    _stream: cpal::Stream,
    anchor: Arc<AnchorStore>,
}

impl Output {
    /// Open the default output device.
    ///
    /// A1 only accepts an `f32` configuration whose sample rate and channel count exactly match
    /// the mixer. If the device cannot provide one, this returns [`AudioError::Unsupported`] and
    /// includes the device default in the message; it does not silently switch formats.
    pub fn open(mixer: Arc<Mixer>) -> Result<Self, AudioError> {
        let rate = mixer.rate;
        let channels = mixer.channels;
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| AudioError::Device("no default output device".to_owned()))?;

        let configs = device
            .supported_output_configs()
            .map_err(|error| AudioError::Device(format!("supported output configs: {error}")))?;
        let chosen = configs.into_iter().find_map(|range| {
            if range.channels() != channels
                || range.sample_format() != SampleFormat::F32
                || range.min_sample_rate() > rate
                || range.max_sample_rate() < rate
            {
                return None;
            }
            range.try_with_sample_rate(rate)
        });

        let chosen = match chosen {
            Some(config) => config,
            None => {
                let default = device.default_output_config().map_err(|error| {
                    AudioError::Device(format!("default output config: {error}"))
                })?;
                return Err(AudioError::Unsupported(format!(
                    "no f32 output config for {rate} Hz / {channels} channels; device default is \
                     {} Hz / {} channels / {:?}",
                    default.sample_rate(),
                    default.channels(),
                    default.sample_format()
                )));
            }
        };

        let stream_config = chosen.config();
        let anchor = Arc::new(AnchorStore::new());
        let callback_anchor = Arc::clone(&anchor);
        let callback_mixer = Arc::clone(&mixer);

        let stream = device
            .build_output_stream(
                stream_config,
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    callback_mixer.render(data);
                    let song_frames = callback_mixer.position_frames();

                    let frames = data.len() / usize::from(channels);
                    let timestamp = info.timestamp();
                    let playback_ns = timestamp.playback.as_nanos();
                    let latency_ns = playback_ns.saturating_sub(timestamp.callback.as_nanos());
                    let latency_frames =
                        (latency_ns.saturating_mul(u128::from(rate)) / 1_000_000_000) as u64;
                    let submitted = callback_anchor
                        .frames_submitted
                        .fetch_add(frames as u64, Ordering::Relaxed)
                        + frames as u64;

                    if let Ok(mut slot) = callback_anchor.anchor.lock() {
                        *slot = Some(StreamAnchor {
                            playback_ns,
                            frames_submitted: submitted,
                            song_frames,
                            rate,
                            channels,
                        });
                    }
                    callback_anchor
                        .latency_frames
                        .store(latency_frames, Ordering::Relaxed);
                },
                move |error| eprintln!("rbaudio output stream error: {error}"),
                None,
            )
            .map_err(|error| AudioError::Device(format!("build output stream: {error}")))?;
        stream
            .play()
            .map_err(|error| AudioError::Device(format!("start output stream: {error}")))?;

        Ok(Self {
            _stream: stream,
            anchor,
        })
    }

    /// Return the most recent callback anchor, if the stream has produced one.
    pub fn anchor(&self) -> Option<StreamAnchor> {
        self.anchor.anchor.lock().ok().and_then(|slot| *slot)
    }

    /// Return cpal's callback-to-playback prediction in frames, when the backend reports it.
    pub fn latency_frames(&self) -> Option<u64> {
        match self.anchor.latency_frames.load(Ordering::Relaxed) {
            u64::MAX => None,
            frames => Some(frames),
        }
    }
}
