//! Android AAudio 原生输出：直接调用 NDK 的稳定 C API（`libaaudio`）。
//!
//! 为什么不走 cpal：cpal 0.18.2 的 AAudio 后端（`src/host/aaudio/mod.rs`）只设置方向、
//! 声道、采样率、格式、固定缓冲与 LowLatency，它没有暴露：
//! - `AAudioStreamBuilder_setUsage` / `setContentType`（无法声明 Game 音频）；
//! - `AAudioStreamBuilder_setSharingMode`（无法优先独占、失败再退回共享）；
//! - `AAudioStreamBuilder_setBufferCapacityInFrames`（无法给按 burst 的动态调优留容量）；
//! - 真实路由查询（performance/sharing/usage/device id/burst/容量等 getter）。
//!
//! 所以 Android 主输出在这里直接配置并查询 AAudio，同时保持与 cpal 路径相同的
//! `Arc<Mixer>::render(&mut [f32])` 与 [`crate::Output`] 契约。
//!
//! 配置策略（全部是实际请求，实际结果只用 getter 读回，不猜测）：
//! - `PerformanceMode::LowLatency`、`Usage::Game`、`ContentType::Music`；
//! - 共享模式先请求 `Exclusive`，打开失败再退回 `Shared`，并读回真实共享模式；
//! - 不调用 `AAudioStreamBuilder_setFramesPerDataCallback`：让 AAudio 按硬件 burst 调度
//!   回调；若拿到硬件帧缓冲提示（AudioManager 真实值），容量设为 4×burst、初始缓冲设为
//!   2×burst，每次检测到新的 XRun 按 burst 递增到容量上限；
//! - 回调只做无锁锚点发布与 `Mixer::render`，不分配、不阻塞、不持互斥锁；
//! - 错误回调只打原子标记；由持有者调用 [`AaudioOutput::recover`] 按指数退避重建流，
//!   重建后继续从混音器当前 transport 位置渲染（transport generation 不变）。

use std::ffi::c_void;
use std::panic::AssertUnwindSafe;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rbtime::{MonotonicClock, SystemMonotonic};

use super::anchor::AnchorCell;
use super::recovery_delay_ms;
use crate::{AudioError, Mixer, StreamAnchor};

/// 不透明类型的占位定义；由 AAudio 自己分配与释放。
#[repr(C)]
struct AaudioStream {
    _private: [u8; 0],
}

/// 不透明类型的占位定义；由 AAudio 自己分配与释放。
#[repr(C)]
struct AaudioStreamBuilder {
    _private: [u8; 0],
}

type DataCallback = unsafe extern "C" fn(*mut AaudioStream, *mut c_void, *mut c_void, i32) -> i32;
type ErrorCallback = unsafe extern "C" fn(*mut AaudioStream, *mut c_void, i32);

// AAudio 稳定 C API（Android NDK `aaudio/AAudio.h`，API 26 起可用；应用 minSdk 31）。
// 直接声明避免新增依赖：链接的 `libaaudio` 位于 NDK 平台 sysroot 中。
#[link(name = "aaudio")]
#[allow(non_snake_case)]
extern "C" {
    fn AAudio_createStreamBuilder(builder: *mut *mut AaudioStreamBuilder) -> i32;
    fn AAudioStreamBuilder_delete(builder: *mut AaudioStreamBuilder) -> i32;
    fn AAudioStreamBuilder_setDirection(builder: *mut AaudioStreamBuilder, direction: i32);
    fn AAudioStreamBuilder_setChannelCount(builder: *mut AaudioStreamBuilder, channel_count: i32);
    fn AAudioStreamBuilder_setSampleRate(builder: *mut AaudioStreamBuilder, sample_rate: i32);
    fn AAudioStreamBuilder_setFormat(builder: *mut AaudioStreamBuilder, format: i32);
    fn AAudioStreamBuilder_setPerformanceMode(builder: *mut AaudioStreamBuilder, mode: i32);
    fn AAudioStreamBuilder_setSharingMode(builder: *mut AaudioStreamBuilder, mode: i32);
    fn AAudioStreamBuilder_setUsage(builder: *mut AaudioStreamBuilder, usage: i32);
    fn AAudioStreamBuilder_setContentType(builder: *mut AaudioStreamBuilder, content_type: i32);
    fn AAudioStreamBuilder_setBufferCapacityInFrames(
        builder: *mut AaudioStreamBuilder,
        num_frames: i32,
    );
    fn AAudioStreamBuilder_setDataCallback(
        builder: *mut AaudioStreamBuilder,
        callback: Option<DataCallback>,
        user_data: *mut c_void,
    );
    fn AAudioStreamBuilder_setErrorCallback(
        builder: *mut AaudioStreamBuilder,
        callback: Option<ErrorCallback>,
        user_data: *mut c_void,
    );
    fn AAudioStreamBuilder_openStream(
        builder: *mut AaudioStreamBuilder,
        stream: *mut *mut AaudioStream,
    ) -> i32;
    fn AAudioStream_close(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_requestStart(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_waitForStateChange(
        stream: *mut AaudioStream,
        input_state: i32,
        next_state: *mut i32,
        timeout_nanoseconds: i64,
    ) -> i32;
    fn AAudioStream_getSampleRate(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getChannelCount(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getFormat(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getFramesPerBurst(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getFramesPerDataCallback(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getBufferCapacityInFrames(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getBufferSizeInFrames(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_setBufferSizeInFrames(stream: *mut AaudioStream, num_frames: i32) -> i32;
    fn AAudioStream_getXRunCount(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getPerformanceMode(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getSharingMode(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getUsage(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getDeviceId(stream: *mut AaudioStream) -> i32;
    fn AAudioStream_getFramesWritten(stream: *mut AaudioStream) -> i64;
    fn AAudioStream_getTimestamp(
        stream: *mut AaudioStream,
        clockid: i32,
        frame_position: *mut i64,
        time_nanoseconds: *mut i64,
    ) -> i32;
}

// AAudio 常量（与 `aaudio/AAudio.h` 同名值一致）。
const AAUDIO_DIRECTION_OUTPUT: i32 = 0;
const AAUDIO_FORMAT_PCM_FLOAT: i32 = 2;
const AAUDIO_PERFORMANCE_MODE_LOW_LATENCY: i32 = 12;
const AAUDIO_SHARING_MODE_EXCLUSIVE: i32 = 0;
const AAUDIO_SHARING_MODE_SHARED: i32 = 1;
const AAUDIO_USAGE_GAME: i32 = 14;
const AAUDIO_CONTENT_TYPE_MUSIC: i32 = 2;
const AAUDIO_STREAM_STATE_STARTING: i32 = 3;
const AAUDIO_STREAM_STATE_STARTED: i32 = 4;
const AAUDIO_CALLBACK_RESULT_CONTINUE: i32 = 0;
const AAUDIO_CALLBACK_RESULT_STOP: i32 = 1;
const CLOCK_MONOTONIC: i32 = 1;
const AAUDIO_ERROR_DISCONNECTED: i32 = -899;
const AAUDIO_ERROR_INTERNAL: i32 = -896;
const AAUDIO_ERROR_INVALID_STATE: i32 = -895;
const AAUDIO_ERROR_INVALID_HANDLE: i32 = -892;
const AAUDIO_ERROR_UNAVAILABLE: i32 = -889;
const AAUDIO_ERROR_NO_SERVICE: i32 = -881;

/// 缓冲容量按硬件 burst 的倍数配置：留 4 个 burst 给运行时调优。
const CAPACITY_BURSTS: u32 = 4;
/// 初始缓冲大小按 2 个 burst 起步（低延迟），检测到 XRun 再逐 burst 增长。
const START_BURSTS: i32 = 2;
/// 小于该值的帧缓冲提示不当作 burst（避免异常属性把容量算得过小）。
const MIN_BURST_HINT: u32 = 16;
/// 等待流进入 Started 状态的上限（与 cpal 的 AAudio 后端同量级）。
const START_TIMEOUT_NS: i64 = 2_000_000_000;

/// 低延迟观测编码：未知 / 已获得 / 被拒绝（与 cpal 路径语义一致）。
const LOW_LATENCY_UNKNOWN: u8 = 0;
const LOW_LATENCY_GRANTED: u8 = 1;
const LOW_LATENCY_DENIED: u8 = 2;

/// 音频回调与持有线程共享的观测状态：全部原子量，回调只做原子更新。
struct Shared {
    anchor: AnchorCell,
    /// 本输出的混音器；格式固定，已按流的精确请求格式校验。
    mixer: Arc<Mixer>,
    /// 当前有效流编号；重建时先换号，旧流残留回调只输出静音。
    active_stream: AtomicU64,
    /// 已检测到的 XRun 增量总和。
    xruns: AtomicU64,
    /// AAudio 错误回调报告的错误总数。
    stream_errors: AtomicU64,
    recoveries: AtomicU64,
    recovery_attempts: AtomicU64,
    recovery_failures: AtomicU64,
    needs_recovery: AtomicBool,
    /// 实际拿到的性能模式：未知 / 低延迟 / 非低延迟。
    low_latency: AtomicU8,
    /// 当前缓冲大小（帧），动态调优时更新。
    buffer_size_frames: AtomicU32,
}

impl Shared {
    fn new(mixer: Arc<Mixer>) -> Self {
        Self {
            anchor: AnchorCell::new(),
            mixer,
            active_stream: AtomicU64::new(0),
            xruns: AtomicU64::new(0),
            stream_errors: AtomicU64::new(0),
            recoveries: AtomicU64::new(0),
            recovery_attempts: AtomicU64::new(0),
            recovery_failures: AtomicU64::new(0),
            needs_recovery: AtomicBool::new(false),
            low_latency: AtomicU8::new(LOW_LATENCY_UNKNOWN),
            buffer_size_frames: AtomicU32::new(0),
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
}

/// 每条流的数据回调状态。AAudio 保证数据回调与错误回调不会并发，而持有线程只在关闭
/// 流之后才回收这块内存，因此回调里独占访问它是安全的。
struct CallbackState {
    shared: Arc<Shared>,
    stream_id: u64,
    /// 打开时读到的硬件 burst 帧数；小于等于 0 表示后端没报，不做 burst 调优。
    burst_frames: i32,
    /// 上次读到的 `x_run_count`，用于增量计数与只对新 XRun 扩大缓冲。
    previous_xruns: i32,
}

/// 数据回调的 C 入口：跨 FFI 边界的 panic 必须被拦住（Release 下 panic=abort）。
unsafe extern "C" fn data_callback(
    stream: *mut AaudioStream,
    user_data: *mut c_void,
    audio_data: *mut c_void,
    num_frames: i32,
) -> i32 {
    match std::panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 指针来源与生命周期由调用契约（本模块的打开/关闭路径）保证。
        unsafe { render_block(stream, user_data, audio_data, num_frames) }
    })) {
        Ok(result) => result,
        Err(_) => {
            // SAFETY: user_data 若为空则跳过；否则指向本流存活的 CallbackState。
            if !user_data.is_null() {
                unsafe {
                    let state = &*user_data.cast::<CallbackState>();
                    record_stream_error(&state.shared, AAUDIO_ERROR_INTERNAL);
                }
            }
            AAUDIO_CALLBACK_RESULT_STOP
        }
    }
}

/// 数据回调实体：渲染一块输出，无锁发布锚点，检测 XRun 并按 burst 扩缓冲。
///
/// # Safety
///
/// `stream` 必须是当前有效 AAudio 流指针，`user_data` 必须指向本流存活的
/// [`CallbackState`]，`audio_data` 必须在 `num_frames` 帧内可写（PCM_FLOAT）。
unsafe fn render_block(
    stream: *mut AaudioStream,
    user_data: *mut c_void,
    audio_data: *mut c_void,
    num_frames: i32,
) -> i32 {
    if stream.is_null() || user_data.is_null() {
        return AAUDIO_CALLBACK_RESULT_STOP;
    }
    // SAFETY: 见函数契约；回调不并发，且持有线程在关闭流之后才回收 CallbackState。
    let state = &mut *user_data.cast::<CallbackState>();
    let shared = &state.shared;
    let channels = usize::from(shared.mixer.channels());
    if num_frames <= 0 {
        return AAUDIO_CALLBACK_RESULT_CONTINUE;
    }
    let frames = num_frames as usize;
    if channels == 0 || audio_data.is_null() {
        record_stream_error(shared, AAUDIO_ERROR_INTERNAL);
        return AAUDIO_CALLBACK_RESULT_STOP;
    }
    let Some(samples) = frames.checked_mul(channels) else {
        return AAUDIO_CALLBACK_RESULT_STOP;
    };
    // SAFETY: 打开流时已确认格式为 PCM_FLOAT，AAudio 保证本回调的 data 缓冲至少可写
    // num_frames × channelCount 个样本。
    let out = std::slice::from_raw_parts_mut(audio_data.cast::<f32>(), samples);

    // 旧流（重建前）的残留回调只输出静音：不推进混音器，也不发布锚点。
    if shared.active_stream.load(Ordering::Acquire) != state.stream_id {
        out.fill(0.0);
        return AAUDIO_CALLBACK_RESULT_CONTINUE;
    }
    let report = shared.mixer.render(out);
    let rate = shared.mixer.rate().max(1);

    // 时间戳：查询失败就不发布锚点（不猜测播放时刻）。
    let mut frame_position: i64 = 0;
    let mut time_nanoseconds: i64 = 0;
    // SAFETY: stream 有效；两个输出指针都是栈上可写变量。
    let timestamp_ok = AAudioStream_getTimestamp(
        stream,
        CLOCK_MONOTONIC,
        &mut frame_position,
        &mut time_nanoseconds,
    ) >= 0;
    if timestamp_ok {
        // SAFETY: stream 有效。
        let written = AAudioStream_getFramesWritten(stream);
        // 时间戳的写指针语义（与 cpal AAudio 后端同一算法）：
        // - `AAudioStream_getTimestamp` 返回未来会被 DAC 呈现的 `frame_position` 及其时刻
        //   `time_nanoseconds`（CLOCK_MONOTONIC）；仅在流已经 Started 后有效，否则失败并被
        //   上面跳过（不猜测播放时刻）。
        // - 数据回调内 `getFramesWritten` 是本回调首帧的写指针（此前回调累计提交的帧数，
        //   本块的帧在回调返回后才计入），所以首帧 DAC 时刻 =
        //   `time_nanoseconds + (written - frame_position) / rate`。
        let delta_frames = i128::from(written) - i128::from(frame_position);
        let playback_ns_signed =
            i128::from(time_nanoseconds) + delta_frames * 1_000_000_000 / i128::from(rate);
        if playback_ns_signed >= 0 {
            // 锚点投影与发布算法由 AnchorCell 统一实现，与 cpal 后端共用。
            shared.anchor.publish_block(
                playback_ns_signed as u128,
                SystemMonotonic.now_ns(),
                frames,
                rate,
                shared.mixer.channels(),
                report.start_frame,
                report.generation,
                report.playing,
            );
        }
    }

    // XRun 增量计数；只有新的 XRun 才按 burst 扩缓冲（无分配、只调一个 AAudio setter）。
    // SAFETY: stream 有效。
    let xrun_count = AAudioStream_getXRunCount(stream);
    if xrun_count > state.previous_xruns {
        let delta = u32::try_from(xrun_count - state.previous_xruns).unwrap_or(0);
        shared.xruns.fetch_add(u64::from(delta), Ordering::Relaxed);
        state.previous_xruns = xrun_count;
        grow_buffer(stream, state);
    }
    AAUDIO_CALLBACK_RESULT_CONTINUE
}

/// 检测到 XRun 后把缓冲扩大一个 burst，上限为流的容量（容量本身按 burst 对齐配置）。
///
/// # Safety
///
/// `stream` 必须是有效 AAudio 流指针。
unsafe fn grow_buffer(stream: *mut AaudioStream, state: &mut CallbackState) {
    if state.burst_frames <= 0 {
        return;
    }
    // SAFETY: stream 有效；getter/setter 只读改写流内部缓冲阈值。
    let capacity = AAudioStream_getBufferCapacityInFrames(stream);
    let current = AAudioStream_getBufferSizeInFrames(stream);
    if capacity <= 0 || current <= 0 {
        return;
    }
    let target = current.saturating_add(state.burst_frames).min(capacity);
    if target <= current {
        return;
    }
    // SAFETY: 同上；AAudio 文档允许在数据回调内调整缓冲大小。
    if AAudioStream_setBufferSizeInFrames(stream, target) >= 0 {
        let actual = AAudioStream_getBufferSizeInFrames(stream);
        if actual > 0 {
            state
                .shared
                .buffer_size_frames
                .store(actual as u32, Ordering::Relaxed);
        }
    }
}

/// 错误回调的 C 入口：只记录原子标记，绝不在回调里关闭/重开流（AAudio 文档禁止）。
unsafe extern "C" fn error_callback(
    _stream: *mut AaudioStream,
    user_data: *mut c_void,
    error: i32,
) {
    if user_data.is_null() {
        return;
    }
    // SAFETY: user_data 指向打开流时 Box::into_raw 的 Arc<Shared>，流关闭后才回收。
    let shared: &Arc<Shared> = unsafe { &*user_data.cast::<Arc<Shared>>() };
    record_stream_error(shared, error);
}

fn record_stream_error(shared: &Shared, error: i32) {
    if matches!(
        error,
        AAUDIO_ERROR_DISCONNECTED
            | AAUDIO_ERROR_UNAVAILABLE
            | AAUDIO_ERROR_NO_SERVICE
            | AAUDIO_ERROR_INVALID_HANDLE
            | AAUDIO_ERROR_INVALID_STATE
            | AAUDIO_ERROR_INTERNAL
    ) {
        shared.needs_recovery.store(true, Ordering::Release);
    }
    let count = shared.stream_errors.fetch_add(1, Ordering::Relaxed) + 1;
    if count <= 8 || count.is_multiple_of(1024) {
        log::error!("aaudio stream error ({count}): code {error}");
    }
}

/// AAudio builder 的 RAII 包装：离开作用域即删除 builder。
struct Builder(*mut AaudioStreamBuilder);

impl Builder {
    fn new() -> Result<Self, AudioError> {
        let mut raw: *mut AaudioStreamBuilder = ptr::null_mut();
        // SAFETY: raw 是栈上可写指针；成功时由 AAudio 分配 builder。
        let result = unsafe { AAudio_createStreamBuilder(&mut raw) };
        if result < 0 || raw.is_null() {
            return Err(AudioError::Device(format!(
                "AAudio_createStreamBuilder failed: code {result}"
            )));
        }
        Ok(Self(raw))
    }
}

impl Drop for Builder {
    fn drop(&mut self) {
        // SAFETY: self.0 由 AAudio_createStreamBuilder 分配，只在这里删除一次。
        unsafe {
            AAudioStreamBuilder_delete(self.0);
        }
    }
}

/// 打开流时从 AAudio getter 读到的静态路由事实。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StreamConfigInfo {
    requested_rate: u32,
    requested_channels: u16,
    rate: u32,
    channels: u16,
    format_f32: bool,
    performance_mode: i32,
    sharing_mode: i32,
    usage: i32,
    device_id: i32,
    frames_per_burst: u32,
    frames_per_data_callback: Option<u32>,
    buffer_capacity_frames: u32,
}

/// 持有一条已打开的 AAudio 流及其回调状态；Drop 时关闭流并回收回调状态。
struct StreamHandle {
    stream: NonNull<AaudioStream>,
    data_state: *mut CallbackState,
    error_state: *mut Arc<Shared>,
}

impl StreamHandle {
    fn ptr(&self) -> *mut AaudioStream {
        self.stream.as_ptr()
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        // SAFETY: 指针来自 AAudioStreamBuilder_openStream 且非空；close 会等回调结束。
        unsafe {
            AAudioStream_close(self.stream.as_ptr());
            // 回调已停止，回收打开前 Box::into_raw 的两块状态。
            drop(Box::from_raw(self.data_state));
            drop(Box::from_raw(self.error_state));
        }
    }
}

pub(super) struct AaudioOutput {
    shared: Arc<Shared>,
    state: Mutex<StreamState>,
    last_recovery: Mutex<Option<Instant>>,
    recovery_failures: AtomicU64,
    next_stream_id: AtomicU64,
    burst_hint: Option<u32>,
}

struct StreamState {
    handle: Option<StreamHandle>,
    config: Option<StreamConfigInfo>,
}

impl AaudioOutput {
    /// 以混音器的精确格式（采样率/声道/f32）打开 AAudio 流并启动。
    ///
    /// `burst_hint` 是系统查询到的硬件帧缓冲长度（真实值）；为 `None` 时不设容量，
    /// 保留 AAudio 默认缓冲策略，不做猜测。
    pub(super) fn open(mixer: Arc<Mixer>, burst_hint: Option<u32>) -> Result<Self, AudioError> {
        let shared = Arc::new(Shared::new(mixer));
        let stream_id = 1;
        shared.active_stream.store(stream_id, Ordering::Release);
        let (handle, config) = open_stream(&shared, stream_id, burst_hint)?;
        let stream_ptr = handle.ptr();
        // 初次打开在歌曲加载路径上，等待并确认真的进入 Started；故障恢复路径不等（见
        // request_start_async）。
        if let Err(error) = start_stream_blocking(stream_ptr) {
            // 启动失败时句柄被释放（关闭流并回收回调状态）。
            drop(handle);
            return Err(error);
        }
        Ok(Self {
            shared,
            state: Mutex::new(StreamState {
                handle: Some(handle),
                config: Some(config),
            }),
            last_recovery: Mutex::new(None),
            recovery_failures: AtomicU64::new(0),
            next_stream_id: AtomicU64::new(2),
            burst_hint,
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
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state
            .config
            .and_then(|config| config.frames_per_data_callback)
            .map(u64::from)
    }

    pub(super) fn recovery_failures(&self) -> u64 {
        self.shared.recovery_failures.load(Ordering::Relaxed)
    }

    pub(super) fn recoveries(&self) -> u64 {
        self.shared.recoveries.load(Ordering::Relaxed)
    }

    pub(super) fn needs_recovery(&self) -> bool {
        self.shared.needs_recovery.load(Ordering::Acquire)
    }

    /// 真实路由摘要（全部字段来自 getter/实测，未知写 `?`）。
    pub(super) fn route_description(&self) -> String {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(config) = state.config else {
            return format!(
                "backend=aaudio stream=closed needs_recovery={} recoveries={} recovery_failures={}",
                self.needs_recovery(),
                self.shared.recoveries.load(Ordering::Relaxed),
                self.recovery_failures()
            );
        };
        let latency_frames = self.latency_frames();
        let latency_ms =
            latency_frames.map(|frames| frames as f64 * 1000.0 / f64::from(config.rate.max(1)));
        format!(
            "backend=aaudio requested_rate={} rate={} channels={} format={} performance={} \
             sharing={} usage={} device_id={} burst={} callback_frames={} capacity={} buffer={} \
             latency_frames={} latency_ms={} low_latency={} xruns={} stream_errors={} \
             recovery_attempts={} recoveries={} recovery_failures={} needs_recovery={}",
            config.requested_rate,
            config.rate,
            config.channels,
            if config.format_f32 { "f32" } else { "other" },
            performance_name(config.performance_mode),
            sharing_name(config.sharing_mode),
            usage_name(config.usage),
            config.device_id,
            config.frames_per_burst,
            config
                .frames_per_data_callback
                .map_or_else(|| "unspecified".to_owned(), |value| value.to_string()),
            config.buffer_capacity_frames,
            match self.shared.buffer_size_frames.load(Ordering::Relaxed) {
                0 => "?".to_owned(),
                size => size.to_string(),
            },
            latency_frames.map_or_else(|| "?".to_owned(), |frames| frames.to_string()),
            latency_ms.map_or_else(|| "?".to_owned(), |ms| format!("{ms:.1}")),
            match self.shared.low_latency() {
                Some(true) => "yes",
                Some(false) => "no",
                None => "unknown",
            },
            self.xruns(),
            self.stream_errors(),
            self.shared.recovery_attempts.load(Ordering::Relaxed),
            self.shared.recoveries.load(Ordering::Relaxed),
            self.recovery_failures(),
            self.needs_recovery(),
        )
    }

    /// 可控断流恢复：需要重建且已过退避间隔时重开并启动新流。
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
        // Clear the request before opening. Any failure callback from the new stream can then
        // set it again; clearing after startup would lose an immediate disconnect notification.
        self.shared.needs_recovery.store(false, Ordering::Release);

        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // 先让旧流失活（残留回调只输出静音）并关闭，再以混音器的精确格式重开。
        let stream_id = self.next_stream_id.fetch_add(1, Ordering::Relaxed);
        self.shared
            .active_stream
            .store(stream_id, Ordering::Release);
        let old = state.handle.take();
        drop(old);
        state.config = None;
        self.shared.anchor.reset_latency();

        let (handle, config) = match open_stream(&self.shared, stream_id, self.burst_hint) {
            Ok(opened) => opened,
            Err(error) => {
                self.shared
                    .low_latency
                    .store(LOW_LATENCY_UNKNOWN, Ordering::Release);
                self.record_recovery_failure();
                return Err(error);
            }
        };
        let stream_ptr = handle.ptr();
        state.handle = Some(handle);
        state.config = Some(config);
        // 恢复路径不等状态变化：requestStart 是异步的，再一次 AAudio 错误回调会重新标记
        // needs_recovery（受退避限制），绝不在这里阻塞调用线程等待。
        if let Err(error) = request_start_async(stream_ptr) {
            drop(state.handle.take());
            state.config = None;
            self.shared
                .low_latency
                .store(LOW_LATENCY_UNKNOWN, Ordering::Release);
            self.record_recovery_failure();
            return Err(error);
        }
        self.shared.recoveries.fetch_add(1, Ordering::Relaxed);
        self.shared.recovery_failures.store(0, Ordering::Relaxed);
        self.recovery_failures.store(0, Ordering::Relaxed);
        Ok(true)
    }

    fn record_recovery_failure(&self) {
        self.shared.needs_recovery.store(true, Ordering::Release);
        self.recovery_failures.fetch_add(1, Ordering::Relaxed);
        self.shared
            .recovery_failures
            .fetch_add(1, Ordering::Relaxed);
    }
}

/// 打开一条与混音器精确匹配的 AAudio 流（尚未启动）：独占优先，失败退回共享。
fn open_stream(
    shared: &Arc<Shared>,
    stream_id: u64,
    burst_hint: Option<u32>,
) -> Result<(StreamHandle, StreamConfigInfo), AudioError> {
    let rate = shared.mixer.rate();
    let channels = shared.mixer.channels();
    let mut last_error = None;
    for sharing in [AAUDIO_SHARING_MODE_EXCLUSIVE, AAUDIO_SHARING_MODE_SHARED] {
        match open_once(shared, stream_id, burst_hint, rate, channels, sharing) {
            Ok(opened) => return Ok(opened),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error
        .unwrap_or_else(|| AudioError::Device("no AAudio configuration was attempted".to_owned())))
}

fn open_once(
    shared: &Arc<Shared>,
    stream_id: u64,
    burst_hint: Option<u32>,
    rate: u32,
    channels: u16,
    sharing: i32,
) -> Result<(StreamHandle, StreamConfigInfo), AudioError> {
    let builder = Builder::new()?;
    let capacity_hint = burst_hint
        .filter(|burst| *burst >= MIN_BURST_HINT)
        .map(|burst| burst.saturating_mul(CAPACITY_BURSTS));
    let data_state = Box::into_raw(Box::new(CallbackState {
        shared: Arc::clone(shared),
        stream_id,
        burst_frames: 0,
        previous_xruns: 0,
    }));
    let error_state = Box::into_raw(Box::new(Arc::clone(shared)));

    // SAFETY: builder 有效；下面设置的都是 AAudio C API 的合法参数。
    unsafe {
        AAudioStreamBuilder_setDirection(builder.0, AAUDIO_DIRECTION_OUTPUT);
        AAudioStreamBuilder_setFormat(builder.0, AAUDIO_FORMAT_PCM_FLOAT);
        AAudioStreamBuilder_setSampleRate(builder.0, i32::try_from(rate).unwrap_or(0));
        AAudioStreamBuilder_setChannelCount(builder.0, i32::from(channels));
        AAudioStreamBuilder_setPerformanceMode(builder.0, AAUDIO_PERFORMANCE_MODE_LOW_LATENCY);
        AAudioStreamBuilder_setSharingMode(builder.0, sharing);
        AAudioStreamBuilder_setUsage(builder.0, AAUDIO_USAGE_GAME);
        AAudioStreamBuilder_setContentType(builder.0, AAUDIO_CONTENT_TYPE_MUSIC);
        if let Some(capacity) = capacity_hint {
            // 容量留出整数个 burst 给运行时调优；不设 frames_per_data_callback，
            // 让 AAudio 按硬件 burst 调度回调（Android 官方低延迟建议）。
            AAudioStreamBuilder_setBufferCapacityInFrames(
                builder.0,
                i32::try_from(capacity).unwrap_or(0),
            );
        }
        AAudioStreamBuilder_setDataCallback(
            builder.0,
            Some(data_callback),
            data_state.cast::<c_void>(),
        );
        AAudioStreamBuilder_setErrorCallback(
            builder.0,
            Some(error_callback),
            error_state.cast::<c_void>(),
        );
    }

    let mut raw: *mut AaudioStream = ptr::null_mut();
    // SAFETY: builder 与其 user_data 指针都有效；成功时返回新流指针。
    let result = unsafe { AAudioStreamBuilder_openStream(builder.0, &mut raw) };
    if result < 0 || raw.is_null() {
        // 流没打开：builder 即将删除，回调状态还没交给流，直接回收。
        // SAFETY: 两块状态都是本函数 Box::into_raw 的唯一所有权。
        unsafe {
            drop(Box::from_raw(data_state));
            drop(Box::from_raw(error_state));
        }
        return Err(AudioError::Device(format!(
            "AAudio openStream failed ({rate} Hz / {channels} ch / sharing={sharing}): code {result}"
        )));
    }
    let Some(stream) = NonNull::new(raw) else {
        // SAFETY: 本函数持有两块状态的唯一所有权，流指针为空无需关闭。
        unsafe {
            drop(Box::from_raw(data_state));
            drop(Box::from_raw(error_state));
        }
        return Err(AudioError::Device(
            "AAudio returned a null stream".to_owned(),
        ));
    };
    // 从这里开始，句柄的 Drop 负责关流并回收回调状态；任何校验失败都靠提前返回触发。
    let handle = StreamHandle {
        stream,
        data_state,
        error_state,
    };

    // SAFETY: handle 持有有效流指针，getter 只读流属性。
    let (info, burst_frames, previous_xruns) =
        unsafe { query_stream_config(handle.stream.as_ptr()) }?;
    // 精确格式请求：读回的采样率/声道/格式必须与混音器一致，否则不能喂错格式的音频。
    if info.rate != rate || info.channels != channels || !info.format_f32 {
        return Err(AudioError::Unsupported(format!(
            "AAudio stream is {} Hz / {} ch / format_f32={}, mixer needs {rate} Hz / {channels} \
             ch / f32",
            info.rate, info.channels, info.format_f32
        )));
    }
    shared.low_latency.store(
        if info.performance_mode == AAUDIO_PERFORMANCE_MODE_LOW_LATENCY {
            LOW_LATENCY_GRANTED
        } else {
            LOW_LATENCY_DENIED
        },
        Ordering::Release,
    );
    shared.anchor.reset_latency();
    shared.buffer_size_frames.store(0, Ordering::Relaxed);

    // SAFETY: 流尚未启动，不会有回调并发访问 CallbackState。
    unsafe {
        (*data_state).burst_frames = burst_frames;
        (*data_state).previous_xruns = previous_xruns;
    }
    // 初始缓冲 2 个 burst（容量按 burst 对齐）；写失败时保留 AAudio 默认大小。
    tune_initial_buffer(handle.ptr(), burst_frames, shared);
    Ok((handle, info))
}

/// 读回流属性；返回配置、硬件 burst 帧数与当前 XRun 计数。
///
/// # Safety
///
/// `stream` 必须指向已打开的有效 AAudio 流。
unsafe fn query_stream_config(
    stream: *mut AaudioStream,
) -> Result<(StreamConfigInfo, i32, i32), AudioError> {
    let rate = AAudioStream_getSampleRate(stream);
    let channels = AAudioStream_getChannelCount(stream);
    let format = AAudioStream_getFormat(stream);
    let format_f32 = format == AAUDIO_FORMAT_PCM_FLOAT;
    if rate <= 0 || channels <= 0 || !format_f32 {
        return Err(AudioError::Unsupported(format!(
            "AAudio stream reported an unusable format: {rate} Hz / {channels} ch / format \
             {format}"
        )));
    }
    let frames_per_burst = AAudioStream_getFramesPerBurst(stream);
    let data_callback = AAudioStream_getFramesPerDataCallback(stream);
    let buffer_capacity = AAudioStream_getBufferCapacityInFrames(stream);
    let info = StreamConfigInfo {
        requested_rate: u32::try_from(rate).unwrap_or(0),
        requested_channels: u16::try_from(channels).unwrap_or(0),
        rate: u32::try_from(rate).unwrap_or(0),
        channels: u16::try_from(channels).unwrap_or(0),
        format_f32,
        performance_mode: AAudioStream_getPerformanceMode(stream),
        sharing_mode: AAudioStream_getSharingMode(stream),
        usage: AAudioStream_getUsage(stream),
        device_id: AAudioStream_getDeviceId(stream),
        frames_per_burst: u32::try_from(frames_per_burst).unwrap_or(0),
        frames_per_data_callback: u32::try_from(data_callback).ok().filter(|value| *value > 0),
        buffer_capacity_frames: u32::try_from(buffer_capacity).unwrap_or(0),
    };
    let previous_xruns = AAudioStream_getXRunCount(stream);
    Ok((info, frames_per_burst, previous_xruns))
}

/// 设置初始缓冲：2 个 burst 起步（不超过容量）；没有 burst 信息则不猜，保留默认。
fn tune_initial_buffer(stream: *mut AaudioStream, burst_frames: i32, shared: &Shared) {
    if burst_frames <= 0 {
        // SAFETY: stream 是有效流指针。
        let current = unsafe { AAudioStream_getBufferSizeInFrames(stream) };
        if current > 0 {
            shared
                .buffer_size_frames
                .store(current as u32, Ordering::Relaxed);
        }
        return;
    }
    // SAFETY: stream 是有效流指针；容量/缓冲 getter/setter 只读写流内部阈值。
    unsafe {
        let capacity = AAudioStream_getBufferCapacityInFrames(stream);
        let desired = burst_frames.saturating_mul(START_BURSTS);
        let target = if capacity > 0 {
            desired.min(capacity)
        } else {
            desired
        };
        if AAudioStream_setBufferSizeInFrames(stream, target) < 0 {
            let current = AAudioStream_getBufferSizeInFrames(stream);
            if current > 0 {
                shared
                    .buffer_size_frames
                    .store(current as u32, Ordering::Relaxed);
            }
            return;
        }
        let actual = AAudioStream_getBufferSizeInFrames(stream);
        if actual > 0 {
            shared
                .buffer_size_frames
                .store(actual as u32, Ordering::Relaxed);
        }
    }
}

/// 初次打开时启动流并等待确认进入 `Started`（仅用于打开/加载路径，不在故障恢复热路径上）。
///
/// `AAudioStream_waitForStateChange` 返回成功只代表「离开了输入状态」，不代表进入了
/// `Started`（也可能停到 `Stopped`/`Closed`/`Disconnected` 等），因此必须检查 `next_state`。
fn start_stream_blocking(stream: *mut AaudioStream) -> Result<(), AudioError> {
    // SAFETY: 调用方保证 stream 指向本输出持有的已打开流，且调用期间不会被关闭。
    let started = unsafe { AAudioStream_requestStart(stream) };
    if started < 0 {
        return Err(AudioError::Device(format!(
            "AAudioStream_requestStart failed: code {started}"
        )));
    }
    let mut next_state: i32 = 0;
    // SAFETY: 同上；等待 Starting 变成其他状态，最多 2 秒。
    let waited = unsafe {
        AAudioStream_waitForStateChange(
            stream,
            AAUDIO_STREAM_STATE_STARTING,
            &mut next_state,
            START_TIMEOUT_NS,
        )
    };
    if waited < 0 {
        return Err(AudioError::Device(format!(
            "AAudio stream did not leave Starting: code {waited}"
        )));
    }
    if next_state != AAUDIO_STREAM_STATE_STARTED {
        return Err(AudioError::Device(format!(
            "AAudio stream entered state {next_state} instead of Started({AAUDIO_STREAM_STATE_STARTED})"
        )));
    }
    Ok(())
}

/// 故障恢复路径启动流：只发异步 `requestStart`，不在控制/模拟线程等状态变化。
///
/// 等待状态变化最长会阻塞 2 秒（`START_TIMEOUT_NS`），而恢复由持有线程（渲染/模拟线程）
/// 触发，不能接受这种阻塞。requestStart 是异步的，流真正开始后的数据回调会发布锚点；
/// 若启动失败，AAudio 的错误回调会重新标记 `needs_recovery`，退避后再次尝试。
fn request_start_async(stream: *mut AaudioStream) -> Result<(), AudioError> {
    // SAFETY: 调用方保证 stream 指向本输出持有的已打开流，且调用期间不会被关闭。
    let started = unsafe { AAudioStream_requestStart(stream) };
    if started < 0 {
        return Err(AudioError::Device(format!(
            "recovered AAudioStream_requestStart failed: code {started}"
        )));
    }
    Ok(())
}

fn performance_name(mode: i32) -> String {
    match mode {
        10 => "none(10)".to_owned(),
        11 => "power_saving(11)".to_owned(),
        AAUDIO_PERFORMANCE_MODE_LOW_LATENCY => "low_latency(12)".to_owned(),
        other => format!("mode_{other}"),
    }
}

fn sharing_name(mode: i32) -> String {
    match mode {
        AAUDIO_SHARING_MODE_EXCLUSIVE => "exclusive(0)".to_owned(),
        AAUDIO_SHARING_MODE_SHARED => "shared(1)".to_owned(),
        other => format!("mode_{other}"),
    }
}

fn usage_name(usage: i32) -> String {
    match usage {
        AAUDIO_USAGE_GAME => "game(14)".to_owned(),
        1 => "media(1)".to_owned(),
        other => format!("usage_{other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_low_latency_is_unknown_until_a_stream_reports_it() {
        let shared = Shared::new(Arc::new(Mixer::new(48_000, 2)));
        assert_eq!(shared.low_latency(), None);
        assert_eq!(shared.latency_frames(), None);
    }
}
