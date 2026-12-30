//! 真实音频输出层：解码歌曲 -> 混音器 -> 设备输出，并向时钟提供 DAC 锚点。
//!
//! 输出格式首选系统原生采样率（经 `AudioManager` 真实查询，缺省 48 kHz）与歌曲声道数，
//! 不支持时依次退回同采样率立体声、歌曲原格式与歌曲原格式立体声。歌曲与音效的采样率/声道
//! 换算由混音器在回调外一次性完成（`Arc<Mixer>::render` 的既有契约），保持 mod/offset 预排程
//! 与 source rate 换算不变。Android 主路径在 `rbaudio::Output` 内直接配置 AAudio 原生流
//! （LowLatency + Game + 独占回退共享 + burst 对齐动态缓冲，可查询真实路由），cpal 仅兜底。
//!
//! 打击音通路「低延迟内混优先」：默认与未知观测都走混音器直出（含 >1 高增益）；只有设备明确
//! 拒绝低延迟或实测深缓冲（[`crate::sfx_bank::choose_hit_route`]）才排队给 SoundPool 备路，
//! 备路不可用时立刻回退内混，绝不阻断内混启动或丢音。输出断流由 [`Output::recover`] 在指数
//! 退避后重建流，继续从混音器当前位置渲染并保留 transport 代次。

use std::cell::Cell;
use std::sync::Arc;

use log::{info, warn};
use rbaudio::{AudioError, Mixer, Output, Pcm, PitchMode, StreamAnchor};
use rbtime::{Anchor, MonotonicNs, TempoMap};

use crate::session::AudioSink;

pub use crate::sfx_bank::SfxBank;
use crate::sfx_bank::{choose_hit_route, HitRoute, RouteObservation, Sample};

mod device;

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
    /// 当前打击音通路；初始内混，随后按真实路由观测切换。
    hit_route: Cell<HitRoute>,
}

impl Sink {
    /// Decoded song plus lead-in; opens the default output device.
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
    /// output device at the device native rate (48 kHz default) and the song's channel count.
    pub fn new_with_tempo(
        pcm: Arc<Pcm>,
        lead_s: f64,
        sfx_bank: Arc<SfxBank>,
        tempo: TempoMap,
        pitch: PitchMode,
        muted: bool,
    ) -> Result<Sink, AudioError> {
        let info = device::query();
        info!(
            "audio device query: native_rate={:?} frames_per_buffer={:?} outputs={:?}",
            info.native_rate, info.frames_per_buffer, info.output_devices
        );
        let native_rate = info.preferred_rate();
        let mut last_error = None;
        for (rate, channels) in format_candidates(native_rate, pcm.rate, pcm.channels) {
            let mixer = Arc::new(Mixer::new(rate, channels));
            match Output::open_with_burst_hint(Arc::clone(&mixer), info.frames_per_buffer) {
                Ok(output) => {
                    // 音库预换算在回调外完成；备用音库（SoundPool）问题不影响这里。
                    preload_bank(&mixer, &sfx_bank);
                    mixer.set_song_muted(muted);
                    info!(
                        "audio output open ({} Hz / {} ch mixer): {}",
                        rate,
                        channels,
                        output.route_description()
                    );
                    return Ok(Sink {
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
                        hit_route: Cell::new(HitRoute::InMix),
                    });
                }
                Err(error) => {
                    warn!(
                        "audio output {} Hz / {channels} ch unavailable: {error}",
                        rate
                    );
                    last_error = Some(error);
                }
            }
        }
        Err(last_error.unwrap_or_else(|| {
            AudioError::Device("no output configuration could be opened".to_owned())
        }))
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

    /// 可控断流恢复：只有输出确实报过设备丢失/流失效才尝试，退避间隔由输出层控制。
    fn maintain_output(&self) {
        if !self.output.needs_recovery() {
            return;
        }
        match self.output.recover() {
            Ok(true) => info!(
                "audio output rebuilt after stream loss: {}",
                self.output.route_description()
            ),
            Ok(false) => {}
            Err(error) => warn!("audio output recovery failed: {error}"),
        }
    }

    /// 当前打击音通路（低延迟内混优先；按真实路由观测更新）。
    pub fn hit_route(&self) -> HitRoute {
        let observation = RouteObservation {
            low_latency: self.output.low_latency(),
            latency_ms: self
                .output
                .latency_frames()
                .map(|frames| frames as f64 * 1000.0 / f64::from(self.mixer.rate().max(1))),
        };
        let previous = self.hit_route.get();
        let next = choose_hit_route(previous, observation);
        if next != previous {
            info!(
                "hit sfx route -> {next:?}: {}",
                self.output.route_description()
            );
        }
        self.hit_route.set(next);
        next
    }

    /// 真实输出路由摘要，供日志与诊断查询。
    pub fn route_description(&self) -> String {
        self.output.route_description()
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
        // 静音配置存在：不回退到其他音色，仍报告声音库持有该键。
        if gain <= 0.0 {
            return true;
        }
        // 低延迟内混优先：只有设备明确拒绝低延迟或实测深缓冲、且增益不超过 SoundPool 的
        // 音量上限 1.0 时才排队给 SoundPool 备路；高增益（>1）保留在内混以原值生效。
        // 备路未注册或队列不可用时立即在当前线程走内混，不排队等备路线程，也不丢音。
        let sound_pool_route =
            gain <= 1.0 && !matches!(key, "fc" | "exc") && self.hit_route() == HitRoute::SoundPool;
        if sound_pool_route {
            let fallback = Some((Arc::clone(&self.mixer), Arc::clone(&sample.pcm)));
            if crate::jni_bridge::queue_hit_via_pool(key, gain, fallback) {
                return true;
            }
        }
        self.mixer.trigger_gain(sample.pcm, gain);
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
        self.maintain_output();
        self.generation.set(self.mixer.play());
        // 名义锚点的 audio_frames 必须与混音器实际的 song_frames（写头位置）一致；
        // prepare 之后通常为 0，但以混音器真实位置为准，不假设。
        self.nominal_anchor(now_ns, self.mixer.position_frames())
    }

    fn latest_anchor(&self) -> Option<Anchor> {
        self.maintain_output();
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
        self.maintain_output();
        self.generation.set(self.mixer.play());
        self.nominal_anchor(now_ns, self.mixer.position_frames())
    }

    fn stop(&mut self) {
        self.mixer.stop();
    }
}

/// 输出格式候选顺序：真实原生采样率 + 歌曲声道数优先，随后退回立体声与歌曲原格式。
fn format_candidates(native_rate: u32, source_rate: u32, source_channels: u16) -> Vec<(u32, u16)> {
    let mut attempts = Vec::with_capacity(4);
    let mut push = |rate: u32, channels: u16| {
        if rate > 0 && channels > 0 && !attempts.contains(&(rate, channels)) {
            attempts.push((rate, channels));
        }
    };
    push(native_rate, source_channels);
    push(native_rate, 2);
    push(source_rate, source_channels);
    push(source_rate, 2);
    attempts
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
