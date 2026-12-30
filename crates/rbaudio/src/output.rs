//! 设备输出层：Android 用 AAudio 原生流，其他平台（以及 Android 兜底）用 cpal。
//!
//! - 锚点发布是**无锁**的：两个后端都用 Seqlock（[`anchor::AnchorCell`]）把
//!   [`StreamAnchor`] 从实时回调交给读者，回调中 0 互斥锁、0 分配、0 阻塞；锚点保留
//!   `generation`/`playing` 代次语义，时钟据此忽略重启或恢复前的旧块。
//! - Android 主路径直接配置 AAudio（见 [`aaudio`]）：原生采样率（由调用方按系统查询值传入）、
//!   `LowLatency`、`Usage::Game`、`ContentType::Music`、独占回退共享、按硬件 burst 对齐的
//!   动态缓冲与 XRun 调优；所有路由字段都来自 AAudio getter 的真实读回。
//! - cpal 兜底路径（见 [`cpal`]）无法设置 `Usage`/`SharingMode`/容量（cpal 0.18.2 的 AAudio
//!   后端没有调用对应 builder setter），因此它只如实报告 `sharing=unspecified`、
//!   `usage=unspecified`，不猜测设备实际值；缓冲用 `BufferSize::Default` 让 AAudio 按 burst
//!   调度并由 cpal 在 XRun 时按 burst 调优。
//! - 断流恢复是可控的：错误回调只打 `needs_recovery` 标记，由持有者调用 [`Output::recover`]
//!   在指数退避后重建流；重建从混音器当前 transport 位置继续渲染，不重置歌曲。

use std::sync::Arc;

use crate::{AudioError, Mixer};

#[cfg(target_os = "android")]
mod aaudio;
mod anchor;
mod cpal;

/// 断流恢复的退避间隔：首次 250 ms，连续失败按 2 倍退避到 4 s。
const RECOVERY_BACKOFF_MIN_MS: u64 = 250;
const RECOVERY_BACKOFF_MAX_MS: u64 = 4_000;

/// The most recent output-callback anchor.
///
/// The first frame of the callback is predicted to reach the DAC at `playback_ns`, measured in
/// `CLOCK_MONOTONIC` nanoseconds. `frames_submitted` is cumulative for this [`Output`], including
/// callbacks that rendered silence and callbacks from streams that were rebuilt by
/// [`Output::recover`]. `song_frames` is the mixer's position before rendering that first frame
/// (song frames consumed since the last `play`, lead silence included, 0 while stopped), which is
/// what a play clock needs: it tracks the song rather than the device, and goes backwards exactly
/// when the song is restarted. `generation` and `playing` identify the transport state that
/// rendered the block, so a clock can ignore anchors from before its own start or resume.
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

/// 断流重建的退避毫秒数：连续失败每多一次翻倍，封顶 4 秒。
pub(super) fn recovery_delay_ms(failures: u64) -> u64 {
    let shift = u32::try_from(failures.min(4)).unwrap_or(4);
    (RECOVERY_BACKOFF_MIN_MS << shift).min(RECOVERY_BACKOFF_MAX_MS)
}

enum Backend {
    #[cfg(target_os = "android")]
    Aaudio(aaudio::AaudioOutput),
    Cpal(cpal::CpalOutput),
}

/// Open output stream and its shared anchor.
///
/// Dropping the value closes the device stream.
pub struct Output {
    backend: Backend,
}

impl Output {
    /// Open the default output device.
    ///
    /// Only an `f32` configuration whose sample rate and channel count exactly match the mixer
    /// is accepted. If the device cannot provide one, this returns [`AudioError::Unsupported`]
    /// and includes the device default in the message; it does not silently switch formats.
    pub fn open(mixer: Arc<Mixer>) -> Result<Self, AudioError> {
        Self::open_with_burst_hint(mixer, None)
    }

    /// 与 [`Output::open`] 相同，额外接受系统查询到的硬件帧缓冲长度（burst）提示。
    ///
    /// Android 主路径用它把 AAudio 缓冲容量按 burst 对齐配置（容量 4×burst、初始 2×burst，
    /// XRun 时逐 burst 增长）；`None` 表示系统没有报告该值，此时保留 AAudio 默认缓冲策略，
    /// 不猜测硬件参数。
    pub fn open_with_burst_hint(
        mixer: Arc<Mixer>,
        burst_hint: Option<u32>,
    ) -> Result<Self, AudioError> {
        #[cfg(target_os = "android")]
        {
            match aaudio::AaudioOutput::open(Arc::clone(&mixer), burst_hint) {
                Ok(output) => {
                    return Ok(Self {
                        backend: Backend::Aaudio(output),
                    })
                }
                Err(error) => log::warn!(
                    "AAudio primary output unavailable ({error}); falling back to cpal output"
                ),
            }
        }
        let _ = burst_hint;
        let output = cpal::CpalOutput::open(mixer)?;
        Ok(Self {
            backend: Backend::Cpal(output),
        })
    }

    /// Return the most recent callback anchor, if the stream has produced one.
    pub fn anchor(&self) -> Option<StreamAnchor> {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.anchor(),
            Backend::Cpal(output) => output.anchor(),
        }
    }

    /// Return the measured callback-to-playback latency in frames, when available.
    pub fn latency_frames(&self) -> Option<u64> {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.latency_frames(),
            Backend::Cpal(output) => output.latency_frames(),
        }
    }

    /// Errors the stream's error callback has reported (XRun, underrun, device lost).
    pub fn stream_errors(&self) -> u64 {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.stream_errors(),
            Backend::Cpal(output) => output.stream_errors(),
        }
    }

    /// Buffer underrun/overrun events the backend reported since the stream opened.
    pub fn xruns(&self) -> u64 {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.xruns(),
            Backend::Cpal(output) => output.xruns(),
        }
    }

    /// 后端是否确认了低延迟性能模式：`Some(true)` 已获得、`Some(false)` 被拒绝/未获得、
    /// `None` 尚未观测到（不做猜测）。
    pub fn low_latency(&self) -> Option<bool> {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.low_latency(),
            Backend::Cpal(output) => output.low_latency(),
        }
    }

    /// 后端报告的缓冲/回调帧数；后端未报告时为 `None`。
    pub fn callback_frames(&self) -> Option<u64> {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.callback_frames(),
            Backend::Cpal(output) => output.callback_frames(),
        }
    }

    /// 成功重建输出流的次数（[`Output::recover`]）。
    pub fn recoveries(&self) -> u64 {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.recoveries(),
            Backend::Cpal(output) => output.recoveries(),
        }
    }

    /// 重建输出流失败的次数。
    pub fn recovery_failures(&self) -> u64 {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.recovery_failures(),
            Backend::Cpal(output) => output.recovery_failures(),
        }
    }

    /// 后端是否报告过需要重建流的错误（设备丢失 / 流失效）。
    pub fn needs_recovery(&self) -> bool {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.needs_recovery(),
            Backend::Cpal(output) => output.needs_recovery(),
        }
    }

    /// 真实路由摘要，供日志与诊断查询（只含实际观测值）。
    pub fn route_description(&self) -> String {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.route_description(),
            Backend::Cpal(output) => output.route_description(),
        }
    }

    /// 可控断流恢复：需要重建且已过退避间隔时重开流并继续从混音器当前位置渲染。
    ///
    /// 返回 `Ok(true)` 表示新流已启动，`Ok(false)` 表示无需恢复或被退避间隔挡住，
    /// `Err` 表示本次重建失败。
    pub fn recover(&self) -> Result<bool, AudioError> {
        match &self.backend {
            #[cfg(target_os = "android")]
            Backend::Aaudio(output) => output.recover(),
            Backend::Cpal(output) => output.recover(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_delay_grows_and_caps() {
        assert_eq!(recovery_delay_ms(0), 250);
        assert_eq!(recovery_delay_ms(1), 500);
        assert_eq!(recovery_delay_ms(2), 1_000);
        assert_eq!(recovery_delay_ms(3), 2_000);
        assert_eq!(recovery_delay_ms(4), 4_000);
        assert_eq!(recovery_delay_ms(100), 4_000);
    }
}
