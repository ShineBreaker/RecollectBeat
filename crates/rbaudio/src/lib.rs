//! Audio output layer for RecollectBeat.
//!
//! `rbtime` 将音频时间映射为谱面时间。这里负责解码、混音与设备输出。
//! Android 优先使用 AAudio 的低延迟游戏流，请求独占，失败时尝试共享；
//! 原生路径不可用时回退 cpal。缓冲按设备实际 burst 调整，不假定固定回调时长。
//! [`Output::latency_frames`] 是回调到预计呈现的帧数，不是触摸到可听声的实测延迟。
//! 设备锚点使用 `CLOCK_MONOTONIC` 纳秒。
//!
//! Decoding supports OGG/Vorbis and PCM WAV, the two formats the play screen needs. Any channel
//! count is preserved by [`decode_file`]. The mixer owns all format conversion, so the audio
//! callback never allocates.
//!
//! Channel conversion is a local deterministic policy: mono is duplicated to every output
//! channel, a mono output averages the inputs, and wider outputs copy source channels. Arcade
//! downmix behaviour is **unknown**, so this is not claimed to match the original engine.
//! Output samples are soft-clipped with `tanh`, keeping the callback output in `[-1, 1]`.

pub mod nightcore;
pub mod tempo;

mod decode;
mod mixer;
mod output;

use std::fmt;

pub use decode::decode_file;
pub use mixer::Mixer;
pub use output::{Output, StreamAnchor};
pub use rbtime::TempoMap;

/// Decoded, interleaved audio. `channels` is the number of interleaved samples per frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

/// How playback-rate changes affect the rendered song audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PitchMode {
    /// Time-stretch the song so its pitch stays constant while tempo follows the map.
    Preserve,
    /// Resample the song at the effective rate, shifting pitch with playback speed.
    FollowRate,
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
