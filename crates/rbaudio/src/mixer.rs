//! 固定格式混音器：控制端写命令，音频回调只做无锁、零分配的混音。
//!
//! 实时回调路径（[`Mixer::render`]）的三条硬约束：
//!
//! 1. **不取锁**：控制端与回调之间只用原子变量、有界无锁实时命令环（[`ring`]）和只读快照
//!    （[`publish`]）通信。控制端自身的状态（格式转换缓存、样本槽表、排程计划）仍在控制端
//!    互斥锁下，但回调完全不碰那把锁，因此控制端卡顿不会再引发回调阻塞或优先级反转。
//! 2. **不分配、不释放**：声部表、待定堆、命令环与位图都在构造时一次分配，回调只操作
//!    固定容量数组；`Arc` 的引用计数增减与堆释放全部留在控制线程，快照靠借用握手回收。
//! 3. **单消费者**：回调独占状态（`CallbackState`）由 `render_claimed` 原子声明保护；违背
//!    约束时不渲染、不触碰该状态，只写静音。
//!
//! # 排程与实时分离
//!
//! 长谱（整曲上万条预排）和现场按键走两条互不挤占的路：
//!
//! - **排程计划**：未开播期间（`set_song` / `stop` 之后到 `play` 之前）提交的排程累积在
//!   控制端，`play` 时一次稳定排序成只读数组（[`Plan`]），随场景快照发布。回调只维护一个
//!   游标，每块把到达本块的条目激活。因此一万条预排既不占队列容量，也不在回调里排序，
//!   更不会让控制端等待。
//! - **实时命令环**：播放中到达的命令（现场击打、长按起停、即时释放）进小容量有界无锁环
//!   （[`REALTIME_CAPACITY`]），回调每块最多消费 [`REALTIME_DRAIN_LIMIT`] 条。环满时控制端
//!   立刻返回并记账（[`Mixer::dropped_commands`]），不等待、不静默丢弃。
//!
//! 语义保持不变：预排长谱（任意提前排程并按帧激活）、64 声部表与「偷走最旧一次性音效」、
//! 键控长按循环与其释放、tempo/nightcore 路径、传输位置与代次（generation）。

use std::cell::UnsafeCell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::nightcore::NightcoreTrack;
use crate::tempo::stretch_interleaved;
use crate::{Pcm, PitchMode, TempoMap};

mod publish;
mod render_state;
mod ring;
#[cfg(test)]
mod tests;

use publish::Published;
use render_state::{RenderState, MASK_WORDS, SAMPLE_SLOTS};
use ring::{Command, CommandRing};

/// 格式转换缓存的条目上限（按源 `Pcm` 指针缓存，换声库时用 `clear_sfx_cache` 清空）。
const MAX_CONVERTED_SFX: usize = 32;
/// 实时命令环容量（2 的幂）。长谱不进这里，所以它只需要装下现场按键的瞬时突发；
/// 这也是回调单个块消费命令数量的上界。
const REALTIME_CAPACITY: usize = 256;

const POSITION_BITS: u32 = 32;
const POSITION_MASK: u64 = (1u64 << POSITION_BITS) - 1;
const GENERATION_MASK: u64 = (1u64 << (63 - POSITION_BITS)) - 1;
const PLAYING_BIT: u64 = 1u64 << 63;

fn generation_bits(generation: u64) -> u64 {
    (generation & GENERATION_MASK) << POSITION_BITS
}

fn transport_playing(state: u64) -> bool {
    state & PLAYING_BIT != 0
}

fn transport_generation(state: u64) -> u64 {
    (state >> POSITION_BITS) & GENERATION_MASK
}

fn transport_position(state: u64) -> u64 {
    state & POSITION_MASK
}

/// The transport snapshot one [`Mixer::render`] block was rendered from.
///
/// Crate-internal: host-side tests live inside this module so `render` (which requires the
/// single-consumer guarantee) is not re-exported through the public API.
pub(crate) struct RenderReport {
    pub generation: u64,
    pub playing: bool,
    pub start_frame: u64,
}

/// 已发布的只读排程计划：控制端一次性排序，回调只追游标。
///
/// 发布是「重建基线」：新计划的 `epoch` 递增，回调看到代次变化就把游标归零。控制端在
/// `play` 之前把整曲排程编译成这个数组，此后播放中不再重建（后续命令走实时命令环）。
pub(crate) struct Plan {
    /// 计划代次，回调据此判断是否要重置游标。
    pub(crate) epoch: u64,
    /// 计划发布时的键控循环代次。回调的当前代次与之不同，说明计划里的循环起步条目
    /// 在发布之后被 `release_all_loops` 作废了。
    pub(crate) loop_epoch: u64,
    /// 按起始帧稳定排序的排程条目。
    pub(crate) cues: Vec<Command>,
}

impl Plan {
    fn empty(epoch: u64, loop_epoch: u64) -> Self {
        Self {
            epoch,
            loop_epoch,
            cues: Vec::new(),
        }
    }
}

/// 回调可见的只读快照：歌曲、nightcore 轨、排程计划与样本槽表一次借出，回调全程只读。
struct Scene {
    song: Option<Arc<Song>>,
    nightcore: Option<Arc<NightcoreTrack>>,
    /// 样本槽表：控制线程构建、回调按槽位号索引。
    samples: Vec<Option<Arc<Vec<f32>>>>,
    /// 预排长谱：回调按帧推进游标。
    plan: Arc<Plan>,
}

impl Scene {
    fn samples(&self, slot: u32) -> Option<&[f32]> {
        self.samples
            .get(slot as usize)
            .and_then(|entry| entry.as_deref())
            .map(Vec::as_slice)
    }
}

/// 回调独占状态。`render_claimed` 声明期间只有持有它的线程能访问内部。
struct CallbackState(UnsafeCell<RenderState>);

// SAFETY: `RenderState` 只在 `Mixer::render` 的独占声明（`render_claimed`）下被访问，
// 控制线程从不读写它，因此跨线程共享该单元不会产生数据竞争。
unsafe impl Sync for CallbackState {}

/// 控制端独占状态（可加锁，回调永不触碰）。
struct Control {
    song: Option<Arc<Song>>,
    nightcore: Option<Arc<NightcoreTrack>>,
    /// 样本槽表：槽位号 -> 转换后的定格式样本。
    slots: Vec<Option<Arc<Vec<f32>>>>,
    cache: ConvertedSfxCache,
    /// 已入队但回调尚未应用完的 `(环位置, 样本槽)`，防止槽位被提前回收。
    queued_refs: VecDeque<(u64, u32)>,
    /// 已发布的排程计划（随场景一起交给回调）。
    plan: Arc<Plan>,
    /// 未开播期间累积的排程；`play` 时一次排序发布。
    staged: Vec<Command>,
    /// 是否处于「未开播」阶段：此期间的排程进 `staged`，播放中的命令走实时环。
    plan_open: bool,
    /// 已发布计划仍然引用的样本槽（这些槽不能被回收）。
    plan_pins: [bool; SAMPLE_SLOTS],
    /// `staged` 里尚未发布的条目引用的样本槽。
    staged_pins: [bool; SAMPLE_SLOTS],
    /// 下一个计划代次。
    plan_epoch: u64,
    /// 样本槽表或歌曲/nightcore 有变化，需要在下次 `flush` 时发布新快照。
    dirty: bool,
}

impl Control {
    fn new() -> Self {
        Self {
            song: None,
            nightcore: None,
            slots: vec![None; SAMPLE_SLOTS],
            cache: ConvertedSfxCache::default(),
            queued_refs: VecDeque::new(),
            plan: Arc::new(Plan::empty(0, 0)),
            staged: Vec::new(),
            plan_open: true,
            plan_pins: [false; SAMPLE_SLOTS],
            staged_pins: [false; SAMPLE_SLOTS],
            plan_epoch: 0,
            dirty: false,
        }
    }

    fn slot_frames(&self, slot: u32, channels: u16) -> u32 {
        let channels = usize::from(channels);
        self.slots
            .get(slot as usize)
            .and_then(|entry| entry.as_ref())
            .map_or(0, |samples| (samples.len() / channels) as u32)
    }
}

type ConvertedSfx = (Arc<Pcm>, u32);

#[derive(Default)]
struct ConvertedSfxCache {
    /// 源 `Pcm` 指针 -> (源 `Pcm`, 样本槽号)。
    entries: HashMap<usize, ConvertedSfx>,
    order: VecDeque<usize>,
}

impl ConvertedSfxCache {
    fn get(&mut self, key: usize, sfx: &Arc<Pcm>) -> Option<u32> {
        let (pcm, slot) = self.entries.get(&key)?;
        if !Arc::ptr_eq(pcm, sfx) {
            return None;
        }
        let slot = *slot;
        self.touch(key);
        Some(slot)
    }

    fn insert(&mut self, key: usize, sfx: Arc<Pcm>, slot: u32) {
        if !self.entries.contains_key(&key) && self.entries.len() >= MAX_CONVERTED_SFX {
            while let Some(oldest) = self.order.pop_front() {
                if self.entries.remove(&oldest).is_some() {
                    break;
                }
            }
        }
        self.entries.insert(key, (sfx, slot));
        self.touch(key);
    }

    fn touch(&mut self, key: usize) {
        if let Some(position) = self.order.iter().position(|&entry| entry == key) {
            self.order.remove(position);
        }
        self.order.push_back(key);
    }

    /// 仍被缓存引用的样本槽（这些槽即使回调已无引用也不能回收）。
    fn slots(&self) -> impl Iterator<Item = u32> + '_ {
        self.entries.values().map(|(_, slot)| *slot)
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

/// Fixed-format mixer shared by the UI thread and the cpal callback.
///
/// The callback borrows a read-only scene snapshot, drains the bounded lock-free command ring
/// and mixes from fixed-format buffers prepared by [`Mixer::set_song`] and [`Mixer::trigger`].
/// It takes no lock, performs no heap allocation and releases no heap memory.
pub struct Mixer {
    pub(crate) rate: u32,
    pub(crate) channels: u16,
    /// Independent song gain applied only to the song sample in the callback.
    song_gain: AtomicU32,
    /// Playing flag, generation and position packed into one atomic so the audio callback
    /// snapshots and commits a block without taking a mutex.
    transport: AtomicU64,
    /// 控制端状态（控制端可加锁；回调不碰）。
    control: Mutex<Control>,
    /// 回调读取的只读快照。
    scene: Published<Scene>,
    /// 控制端 -> 回调的有界无锁实时命令环。
    ring: CommandRing,
    /// 键控循环代次：`release_all_loops` 递增，用来作废已发布计划里的循环条目。
    loop_epoch: AtomicU64,
    /// 回调已处理到的环位置（水位），控制端据此回收样本槽。
    processed: AtomicU64,
    /// 回调中仍被声部引用的样本槽位图。
    in_use: [AtomicU64; MASK_WORDS],
    /// `clear_sfx` 的截断水位与代次。
    clear_cut: AtomicU64,
    clear_epoch: AtomicU64,
    /// 因命令环持续满 / 样本槽耗尽而放弃的命令计数：绝不静默丢弃，可观测。
    dropped_commands: AtomicU64,
    /// 单消费者声明。
    render_claimed: AtomicBool,
    callback: CallbackState,
}

/// 单消费者声明的守卫：离开作用域即释放。
struct RenderClaim<'a> {
    claimed: &'a AtomicBool,
}

impl Drop for RenderClaim<'_> {
    fn drop(&mut self) {
        self.claimed.store(false, Ordering::Release);
    }
}

struct Song {
    samples: SongSamples,
    frames: usize,
    channels: u16,
    lead_frames: u64,
    playback: SongPlayback,
}

#[derive(Clone, Copy)]
enum SongPlayback {
    Direct,
    FollowRate { tempo: TempoMap, lead_s: f64 },
}

enum SongSamples {
    Shared(Arc<Pcm>),
    Converted(Vec<f32>),
}

impl Song {
    fn new_with_tempo(
        pcm: Arc<Pcm>,
        rate: u32,
        channels: u16,
        lead_s: f64,
        tempo: TempoMap,
        pitch: PitchMode,
    ) -> Option<Self> {
        if pcm.rate == 0 || pcm.channels == 0 {
            return None;
        }

        let out_channels = usize::from(channels);
        let (samples, frames) = if pcm.rate == rate && pcm.channels == channels {
            let frames = pcm.samples.len() / out_channels;
            (SongSamples::Shared(pcm), frames)
        } else {
            let converted = convert_pcm(&pcm, rate, channels);
            let frames = converted.len() / out_channels;
            (SongSamples::Converted(converted), frames)
        };

        if tempo.is_identity() {
            return Some(Self {
                samples,
                frames,
                channels,
                lead_frames: seconds_to_frames(lead_s, rate),
                playback: SongPlayback::Direct,
            });
        }

        let lead_s = if lead_s.is_finite() && lead_s > 0.0 {
            lead_s
        } else {
            0.0
        };
        let lead_real_s = tempo.real_time_from(-lead_s, 0.0);

        match pitch {
            PitchMode::Preserve => {
                let source = match &samples {
                    SongSamples::Shared(pcm) => &pcm.samples[..frames * out_channels],
                    SongSamples::Converted(samples) => &samples[..],
                };
                let stretched = stretch_interleaved(source, out_channels, rate, tempo);
                let stretched_frames = stretched.len() / out_channels;
                Some(Self {
                    samples: SongSamples::Converted(stretched),
                    frames: stretched_frames,
                    channels,
                    lead_frames: seconds_to_frames(lead_real_s, rate),
                    playback: SongPlayback::Direct,
                })
            }
            PitchMode::FollowRate => Some(Self {
                samples,
                frames,
                channels,
                lead_frames: seconds_to_frames(lead_real_s, rate),
                playback: SongPlayback::FollowRate { tempo, lead_s },
            }),
        }
    }

    fn start_frame(&self, rate: u32) -> u64 {
        // FollowRate renders by inverting the tempo map rather than by testing lead_frames.
        // At a fractional lead, rounding down can still put that frame before chart zero.
        if let SongPlayback::FollowRate { tempo, lead_s } = self.playback {
            let real_s = self.lead_frames as f64 / f64::from(rate);
            if tempo.chart_at_real_from(-lead_s, real_s) < 0.0 {
                return self.lead_frames.saturating_add(1);
            }
        }
        self.lead_frames
    }

    fn sample(&self, frame: usize, channel: usize) -> f32 {
        let channels = usize::from(self.channels);
        let index = frame * channels + channel;
        match &self.samples {
            SongSamples::Shared(pcm) => pcm.samples[index],
            SongSamples::Converted(samples) => samples[index],
        }
    }
}

fn hermite_sample(song: &Song, src_pos: f64, channel: usize) -> f32 {
    if song.frames == 0 || !src_pos.is_finite() || src_pos < 0.0 {
        return 0.0;
    }
    if src_pos >= song.frames as f64 {
        return 0.0;
    }
    if song.frames == 1 {
        return song.sample(0, channel);
    }
    if src_pos >= (song.frames - 1) as f64 {
        return song.sample(song.frames - 1, channel);
    }

    let index = src_pos.floor() as usize;
    let t = src_pos - index as f64;
    let before = index.saturating_sub(1);
    let next = (index + 1).min(song.frames - 1);
    let after = (index + 2).min(song.frames - 1);
    let p0 = f64::from(song.sample(before, channel));
    let p1 = f64::from(song.sample(index, channel));
    let p2 = f64::from(song.sample(next, channel));
    let p3 = f64::from(song.sample(after, channel));
    let a = -0.5 * p0 + 1.5 * p1 - 1.5 * p2 + 0.5 * p3;
    let b = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
    let c = -0.5 * p0 + 0.5 * p2;
    let value = ((a * t + b) * t + c) * t + p1;
    if value.is_finite() {
        value as f32
    } else {
        0.0
    }
}

impl Mixer {
    /// Create a mixer with a fixed output format.
    ///
    /// # Panics
    ///
    /// Panics if `rate` or `channels` is zero. These are invalid cpal configurations; callers
    /// should reject them before constructing a mixer.
    pub fn new(rate: u32, channels: u16) -> Self {
        assert!(rate > 0, "mixer output rate must be non-zero");
        assert!(channels > 0, "mixer output channels must be non-zero");
        let mixer = Self {
            rate,
            channels,
            song_gain: AtomicU32::new(1.0_f32.to_bits()),
            transport: AtomicU64::new(0),
            control: Mutex::new(Control::new()),
            scene: Published::new(),
            ring: CommandRing::new(REALTIME_CAPACITY),
            loop_epoch: AtomicU64::new(0),
            processed: AtomicU64::new(0),
            in_use: std::array::from_fn(|_| AtomicU64::new(0)),
            clear_cut: AtomicU64::new(0),
            clear_epoch: AtomicU64::new(0),
            dropped_commands: AtomicU64::new(0),
            render_claimed: AtomicBool::new(false),
            callback: CallbackState(UnsafeCell::new(RenderState::new())),
        };
        // 先发布一个空快照，回调首次借用即拿到一致的场景。
        mixer.publish_scene(&Control::new());
        mixer
    }

    fn lock_control(&self) -> MutexGuard<'_, Control> {
        match self.control.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn reset_transport(&self) -> u64 {
        let mut current = self.transport.load(Ordering::Acquire);
        loop {
            let generation = transport_generation(current).wrapping_add(1) & GENERATION_MASK;
            let next = generation_bits(generation);
            match self.transport.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return generation,
                Err(actual) => current = actual,
            }
        }
    }

    /// Install a song that starts after `lead_s` seconds of silence at 1.0x tempo.
    ///
    /// The song is converted to the mixer's rate and channel count now, not in the audio callback.
    /// Installing a song stops playback, resets the position to zero and drops pending effects.
    /// Negative, NaN or infinite lead values are treated as zero.
    pub fn set_song(&self, pcm: Arc<Pcm>, lead_s: f64) {
        self.set_song_with_tempo(pcm, lead_s, TempoMap::identity(), PitchMode::Preserve);
    }

    /// Install a song with a tempo map and a pitch policy.
    ///
    /// Prepares format conversion and pitch-preserving stretching on the calling thread.
    /// `PitchMode::Preserve` stretches the song to the real-time length implied by `tempo` and
    /// plays it 1:1; `PitchMode::FollowRate` resamples the original samples in the callback,
    /// shifting pitch with the playback rate. Negative, NaN or infinite lead values are
    /// treated as zero.
    pub fn set_song_with_tempo(
        &self,
        pcm: Arc<Pcm>,
        lead_s: f64,
        tempo: TempoMap,
        pitch: PitchMode,
    ) {
        let song =
            Song::new_with_tempo(pcm, self.rate, self.channels, lead_s, tempo, pitch).map(Arc::new);
        let mut control = self.lock_control();
        self.reset_transport();
        control.song = song;
        control.dirty = true;
        self.clear_sfx_locked(&mut control);
        self.reap_slots(&mut control);
        self.flush(&mut control);
    }

    /// Install or clear the synthesized Nightcore drum accompaniment track.
    ///
    /// Beats are `(chart_s, voice_code)` pairs aligned with the song's `lead_s` and `tempo`.
    /// Mixed through `song_gain` so Muted silences both song and drum accompaniment together.
    pub fn set_nightcore_beats(&self, beats: &[(f64, u8)], lead_s: f64, tempo: TempoMap) {
        let track = NightcoreTrack::new(beats, self.rate, lead_s, tempo).map(Arc::new);
        let mut control = self.lock_control();
        control.nightcore = track;
        control.dirty = true;
        self.flush(&mut control);
    }

    /// Drop the current song, reset the position and clear pending effects.
    pub fn clear_song(&self) {
        let mut control = self.lock_control();
        self.reset_transport();
        control.song = None;
        control.nightcore = None;
        control.dirty = true;
        self.clear_sfx_locked(&mut control);
        self.reap_slots(&mut control);
        self.flush(&mut control);
    }

    pub fn play(&self) -> u64 {
        // 未开播阶段的排程在这里一次排序发布：回调必须先在场景里看到基线计划，才轮到
        // 播放位置前进，否则第一块会跑在没有计划的场景上而丢音。
        let mut control = self.lock_control();
        if control.plan_open {
            control.plan_open = false;
            if !control.staged.is_empty() {
                self.publish_plan(&mut control);
            }
            self.flush(&mut control);
        }
        drop(control);

        let mut current = self.transport.load(Ordering::Acquire);
        loop {
            let generation = transport_generation(current).wrapping_add(1) & GENERATION_MASK;
            let next = PLAYING_BIT | generation_bits(generation) | transport_position(current);
            match self.transport.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return generation,
                Err(actual) => current = actual,
            }
        }
    }

    pub fn pause(&self) {
        self.transport.fetch_and(!PLAYING_BIT, Ordering::AcqRel);
    }

    /// Stop playback and return to the start of the lead-in.
    pub fn stop(&self) {
        let mut control = self.lock_control();
        self.reset_transport();
        self.clear_sfx_locked(&mut control);
        self.reap_slots(&mut control);
        self.flush(&mut control);
    }

    /// Queue a one-shot effect. It is mixed with the song until its samples run out.
    pub fn trigger(&self, sfx: Arc<Pcm>) {
        self.trigger_gain(sfx, 1.0);
    }

    /// Drop converted SFX buffers, for example after replacing the hit-sound bank.
    pub fn clear_sfx_cache(&self) {
        let mut control = self.lock_control();
        control.cache.clear();
        self.reap_slots(&mut control);
        self.flush(&mut control);
    }

    /// Convert an effect to the mixer format before it is first triggered.
    ///
    /// Call during song loading or sound-bank installation so the first hit does not pay for
    /// resampling on the render thread. Returns false for an empty or invalid PCM buffer.
    pub fn preload_sfx(&self, sfx: Arc<Pcm>) -> bool {
        let mut control = self.lock_control();
        self.reap_slots(&mut control);
        let ready = self.prepare_sfx(&mut control, &sfx).is_some();
        self.flush(&mut control);
        ready
    }

    /// Queue a one-shot effect with a linear gain applied at mix time.
    ///
    /// Negative, NaN or infinite gains are treated as silence. The gain is applied per-sample
    /// in the callback; a gain of zero still consumes a voice slot for simplicity — the effect
    /// is inaudible either way.
    ///
    /// A full table steals the oldest one-shot for the new effect: the voice triggered now is
    /// the one the player is listening for, while the arcade hit samples ring for more than a
    /// second and pile up in dense patterns. Keyed loops are never stolen; when they fill the
    /// whole table the new effect is dropped.
    pub fn trigger_gain(&self, sfx: Arc<Pcm>, gain: f32) {
        let start_frame = self.position_frames();
        let mut control = self.lock_control();
        self.reap_slots(&mut control);
        self.queue_one_shot(&mut control, &sfx, gain, start_frame);
    }

    /// Queue a one-shot at an output-stream frame. If that frame has passed, start at the next
    /// unrendered frame rather than dropping or partially playing the sample.
    pub fn schedule_gain_at(&self, sfx: Arc<Pcm>, gain: f32, start_frame: u64) {
        let mut control = self.lock_control();
        self.reap_slots(&mut control);
        self.queue_one_shot(&mut control, &sfx, gain, start_frame);
    }

    /// Queue a cue after installing the song and before starting the transport. Both the
    /// tempo-adjusted lead and the converted voice length are in actual output frames.
    /// A cue longer than the available lead loses its head, never its aligned tail.
    pub fn schedule_start_cue(
        &self,
        sfx: Arc<Pcm>,
        gain: f32,
        end_at_song_start: bool,
        offset_ms: i32,
    ) {
        let gain = normalize_gain(gain);
        let channels = usize::from(self.channels);
        let mut control = self.lock_control();
        self.reap_slots(&mut control);
        if sfx.rate == 0 || sfx.channels == 0 {
            return;
        }
        let mut samples = convert_pcm(&sfx, self.rate, self.channels);
        if samples.is_empty() {
            return;
        }
        let offset = (f64::from(offset_ms) * f64::from(self.rate) / 1000.0).round() as i64;
        let start = if end_at_song_start {
            let Some(lead) = control
                .song
                .as_ref()
                .map(|song| song.start_frame(self.rate))
            else {
                return;
            };
            let end = lead.saturating_add_signed(offset);
            if end == 0 {
                return;
            }
            let frames = (samples.len() / channels) as u64;
            if frames > end {
                samples = samples[(frames - end) as usize * channels..].to_vec();
            }
            end.saturating_sub(frames)
        } else {
            offset.max(0) as u64
        };
        let frames = (samples.len() / channels) as u32;
        if frames == 0 {
            return;
        }
        let Some(slot) = self.install_sample(&mut control, Arc::new(samples)) else {
            return;
        };
        let start = start.max(self.position_frames());
        self.submit(
            &mut control,
            &Command::one_shot(slot, frames, start, gain),
            Some(slot),
        );
    }

    /// Start a keyed looping effect. Re-keying an active loop is a no-op, so callers may
    /// re-assert the loop every frame without stacking voices. No-op when the slot cap is hit.
    pub fn trigger_loop(&self, key: &str, sfx: Arc<Pcm>, gain: f32) {
        let start_frame = self.position_frames();
        self.schedule_loop_at(key, sfx, gain, start_frame);
    }

    /// Queue a keyed loop at an output-stream frame.
    pub fn schedule_loop_at(&self, key: &str, sfx: Arc<Pcm>, gain: f32, start_frame: u64) {
        let key_id = key_id(key);
        let gain = normalize_gain(gain);
        let mut control = self.lock_control();
        self.reap_slots(&mut control);
        let Some(slot) = self.prepare_sfx(&mut control, &sfx) else {
            return;
        };
        let frames = control.slot_frames(slot, self.channels);
        if frames == 0 {
            return;
        }
        let start_frame = start_frame.max(self.position_frames());
        self.submit(
            &mut control,
            &Command::loop_start(slot, frames, start_frame, gain, key_id),
            Some(slot),
        );
    }

    /// Mark a loop for release: it keeps playing to the end of the current iteration and then
    /// retires, which avoids a hard mid-sample click. Unknown keys are ignored.
    pub fn release_loop(&self, key: &str) {
        self.release_loop_at(key, self.position_frames());
    }

    /// Release a keyed loop at an output-stream frame, preserving its current iteration.
    pub fn release_loop_at(&self, key: &str, frame: u64) {
        let mut control = self.lock_control();
        self.reap_slots(&mut control);
        self.submit(
            &mut control,
            &Command::release_loop(key_id(key), frame),
            None,
        );
    }

    /// Drop every keyed loop at once (session end/restart). One-shots keep ringing.
    pub fn release_all_loops(&self) {
        let mut control = self.lock_control();
        self.reap_slots(&mut control);
        // 已发布的计划里的循环条目靠代次作废；还没发布（未开播）的直接从暂存里剔除。
        self.loop_epoch.fetch_add(1, Ordering::AcqRel);
        control
            .staged
            .retain(|cue| !(cue.is_loop_start() || cue.kind() == ring::KIND_LOOP_RELEASE));
        self.submit(&mut control, &Command::release_all_loops(), None);
    }

    /// Number of output frames consumed since the last reset.
    ///
    /// This includes the lead-in silence. Pausing stops advancement; stopping resets to zero.
    pub fn position_frames(&self) -> u64 {
        transport_position(self.transport.load(Ordering::Acquire))
    }

    /// Output sample rate this mixer renders at.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Output channel count this mixer renders at.
    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// Set the independent song gain. Negative, NaN or infinite gains become zero.
    pub fn set_song_gain(&self, gain: f32) {
        let gain = if gain.is_finite() { gain.max(0.0) } else { 0.0 };
        self.song_gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// Silence or restore the song without affecting sound effects.
    pub fn set_song_muted(&self, muted: bool) {
        self.set_song_gain(if muted { 0.0 } else { 1.0 });
    }

    pub fn song_gain(&self) -> f32 {
        f32::from_bits(self.song_gain.load(Ordering::Relaxed))
    }

    pub fn is_playing(&self) -> bool {
        transport_playing(self.transport.load(Ordering::Acquire))
    }

    /// Fill `out` with interleaved output samples.
    ///
    /// Called by the cpal callback. Paused or stopped mixers write silence. The final trailing
    /// samples (when `out.len` is not a multiple of the channel count) are zeroed.
    ///
    /// # 单消费者约束
    ///
    /// 本方法独占回调内部状态，同一时刻只允许一个线程调用（真实播放里就是 cpal 回调线程）。
    /// 若检测到并发调用，函数不触碰该状态、直接写出静音并在调试构建中断言失败，因此并发
    /// 误用不会造成数据竞争。控制端的 `trigger_*` / `schedule_*` / `set_song*` 等方法可以在
    /// 任意线程并发调用。
    ///
    /// 本方法不取锁、不分配也不释放堆内存。
    pub(crate) fn render(&self, out: &mut [f32]) -> RenderReport {
        let channels = usize::from(self.channels);
        let frames = out.len() / channels;
        let transport = self.transport.load(Ordering::Acquire);
        let playing = transport_playing(transport);
        let generation = transport_generation(transport);
        let start_frame = transport_position(transport);
        let report = RenderReport {
            generation,
            playing,
            start_frame,
        };
        if frames == 0 {
            out.fill(0.0);
            return report;
        }
        if self
            .render_claimed
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            // 违背单消费者约束：先写静音（保持输出缓冲已初始化），再在调试构建中断言。
            out.fill(0.0);
            debug_assert!(false, "Mixer::render 是单消费者接口，不能并发调用");
            return report;
        }
        let _claim = RenderClaim {
            claimed: &self.render_claimed,
        };
        // SAFETY: 上面的原子声明保证本线程独占访问回调状态；控制线程从不访问它。
        let state = unsafe { &mut *self.callback.0.get() };

        // 先消费命令、后借场景：控制端（`submit`）总是「先发布含新样本的场景，再入队命令」，
        // 所以这里读到的命令一定有一份不旧于它自己的场景可借；顺序反过来就会读到旧样本表。
        //
        // 暂停/停止时也消费命令：暂停期间提交的命令会进入待定堆等待恢复。
        self.pump(state, start_frame);
        if !playing {
            out.fill(0.0);
            return report;
        }

        let borrowed = self.scene.borrow();
        let scene = borrowed.get();
        let song = scene.and_then(|scene| scene.song.as_deref());
        let song_gain = f32::from_bits(self.song_gain.load(Ordering::Relaxed));
        for frame in 0..frames {
            let position = start_frame.saturating_add(frame as u64);
            let output_start = frame * channels;
            match song {
                None => out[output_start..output_start + channels].fill(0.0),
                Some(song) => match song.playback {
                    SongPlayback::Direct => {
                        let song_frame = if position < song.lead_frames {
                            None
                        } else {
                            let song_frame = position - song.lead_frames;
                            (song_frame < song.frames as u64).then_some(song_frame as usize)
                        };
                        for channel in 0..channels {
                            let sample =
                                song_frame.map_or(0.0, |frame| song.sample(frame, channel));
                            out[output_start + channel] = sample * song_gain;
                        }
                    }
                    SongPlayback::FollowRate { tempo, lead_s } => {
                        let real_s = position as f64 / f64::from(self.rate);
                        let chart_s = tempo.chart_at_real_from(-lead_s, real_s);
                        let src_pos = chart_s * f64::from(self.rate);
                        if chart_s < 0.0 || src_pos >= song.frames as f64 {
                            out[output_start..output_start + channels].fill(0.0);
                        } else {
                            for channel in 0..channels {
                                out[output_start + channel] =
                                    hermite_sample(song, src_pos, channel) * song_gain;
                            }
                        }
                    }
                },
            }
        }
        if let Some(track) = scene.and_then(|scene| scene.nightcore.as_deref()) {
            track.mix_block(start_frame, frames, channels, song_gain, out);
        }
        let loop_epoch = self.loop_epoch.load(Ordering::Acquire);
        state.mix_sfx(scene, channels, start_frame, frames, out, loop_epoch);

        for sample in out[..frames * channels].iter_mut() {
            *sample = soft_clip(*sample);
        }
        out[frames * channels..].fill(0.0);
        // 先发布位图再发布已处理水位，避免控制端看到「已处理」却看到过期的占用位图。
        state.publish_mask(&self.in_use);
        self.commit_render(transport, start_frame.saturating_add(frames as u64));
        report
    }

    /// 把实时命令环里的命令应用到回调状态。
    ///
    /// 环容量本身（[`REALTIME_CAPACITY`]）就是单块消费条数的上界：控制端灌得再猛，一个
    /// 回调块的额外成本也有上限，加上待定堆最多各处理一整个环。
    fn pump(&self, state: &mut RenderState, block_start: u64) {
        let epoch = self.clear_epoch.load(Ordering::Acquire);
        if epoch != state.epoch {
            state.epoch = epoch;
            state.drop_all_voices();
            let cut = self.clear_cut.load(Ordering::Acquire);
            state.cut = state.cut.max(cut);
            if state.processed < state.cut {
                state.processed = state.cut;
            }
        }
        loop {
            let (position, command) = match state.carry.take() {
                Some(carried) => carried,
                None => match self.ring.pop() {
                    Some(item) => item,
                    None => break,
                },
            };
            if position < state.cut {
                // 被 `clear_sfx` 截断的命令：丢弃（它从未创建声部，也不持有样本槽引用）。
                state.processed = position + 1;
                continue;
            }
            if !state.apply(&command, block_start) {
                // 待定堆已满：把这条命令留在 carry 里，下一块再试（不丢）。
                state.carry = Some((position, command));
                break;
            }
            state.processed = position + 1;
        }
        state.publish_mask(&self.in_use);
        self.processed.store(state.processed, Ordering::Release);
    }

    fn commit_render(&self, expected: u64, end_position: u64) {
        let generation = transport_generation(expected);
        let mut current = self.transport.load(Ordering::Acquire);
        loop {
            if transport_generation(current) != generation {
                return;
            }
            // A concurrent pause preserves the position rendered by this block (the device
            // has already queued it) while keeping the transport paused.
            let next = (current & !POSITION_MASK) | end_position.min(POSITION_MASK);
            match self.transport.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return,
                Err(actual) => current = actual,
            }
        }
    }

    /// 发布快照（仅在控制端状态变化后调用）。旧快照的释放在控制线程完成。
    fn publish_scene(&self, control: &Control) {
        let scene = Scene {
            song: control.song.clone(),
            nightcore: control.nightcore.clone(),
            samples: control.slots.clone(),
            plan: Arc::clone(&control.plan),
        };
        self.scene.publish(Some(Arc::new(scene)));
    }

    /// 把未开播期间累积的排程编译成只读计划：稳定排序后一次发布。
    ///
    /// 只在 `play` 前（或重新开播前）调用一次，因此整曲上万条排程也只排一次序，之后回调
    /// 只追游标，不再排序、不再入队。
    fn publish_plan(&self, control: &mut Control) {
        let mut cues = std::mem::take(&mut control.staged);
        // `sort_by_key` 是稳定排序：同帧条目保持提交顺序。
        cues.sort_by_key(Command::frame);
        let mut pins = [false; SAMPLE_SLOTS];
        for cue in &cues {
            if let Some(pinned) = pins.get_mut(cue.slot() as usize) {
                *pinned = true;
            }
        }
        control.plan_epoch += 1;
        control.plan = Arc::new(Plan {
            epoch: control.plan_epoch,
            loop_epoch: self.loop_epoch.load(Ordering::Acquire),
            cues,
        });
        control.plan_pins = pins;
        control.staged_pins = [false; SAMPLE_SLOTS];
        control.dirty = true;
    }

    fn flush(&self, control: &mut Control) {
        if !control.dirty {
            return;
        }
        control.dirty = false;
        self.publish_scene(control);
    }

    /// 排空已处理到的入队记录，并回收既不在缓存、也无回调引用的样本槽。
    fn reap_slots(&self, control: &mut Control) {
        // 顺便回收上一轮被替换、当时仍在被回调使用的快照（控制端零等待）。
        self.scene.reclaim();
        let processed = self.processed.load(Ordering::Acquire);
        while let Some(&(position, _)) = control.queued_refs.front() {
            if position < processed {
                control.queued_refs.pop_front();
            } else {
                break;
            }
        }
        let mut pinned = [false; SAMPLE_SLOTS];
        for slot in control.cache.slots() {
            if let Some(flag) = pinned.get_mut(slot as usize) {
                *flag = true;
            }
        }
        // 已发布计划里还没执行的条目、以及还没发布的排程条目，都在引用这些槽位。
        for (index, flag) in pinned.iter_mut().enumerate() {
            if control.plan_pins[index] || control.staged_pins[index] {
                *flag = true;
            }
        }
        for &(_, slot) in &control.queued_refs {
            if let Some(flag) = pinned.get_mut(slot as usize) {
                *flag = true;
            }
        }
        let mut in_use = [0u64; MASK_WORDS];
        for (word, atomic) in in_use.iter_mut().zip(self.in_use.iter()) {
            *word = atomic.load(Ordering::Acquire);
        }
        for index in 0..SAMPLE_SLOTS {
            if control.slots[index].is_none() || pinned[index] {
                continue;
            }
            if in_use[index / 64] & (1u64 << (index % 64)) != 0 {
                continue;
            }
            control.slots[index] = None;
            control.dirty = true;
        }
    }

    /// 把一个转换好的样本放进空闲槽位。
    ///
    /// 回收之后仍然没有空槽说明槽位确实被排程、缓存和在播声部同时占满；此时立刻记日志与
    /// 计数并放弃本次音效，控制端不等任何东西（`dropped_commands` 可观测，不静默丢弃）。
    fn install_sample(&self, control: &mut Control, samples: Arc<Vec<f32>>) -> Option<u32> {
        self.reap_slots(control);
        if let Some(index) = control.slots.iter().position(|entry| entry.is_none()) {
            control.slots[index] = Some(samples);
            control.dirty = true;
            return Some(index as u32);
        }
        self.record_dropped("sample slots are all in use");
        None
    }

    /// 记录一次被放弃的命令：计数 + 限频日志，保证不是静默丢弃。
    fn record_dropped(&self, reason: &str) {
        let count = self.dropped_commands.fetch_add(1, Ordering::Relaxed) + 1;
        if count == 1 || count.is_multiple_of(1024) {
            log::warn!("mixer dropped a sound effect ({count} so far): {reason}");
        }
    }

    /// 因实时命令环已满或样本槽耗尽而放弃的音效条数。
    ///
    /// 这是「不静默丢弃」的观测出口：正常播放时恒为 0。出现增长说明音频回调长时间没有
    /// 消费实时命令（断流、设备被挂起），或者同时引用的不同样本超过了槽位上限；
    /// 长谱预排走排程计划，不会让它增长。
    pub fn dropped_commands(&self) -> u64 {
        self.dropped_commands.load(Ordering::Relaxed)
    }

    /// 取样本槽：命中缓存直接返回，否则转换格式并安装到新槽位。
    fn prepare_sfx(&self, control: &mut Control, sfx: &Arc<Pcm>) -> Option<u32> {
        if sfx.rate == 0 || sfx.channels == 0 {
            return None;
        }
        let key = Arc::as_ptr(sfx) as usize;
        if let Some(slot) = control.cache.get(key, sfx) {
            return Some(slot);
        }
        let samples = convert_pcm(sfx, self.rate, self.channels);
        if samples.is_empty() {
            return None;
        }
        let slot = self.install_sample(control, Arc::new(samples))?;
        control.cache.insert(key, Arc::clone(sfx), slot);
        Some(slot)
    }

    fn queue_one_shot(&self, control: &mut Control, sfx: &Arc<Pcm>, gain: f32, start_frame: u64) {
        let Some(slot) = self.prepare_sfx(control, sfx) else {
            return;
        };
        let frames = control.slot_frames(slot, self.channels);
        if frames == 0 {
            return;
        }
        let start_frame = start_frame.max(self.position_frames());
        let gain = normalize_gain(gain);
        self.submit(
            control,
            &Command::one_shot(slot, frames, start_frame, gain),
            Some(slot),
        );
    }

    /// 提交一条音效命令：未开播时进排程计划，播放中进实时命令环。
    ///
    /// 两条路互不挤占——长谱预排只在 `play` 前累积（可能上万条），永远不占实时环；
    /// 现场按键（播放中到达）一律走实时环，不会被预排挡住。`slot` 给出时登记样本槽引用，
    /// 直到回调确认已应用为止。
    fn submit(&self, control: &mut Control, command: &Command, slot: Option<u32>) {
        if control.plan_open {
            if command.is_loop_start()
                && control
                    .staged
                    .iter()
                    .any(|cue| cue.is_loop_start() && cue.key() == command.key())
            {
                // 同一键的循环在计划里已经排过：重按不叠加（与回调侧的去重一致）。
                return;
            }
            control.staged.push(*command);
            if let Some(slot) = slot {
                if let Some(pinned) = control.staged_pins.get_mut(slot as usize) {
                    *pinned = true;
                }
            }
            return;
        }
        // 先发布快照再入队命令：回调先读命令、再借快照，顺序反过来就会读到旧样本表。
        self.flush(control);
        match self.ring.try_push(command) {
            Some(position) => {
                if let Some(slot) = slot {
                    control.queued_refs.push_back((position, slot));
                }
            }
            None => self.record_dropped("realtime command ring is full"),
        }
    }

    /// 清空所有排程与在播音效：排程计划整份作废，实时环用截断水位 + 代次通知回调。
    fn clear_sfx_locked(&self, control: &mut Control) {
        control.staged.clear();
        control.staged_pins = [false; SAMPLE_SLOTS];
        control.plan_pins = [false; SAMPLE_SLOTS];
        control.plan_epoch += 1;
        control.plan = Arc::new(Plan::empty(
            control.plan_epoch,
            self.loop_epoch.load(Ordering::Acquire),
        ));
        control.plan_open = true;
        control.dirty = true;
        let cut = self.ring.next_position();
        self.clear_cut.store(cut, Ordering::Release);
        self.clear_epoch.fetch_add(1, Ordering::AcqRel);
        control.queued_refs.retain(|&(position, _)| position >= cut);
    }
}

fn normalize_gain(gain: f32) -> f32 {
    if gain.is_finite() {
        gain.max(0.0)
    } else {
        0.0
    }
}

/// 把循环键字符串折叠成 64 位数值键：回调里只比较数值，不做字符串分配。
///
/// FNV-1a 64 位加 splitmix64 终结混合；循环键在同一时刻只有个位数在用，碰撞概率可忽略，
/// 且 0 保留给「一次性音效」，因此结果强制非 0。
fn key_id(key: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut mixed = hash;
    mixed ^= mixed >> 30;
    mixed = mixed.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed ^= mixed >> 27;
    mixed = mixed.wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^= mixed >> 31;
    if mixed == 0 {
        1
    } else {
        mixed
    }
}

fn seconds_to_frames(seconds: f64, rate: u32) -> u64 {
    if !seconds.is_finite() || seconds <= 0.0 {
        0
    } else {
        (seconds * f64::from(rate)).round() as u64
    }
}

fn soft_clip(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.tanh()
    } else {
        0.0
    }
}

/// Convert `pcm` to the mixer format with linear interpolation and deterministic channel folding.
///
/// Channel rules (local, not arcade-verified):
/// - mono output averages all input channels;
/// - mono input is duplicated to every output channel;
/// - wider/the same output copies source channels modulo the source count;
/// - narrower multi-channel output averages source channels that share an output index.
fn convert_pcm(pcm: &Pcm, out_rate: u32, out_channels: u16) -> Vec<f32> {
    let in_channels = usize::from(pcm.channels);
    let in_frames = pcm.samples.len() / in_channels;
    if in_frames == 0 {
        return Vec::new();
    }

    let out_channels = usize::from(out_channels);
    let out_frames = if pcm.rate == out_rate {
        in_frames
    } else {
        ((in_frames as f64) * f64::from(out_rate) / f64::from(pcm.rate)).round() as usize
    };
    if pcm.rate == out_rate && in_channels == out_channels {
        return pcm.samples[..in_frames * in_channels].to_vec();
    }
    let mut out = Vec::with_capacity(out_frames.saturating_mul(out_channels));

    for frame in 0..out_frames {
        let source_position = if pcm.rate == out_rate {
            frame as f64
        } else {
            frame as f64 * f64::from(pcm.rate) / f64::from(out_rate)
        };
        let source0 = (source_position.floor() as usize).min(in_frames - 1);
        let source1 = (source0 + 1).min(in_frames - 1);
        let fraction = (source_position - source0 as f64) as f32;

        for channel in 0..out_channels {
            let first = channel_sample(pcm, in_channels, source0, channel, out_channels);
            let second = channel_sample(pcm, in_channels, source1, channel, out_channels);
            out.push(first + (second - first) * fraction);
        }
    }

    out
}

fn channel_sample(
    pcm: &Pcm,
    in_channels: usize,
    frame: usize,
    out_channel: usize,
    out_channels: usize,
) -> f32 {
    if out_channels == 1 && in_channels > 1 {
        let base = frame * in_channels;
        let sum: f32 = pcm.samples[base..base + in_channels].iter().sum();
        return sum / in_channels as f32;
    }
    if in_channels == 1 {
        return pcm.samples[frame];
    }
    if out_channels >= in_channels {
        return pcm.samples[frame * in_channels + out_channel % in_channels];
    }

    let base = frame * in_channels;
    let mut sum = 0.0;
    let mut count = 0;
    let mut source = out_channel;
    while source < in_channels {
        sum += pcm.samples[base + source];
        count += 1;
        source += out_channels;
    }
    sum / count as f32
}
