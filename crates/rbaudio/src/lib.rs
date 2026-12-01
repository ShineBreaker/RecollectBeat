//! Audio output layer for RecollectBeat.
//!
//! Layering: `rbtime` owns the clock model and the mapping from chart time to audio time. This
//! crate only decodes files, mixes them into a fixed output format, and exposes the cpal stream
//! anchor that the clock model consumes. It does not read the wall clock itself.
//!
//! Latency and AAudio performance mode: cpal does not expose AAudio's performance mode, so A1
//! does not request a low-latency stream and the exact device latency is **unknown / pending A3**.
//! [`Output::latency_frames`] reports the callback-to-playback prediction cpal exposes, when the
//! backend provides it. The stream anchor is passed through as `CLOCK_MONOTONIC` nanoseconds;
//! converting cpal's backend timestamp into that domain is the backend's responsibility.
//!
//! Decoding supports OGG/Vorbis and PCM WAV, the two formats the play screen needs. Any channel
//! count is preserved by [`decode_file`]. The mixer owns all format conversion, so the audio
//! callback never allocates.
//!
//! Channel conversion is a local deterministic policy: mono is duplicated to every output
//! channel, a mono output averages the inputs, and wider outputs copy source channels. Arcade
//! downmix behaviour is **unknown**, so this is not claimed to match the original engine.
//! Output samples are soft-clipped with `tanh`, keeping the callback output in `[-1, 1]`.

mod decode;
mod mixer;
mod output;

use std::fmt;

pub use decode::decode_file;
pub use mixer::Mixer;
pub use output::{Output, StreamAnchor};

/// Decoded, interleaved audio. `channels` is the number of interleaved samples per frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

/// Errors produced while decoding or opening the output device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    Decode(String),
    Device(String),
    Unsupported(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(message) => write!(f, "audio decode error: {message}"),
            Self::Device(message) => write!(f, "audio device error: {message}"),
            Self::Unsupported(message) => write!(f, "unsupported audio configuration: {message}"),
        }
    }
}

impl std::error::Error for AudioError {}
