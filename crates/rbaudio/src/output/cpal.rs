//! cpal 后备输出：宿主平台的主路径，Android 上仅作 AAudio 主路打不开时的兜底。
//!
//! 锚点发布走无锁 Seqlock（[`AnchorCell`]），实时回调 0 互斥锁、0 分配、0 阻塞；断流恢复只在
//! 错误回调里打标记，由持有者调用 [`CpalOutput::recover`] 按退避间隔重建流。

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;

use super::anchor::AnchorCell;
use super::recovery_delay_ms;
use crate::{AudioError, Mixer, StreamAnchor};

/// 低延迟观测的三态编码：未知 / 已获得 / 被拒绝。
const LOW_LATENCY_UNKNOWN: u8 = 0;
const LOW_LATENCY_GRANTED: u8 = 1;
const LOW_LATENCY_DENIED: u8 = 2;

/// 音频回调与持有线程共享的观测状态：全部字段是原子量，回调只做原子更新。
struct Shared {
    anchor: AnchorCell,
    /// 当前有效流编号；重建时先换号，旧流残留回调只输出静音。
    active_stream: AtomicU64,
    /// 后端报告过的错误回调总数。
    stream_errors: AtomicU64,
    /// 其中被归类为 XRun 的子集。
    xruns: AtomicU64,
    /// 路由被后端自动切换的次数（`DeviceChanged`）。
    route_changes: AtomicU64,
    /// 低延迟性能模式观测（未知/已获得/被拒绝）。
    low_latency: AtomicU8,
    /// 后端是否报过 `RealtimeDenied`；重建流时清零。
    realtime_denied: AtomicBool,
    /// 后端在打开时报告的缓冲区帧数（AAudio 上为 burst 或固定回调帧数）。
    callback_frames: AtomicU64,
    /// 是否需要重建流（设备丢失或流失效）。
    needs_recovery: AtomicBool,
    recovery_attempts: AtomicU64,
    recoveries: AtomicU64,
    recovery_failures: AtomicU64,
    rate: u32,
    channels: u16,
}

impl Shared {
    fn new(rate: u32, channels: u16) -> Self {
        Self {
            anchor: AnchorCell::new(),
            active_stream: AtomicU64::new(0),
            stream_errors: AtomicU64::new(0),
            xruns: AtomicU64::new(0),
            route_changes: AtomicU64::new(0),
            low_latency: AtomicU8::new(LOW_LATENCY_UNKNOWN),
            realtime_denied: AtomicBool::new(false),
            callback_frames: AtomicU64::new(0),
            needs_recovery: AtomicBool::new(false),
            recovery_attempts: AtomicU64::new(0),
            recoveries: AtomicU64::new(0),
            recovery_failures: AtomicU64::new(0),
            rate,
            channels,
        }
    }

    fn low_latency(&self) -> Option<bool> {
        match self.low_latency.load(Ordering::Acquire) {
            LOW_LATENCY_GRANTED => Some(true),
            LOW_LATENCY_DENIED => Some(false),
            _ => None,
        }
    }

    fn latency_frames(&self) -> Option<u64> {
        self.anchor.latency_frames()
    }

    fn callback_frames(&self) -> Option<u64> {
        match self.callback_frames.load(Ordering::Relaxed) {
            0 => None,
            frames => Some(frames),
        }
    }

    /// 新流的路由必须重新实测：旧流上的观测不代表新流。
    fn reset_route_observations(&self) {
        self.anchor.reset_latency();
        self.low_latency
            .store(LOW_LATENCY_UNKNOWN, Ordering::Release);
        self.realtime_denied.store(false, Ordering::Release);
    }

    fn latency_ms(&self) -> Option<f64> {
        let frames = self.latency_frames()?;
        Some(frames as f64 * 1000.0 / f64::from(self.rate.max(1)))
    }

    /// 真实路由摘要（只含实际观测到的量，未知项写 `?`）。
    fn describe(&self) -> String {
        let low_latency = match self.low_latency() {
            Some(true) => "granted",
            Some(false) => "denied",
            None => "unknown",
        };
        format!(
            "backend=cpal rate={} channels={} buffer=default callback_frames={} \
             latency_frames={} latency_ms={} low_latency={} sharing=unspecified \
             usage=unspecified xruns={} stream_errors={} route_changes={} \
             recovery_attempts={} recoveries={} recovery_failures={} needs_recovery={}",
            self.rate,
            self.channels,
            optional_u64(self.callback_frames()),
            optional_u64(self.latency_frames()),
            self.latency_ms()
                .map_or_else(|| "?".to_owned(), |ms| format!("{ms:.1}")),
            low_latency,
            self.xruns.load(Ordering::Relaxed),
            self.stream_errors.load(Ordering::Relaxed),
            self.route_changes.load(Ordering::Relaxed),
            self.recovery_attempts.load(Ordering::Relaxed),
            self.recoveries.load(Ordering::Relaxed),
            self.recovery_failures.load(Ordering::Relaxed),
            self.needs_recovery.load(Ordering::Acquire),
        )
    }
}

fn optional_u64(value: Option<u64>) -> String {
    value.map_or_else(|| "?".to_owned(), |value| value.to_string())
}

pub(super) struct CpalOutput {
    mixer: Arc<Mixer>,
    shared: Arc<Shared>,
    /// 当前存活的流；恢复时会被替换。`None` 表示上次重建失败且尚未成功。
    stream: Mutex<Option<cpal::Stream>>,
    next_stream_id: AtomicU64,
    last_recovery: Mutex<Option<Instant>>,
    recovery_failures: AtomicU64,
    rate: u32,
    channels: u16,
}

impl CpalOutput {
    /// Open the default output device.
    ///
    /// A1 only accepts an `f32` configuration whose sample rate and channel count exactly match
    /// the mixer. If the device cannot provide one, this returns [`AudioError::Unsupported`] and
    /// includes the device default in the message; it does not silently switch formats.
    pub(super) fn open(mixer: Arc<Mixer>) -> Result<Self, AudioError> {
        let rate = mixer.rate;
        let channels = mixer.channels;
        let shared = Arc::new(Shared::new(rate, channels));
        let stream_id = 1;
        shared.active_stream.store(stream_id, Ordering::Release);
        let stream = build_stream(&mixer, &shared, stream_id, rate, channels)?;
        Ok(Self {
            mixer,
            shared,
            stream: Mutex::new(Some(stream)),
            next_stream_id: AtomicU64::new(2),
            last_recovery: Mutex::new(None),
            recovery_failures: AtomicU64::new(0),
            rate,
            channels,
        })
    }

    pub(super) fn anchor(&self) -> Option<StreamAnchor> {
        self.shared.anchor.anchor()
    }

    pub(super) fn latency_frames(&self) -> Option<u64> {
        self.shared.latency_frames()
    }

    pub(super) fn stream_errors(&self) -> u64 {
        self.shared.stream_errors.load(Ordering::Relaxed)
    }

    pub(super) fn xruns(&self) -> u64 {
        self.shared.xruns.load(Ordering::Relaxed)
    }

    pub(super) fn low_latency(&self) -> Option<bool> {
        self.shared.low_latency()
    }

    pub(super) fn callback_frames(&self) -> Option<u64> {
        self.shared.callback_frames()
    }

    pub(super) fn recoveries(&self) -> u64 {
        self.shared.recoveries.load(Ordering::Relaxed)
    }

    pub(super) fn recovery_failures(&self) -> u64 {
        self.shared.recovery_failures.load(Ordering::Relaxed)
    }

    pub(super) fn needs_recovery(&self) -> bool {
        self.shared.needs_recovery.load(Ordering::Acquire)
    }

    pub(super) fn route_description(&self) -> String {
        self.shared.describe()
    }

    /// 可控断流恢复：需要重建且已过退避间隔时重开流并继续从混音器当前位置渲染。
    pub(super) fn recover(&self) -> Result<bool, AudioError> {
        if !self.shared.needs_recovery.load(Ordering::Acquire) {
            return Ok(false);
        }
        let failures = self.recovery_failures.load(Ordering::Relaxed);
        {
            let mut last = self
                .last_recovery
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let now = Instant::now();
            let delay = Duration::from_millis(recovery_delay_ms(failures));
            if last.is_some_and(|attempt| now.duration_since(attempt) < delay) {
                return Ok(false);
            }
            *last = Some(now);
        }
        self.shared
            .recovery_attempts
            .fetch_add(1, Ordering::Relaxed);

        // 先让旧流失活再释放：旧流残留回调只输出静音，不再推进混音器位置。
        let stream_id = self.next_stream_id.fetch_add(1, Ordering::Relaxed);
        self.shared
            .active_stream
            .store(stream_id, Ordering::Release);
        let old = self
            .stream
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        drop(old);
        self.shared.reset_route_observations();
        // 新流可能在启动返回前就报错，不能在成功分支清除新请求。
        self.shared.needs_recovery.store(false, Ordering::Release);

        match build_stream(
            &self.mixer,
            &self.shared,
            stream_id,
            self.rate,
            self.channels,
        ) {
            Ok(stream) => {
                *self
                    .stream
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(stream);
                self.shared.recovery_failures.store(0, Ordering::Relaxed);
                self.shared.recoveries.fetch_add(1, Ordering::Relaxed);
                self.recovery_failures.store(0, Ordering::Relaxed);
                Ok(true)
            }
            Err(error) => {
                self.shared.needs_recovery.store(true, Ordering::Release);
                self.recovery_failures.fetch_add(1, Ordering::Relaxed);
                self.shared
                    .recovery_failures
                    .fetch_add(1, Ordering::Relaxed);
                Err(error)
            }
        }
    }
}

/// 选出一个与混音器完全同格式的 f32 输出配置；找不到时带上设备默认配置报错。
fn select_config(
    device: &cpal::Device,
    rate: u32,
    channels: u16,
) -> Result<cpal::SupportedStreamConfig, AudioError> {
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
    let Some(config) = chosen else {
        let default = device
            .default_output_config()
            .map_err(|error| AudioError::Device(format!("default output config: {error}")))?;
        return Err(AudioError::Unsupported(format!(
            "no f32 output config for {rate} Hz / {channels} channels; device default is \
             {} Hz / {} channels / {:?}",
            default.sample_rate(),
            default.channels(),
            default.sample_format()
        )));
    };
    Ok(config)
}

fn build_stream(
    mixer: &Arc<Mixer>,
    shared: &Arc<Shared>,
    stream_id: u64,
    rate: u32,
    channels: u16,
) -> Result<cpal::Stream, AudioError> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| AudioError::Device("no default output device".to_owned()))?;
    let stream_config = select_config(&device, rate, channels)?.config();
    // 显式使用 `BufferSize::Default`：cpal 的 AAudio 后端看到 Fixed 会把
    // `frames_per_data_callback` 固定成任意值、容量硬设成 2×它并关闭动态调优；Default 则让
    // AAudio 按硬件 burst 调度回调，并在检测到 XRun 时按 burst 整数倍扩大缓冲。
    let stream_config = cpal::StreamConfig {
        buffer_size: cpal::BufferSize::Default,
        ..stream_config
    };

    let callback_shared = Arc::clone(shared);
    let callback_mixer = Arc::clone(mixer);
    let error_shared = Arc::clone(shared);
    let realtime_denied_logged = Arc::new(AtomicBool::new(false));

    let stream = device
        .build_output_stream(
            stream_config,
            move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                // 旧流（重建前）的残留回调只输出静音：不再推进混音器，也不发布锚点。
                if callback_shared.active_stream.load(Ordering::Acquire) != stream_id {
                    data.fill(0.0);
                    return;
                }
                // cpal 的 AAudio 时间戳命名本次回调的首帧；渲染报告带出块实际渲染的
                // transport 快照（代次语义由调用方的时钟过滤）。
                let report = callback_mixer.render(data);

                let frames = data.len() / usize::from(channels);
                let timestamp = info.timestamp();
                // cpal 会在本次用户回调之前同步尝试上报 RealtimeDenied；若收到回调时该标志
                // 仍为假，说明后端没有拒绝低延迟性能模式。
                if !callback_shared.realtime_denied.load(Ordering::Acquire) {
                    let _ = callback_shared.low_latency.compare_exchange(
                        LOW_LATENCY_UNKNOWN,
                        LOW_LATENCY_GRANTED,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                }
                // 锚点投影与发布算法由 AnchorCell 统一实现，与 AAudio 后端共用。
                callback_shared.anchor.publish_block(
                    timestamp.playback.as_nanos(),
                    timestamp.callback.as_nanos(),
                    frames,
                    rate,
                    channels,
                    report.start_frame,
                    report.generation,
                    report.playing,
                );
            },
            move |error| {
                let kind = error.kind();
                match kind {
                    cpal::ErrorKind::RealtimeDenied => {
                        error_shared.realtime_denied.store(true, Ordering::Release);
                        error_shared
                            .low_latency
                            .store(LOW_LATENCY_DENIED, Ordering::Release);
                        if !realtime_denied_logged.swap(true, Ordering::Relaxed) {
                            log::warn!(
                                "audio output did not get low-latency performance mode; the \
                                 stream may stay on a deep-buffer route: {error}"
                            );
                        }
                        return;
                    }
                    cpal::ErrorKind::Xrun => {
                        error_shared.xruns.fetch_add(1, Ordering::Relaxed);
                    }
                    cpal::ErrorKind::DeviceChanged => {
                        // 流被自动改路由且仍然有效：只作废旧延迟观测，等下一次回调重测；
                        // 被拒绝的低延迟结论保留到重建流为止。
                        error_shared.route_changes.fetch_add(1, Ordering::Relaxed);
                        error_shared.anchor.reset_latency();
                        let _ = error_shared.low_latency.compare_exchange(
                            LOW_LATENCY_GRANTED,
                            LOW_LATENCY_UNKNOWN,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        );
                    }
                    cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated => {
                        // 设备丢失或流失效：只打标记，由持有者线程调用 recover() 重建。
                        error_shared.needs_recovery.store(true, Ordering::Release);
                    }
                    _ => {}
                }
                let count = error_shared.stream_errors.fetch_add(1, Ordering::Relaxed) + 1;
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
    // 查询后端真实缓冲帧数（AAudio 上为回调帧数或硬件 burst）；不猜测后端没报的值。
    if let Ok(frames) = stream.buffer_size() {
        if frames > 0 {
            shared
                .callback_frames
                .store(u64::from(frames), Ordering::Relaxed);
        }
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_route_starts_unknown_and_reports_only_observed_facts() {
        let shared = Shared::new(48_000, 2);
        assert_eq!(shared.low_latency(), None);
        assert_eq!(shared.latency_frames(), None);
        assert_eq!(shared.callback_frames(), None);
        let text = shared.describe();
        assert!(text.contains("rate=48000"));
        assert!(text.contains("low_latency=unknown"));
        assert!(text.contains("latency_frames=?"));
        assert!(text.contains("sharing=unspecified"));
        assert!(text.contains("usage=unspecified"));
    }

    #[test]
    fn shared_route_reports_measured_latency_and_verdict() {
        let shared = Shared::new(48_000, 2);
        shared
            .anchor
            .publish_block(5_000_000_000, 4_996_000_000, 192, 48_000, 2, 96, 7, true);
        shared
            .low_latency
            .store(LOW_LATENCY_GRANTED, Ordering::Release);
        assert_eq!(shared.low_latency(), Some(true));
        assert_eq!(shared.latency_frames(), Some(192));
        let ms = shared.latency_ms().unwrap();
        assert!(
            (ms - 4.0).abs() < 1e-9,
            "192 frames at 48 kHz = 4 ms, got {ms}"
        );
        let text = shared.describe();
        assert!(text.contains("latency_ms=4.0"));
        assert!(text.contains("low_latency=granted"));
    }

    #[test]
    fn reset_route_observations_forgets_the_previous_stream() {
        let shared = Shared::new(48_000, 2);
        shared
            .anchor
            .publish_block(5_000_000_000, 4_996_000_000, 192, 48_000, 2, 96, 7, true);
        shared
            .low_latency
            .store(LOW_LATENCY_DENIED, Ordering::Release);
        shared.realtime_denied.store(true, Ordering::Release);
        shared.reset_route_observations();
        assert_eq!(shared.low_latency(), None);
        assert_eq!(shared.latency_frames(), None);
        assert!(!shared.realtime_denied.load(Ordering::Acquire));
    }

    #[test]
    fn shared_anchor_is_readable_after_publish() {
        let shared = Shared::new(48_000, 2);
        assert_eq!(shared.anchor.anchor(), None);
        shared
            .anchor
            .publish_block(5_000_000_000, 4_996_000_000, 192, 48_000, 2, 96, 7, true);
        let anchor = shared.anchor.anchor().unwrap();
        assert_eq!(anchor.playback_ns, 5_000_000_000);
        assert_eq!(anchor.next_playback_ns, 5_004_000_000);
        assert_eq!(anchor.frames_submitted, 192);
        assert_eq!(anchor.song_frames, 96);
        assert_eq!(anchor.generation, 7);
        assert!(anchor.playing);
        assert_eq!(anchor.rate, 48_000);
        assert_eq!(anchor.channels, 2);
    }

    #[test]
    fn recovery_requires_a_reported_failure() {
        // 没有设备也能验证：未收到设备丢失/流失效时 recover 不会去碰设备。
        let mixer = Arc::new(Mixer::new(48_000, 2));
        let output = CpalOutput {
            mixer,
            shared: Arc::new(Shared::new(48_000, 2)),
            stream: Mutex::new(None),
            next_stream_id: AtomicU64::new(2),
            last_recovery: Mutex::new(None),
            recovery_failures: AtomicU64::new(0),
            rate: 48_000,
            channels: 2,
        };
        assert!(!output.needs_recovery());
        assert_eq!(output.recover(), Ok(false));
        assert_eq!(output.recoveries(), 0);
        assert_eq!(output.recovery_failures(), 0);
    }
}
