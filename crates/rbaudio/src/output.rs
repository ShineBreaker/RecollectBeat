use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;

use crate::{AudioError, Mixer};

/// The most recent output-callback anchor.
///
/// The first frame of the callback is predicted to reach the DAC at `playback_ns`, measured in
/// `CLOCK_MONOTONIC` nanoseconds. `frames_submitted` is cumulative for the stream, including
/// callbacks that rendered silence before the mixer was started. `song_frames` is the mixer's
/// position before rendering that first frame (song frames consumed since the last `play`, lead
/// silence included, 0 while stopped), which is what a play clock needs: it tracks the song
/// rather than the device, and goes backwards exactly when the song is restarted.
/// `generation` and `playing` identify the transport state that rendered the block, so a clock
/// can ignore anchors from before its own start or resume.
/// `next_playback_ns` projects the next callback's first frame under steady callback cadence for
/// nominal anchors taken between callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamAnchor {
    pub playback_ns: u128,
    pub next_playback_ns: u128,
    pub frames_submitted: u64,
    pub song_frames: u64,
    pub generation: u64,
    pub playing: bool,
    pub rate: u32,
    pub channels: u16,
}

struct AnchorStore {
    anchor: Mutex<Option<StreamAnchor>>,
    frames_submitted: AtomicU64,
    latency_frames: AtomicU64,
    /// Errors the stream's error callback reported (XRun, underrun, device lost).
    stream_errors: AtomicU64,
    /// The subset of `stream_errors` the backend classified as buffer underrun/overrun.
    xruns: AtomicU64,
}

impl AnchorStore {
    fn new() -> Self {
        Self {
            anchor: Mutex::new(None),
            frames_submitted: AtomicU64::new(0),
            latency_frames: AtomicU64::new(u64::MAX),
            stream_errors: AtomicU64::new(0),
            xruns: AtomicU64::new(0),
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
        // Android: a fixed ~5 ms callback (cpal caps the AAudio buffer at twice it)
        // keeps both the wait for the next callback and the queued output small.
        // Combined with the low-latency performance mode from cpal's `realtime`
        // feature, touch-triggered hit sounds land within a few milliseconds of
        // the judgement step. The callback anchors carry the real playback
        // timestamp, so the smaller buffer does not shift chart sync.
        #[cfg(target_os = "android")]
        let stream_config = cpal::StreamConfig {
            buffer_size: cpal::BufferSize::Fixed((rate / 200).clamp(64, 480)),
            ..stream_config
        };
        let anchor = Arc::new(AnchorStore::new());
        let callback_anchor = Arc::clone(&anchor);
        let callback_mixer = Arc::clone(&mixer);
        let error_anchor = Arc::clone(&anchor);
        let realtime_denied_logged = Arc::new(AtomicBool::new(false));
        let realtime_denied_for_callback = Arc::clone(&realtime_denied_logged);

        let stream = device
            .build_output_stream(
                stream_config,
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    // cpal's AAudio timestamp names the first frame of this callback. The render
                    // report carries the transport snapshot the block actually rendered from.
                    let report = callback_mixer.render(data);

                    let frames = data.len() / usize::from(channels);
                    let timestamp = info.timestamp();
                    let playback_ns = timestamp.playback.as_nanos();
                    let next_playback_ns = playback_ns.saturating_add(
                        (frames as u128).saturating_mul(1_000_000_000) / u128::from(rate),
                    );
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
                            next_playback_ns,
                            frames_submitted: submitted,
                            song_frames: report.start_frame,
                            generation: report.generation,
                            playing: report.playing,
                            rate,
                            channels,
                        });
                    }
                    callback_anchor
                        .latency_frames
                        .store(latency_frames, Ordering::Relaxed);
                },
                move |error| {
                    if error.kind() == cpal::ErrorKind::RealtimeDenied {
                        if !realtime_denied_for_callback.swap(true, Ordering::Relaxed) {
                            log::warn!(
                                "audio output did not get low-latency performance mode; the \
                                 stream may stay on a deep-buffer route: {error}"
                            );
                        }
                        return;
                    }
                    if error.kind() == cpal::ErrorKind::Xrun {
                        error_anchor.xruns.fetch_add(1, Ordering::Relaxed);
                    }
                    let count = error_anchor.stream_errors.fetch_add(1, Ordering::Relaxed) + 1;
                    if count <= 8 || count.is_multiple_of(1024) {
                        log::error!("rbaudio output stream error ({count}): {error}");
                    }
                },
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

    /// Errors the stream's error callback has reported (XRun, underrun, device lost) since the
    /// stream opened. A non-zero count on a running stream means the callback missed a deadline.
    pub fn stream_errors(&self) -> u64 {
        self.anchor.stream_errors.load(Ordering::Relaxed)
    }

    /// Buffer underrun/overrun callbacks (`cpal::ErrorKind::Xrun`) since the stream opened.
    pub fn xruns(&self) -> u64 {
        self.anchor.xruns.load(Ordering::Relaxed)
    }
}
