//! 模拟通道：独占一个 `Session`，消费触摸与传输控制，把最新快照写进快照信箱。
//!
//! 这个模块是便携的（不依赖 Android）：Android 侧由 `shell/sim_thread.rs` 用 `ALooper` 驱动
//! 它，主机测试直接驱动同一套代码，验证「渲染停摆 200 ms 期间模拟与触摸照常推进」。
//!
//! 分工：本通道只负责时钟、判定、发声与状态；渲染、皮肤/投影上传与 GPU 全在 `rb-render`。
//! 两端之间只有快照信箱（[`crate::snapshots`]）和 `nativeState` 用的低频 JSON，没有共享锁，
//! 渲染端也从不等待模拟端。

use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use log::{error, info};
use rbaudio::{Pcm, PitchMode};
use rbtime::{MonotonicNs, TempoMap};
use rbviewer_core::hud::HudFrame;
use rbviewer_core::layout::PlayfieldPerspective;
use rbviewer_core::playback::{CollectionDisplay, BUILTIN_READY_FRAMES};
use rbviewer_core::replay::InputTrace;
use rbviewer_core::Scene;

use crate::input::RawTouch;
use crate::session::{
    AudioSink, AutoPlay, OpponentVisibility, Phase, Session, SessionSetup, SfxConfig,
};
use crate::skin::hud::Motion;
use crate::skin::AnimationSource;
use crate::snapshots::{Publisher, RenderFeedback, ResultView, SessionView, SimSnapshot};
use crate::song::LoadedSong;

/// 逻辑步边界的唤醒时长下限，避免时钟回退或浮点误差导致空转；与 `ALooper` 的毫秒粒度一致。
const MIN_WAIT: Duration = Duration::from_millis(1);
/// 逻辑步边界的唤醒时长上限：一次 60 Hz 步长。
const MAX_WAIT: Duration = Duration::from_millis(17);
/// 结算时间线按 60 Hz 走，`Ended` 期间用它定期唤醒。
const RESULT_STEP: Duration = Duration::from_micros(16_667);
/// 显示采样唤醒相对显示端读快照时刻的提前量。
///
/// 模拟端要在显示端取走快照之前产出一份采样在该时刻的场景，所以提前这么多醒一次：覆盖
/// `ALooper` 超时的毫秒向上取整、线程唤醒延迟与一次场景提取的时间，又远小于一个逻辑步
/// （16.7 ms）。提前量只影响「什么时候算」，采样时刻本身仍然是显示端的 VSync 时刻。
const DISPLAY_LEAD: Duration = Duration::from_micros(3_000);
/// 显示采样请求的保鲜期：超过这个时长的请求视为过期（显示端停摆或 surface 已释放）。
const DISPLAY_STALE: Duration = Duration::from_millis(20);
/// 场景采样分数的量化刻度（千分之一逻辑步）。显示端每帧换一个采样时刻才会触发一次新的
/// 场景生产；量化后同一时刻的重复唤醒（触摸、控制命令）不会多产一份。
const FRACTION_SCALE: f32 = 1000.0;

/// `nativeState` 读取的最新低频状态 JSON：模拟线程写，JNI 线程读。
pub type StateCell = Arc<Mutex<String>>;

/// 音频 sink 工厂：Android 上是 `crate::audio::sink_for_with_tempo` 的真实 AAudio 输出，
/// 主机测试是 `SilentSink`。
///
/// 参数依次是歌曲 PCM、前导时长（秒）、节奏映射、音高策略与静音标记。
pub type SinkFactory =
    Box<dyn FnMut(Option<Arc<Pcm>>, f64, TempoMap, PitchMode, bool) -> Box<dyn AudioSink>>;

/// 装载请求（JNI `nativeLoadSong` 的原样参数）。
pub struct LoadSong {
    /// Number handed out by `next_session_serial`; every HUD snapshot written after this
    /// command carries it, so the UI can tell the snapshots of this load from the previous one.
    pub serial: u64,
    pub record_path: std::path::PathBuf,
    pub other_record: Option<std::path::PathBuf>,
    pub collection_enabled: bool,
    pub loaded: LoadedSong,
    pub player_side: u8,
    pub hi_speed: f32,
    /// Gauge rule of the play request (`+0x434`); a play option, never the difficulty.
    pub gauge_mode: rbsim::GaugeMode,
    /// Single-play rival note opacity (0, 40, 70 or 100); dual play always shows both halves.
    pub opponent_opacity_percent: u8,
    /// AutoPlay: the engine judges both halves perfectly; no records are persisted.
    pub autoplay: bool,
    /// Judgement rectangle scale in percent (50..=150), a load-time play option.
    pub judge_area_percent: u16,
    /// Initial user audio offset in milliseconds (clamped in the session setup).
    pub audio_offset_ms: i32,
    pub vertical_fall: bool,
    pub infinite_just_reflec: bool,
    pub opponent_level: u8,
    pub opponent_just_reflec: bool,
    /// Play mods of this load (rate, mute, unranked toggles, failure rules).
    pub mods: rbsim::Mods,
    /// Saved input trace to reproduce read-only; settings are already taken from the trace.
    pub replay_trace: Option<InputTrace>,
    pub pcm: Option<Arc<Pcm>>,
}

/// 一次装载下达给模拟通道的全部输入：JNI 的装载参数，加上下达当时的全局设置快照。
pub struct SimLoad {
    pub load: Box<LoadSong>,
    /// 下达时的判定音音量。
    pub sfx_config: SfxConfig,
    /// 下达时对手半场是否发声。
    pub rival_sfx_enabled: bool,
    /// 下达时的轨道投影设置。
    pub perspective: PlayfieldPerspective,
    /// 下达时的动画包：决定 READY 帧数与 HUD 震屏曲线。
    pub animations: Option<Arc<AnimationSource>>,
}

/// 模拟线程要处理的控制命令。触摸不走这里（见 `shell::send` 的独立触摸通道）。
pub enum SimCommand {
    LoadSession(Box<SimLoad>),
    Play,
    Pause,
    Resume,
    Stop,
    /// 用户音频偏移（毫秒），实时生效。
    SetAudioOffsetMs(i32),
    SetSfxConfig(SfxConfig),
    SetRivalSfx(bool),
    /// 轨道投影设置：触摸反投影要跟着变，所以必须送进会话。
    SetPerspective(PlayfieldPerspective),
    /// 动画包更换：READY 帧数与 HUD 震屏曲线随之变化。
    SetAnimations(Arc<AnimationSource>),
    SkipResultEntrance,
    /// 会话侧调试快照；由 `shell::debug_json` 与渲染端诊断拼成完整 dump。
    DebugSession(SyncSender<String>),
    /// 结算报告（含输入轨迹），只有 `serial` 仍是当前装载时才回答。
    RunReport(u64, u64, SyncSender<String>),
}

/// 上次发布快照时的状态标记：本步有没有新内容全看它。
///
/// `step` 是传输步（`HudFrame::words()[46]` = `stage_tick`，每个 60 Hz 逻辑步加一；前导期
/// `playback.frame()` 被钳在起始帧上不动、`logic_frame()` 也停在首帧前，只有它在推进），所以
/// 「有没有跨过一步」只能看它。判定与发布都用同一个值，触摸在步内只改计数不改它，因此步内的
/// 触摸唤醒不会触发一次场景生产。
///
/// `sample_milli` 是这一份场景在逻辑步内的采样位置（千分之一逻辑步）；`None` 表示显示端
/// 没有要求采样时刻，按逻辑步边界采样。它让同一个逻辑步内的高刷显示每帧都拿到新的亚步坐标。
#[derive(Clone, Copy, PartialEq, Eq)]
struct Published {
    step: i32,
    phase: Phase,
    result: Option<ResultView>,
    sample_milli: Option<i16>,
}

/// 模拟通道：独占 `Session`，按需产出场景。
pub struct SimChannel {
    snapshots: Publisher<SimSnapshot>,
    state: StateCell,
    feedback: Arc<RenderFeedback>,
    make_sink: SinkFactory,
    session: Option<Session>,
    serial: u64,
    motion: Motion,
    sfx_config: SfxConfig,
    rival_sfx_enabled: bool,
    perspective: PlayfieldPerspective,
    /// 最近一次 `set_surface` 的尺寸：换局后新 `Session` 也要拿到它（尺寸没变也要重设）。
    surface: Option<(u32, u32)>,
    /// 已发布出去的标记；`None` 表示下一次 tick 必须发布。
    published: Option<Published>,
    /// 状态 JSON 需要重建。
    state_dirty: bool,
    /// 上次重建状态 JSON 时读到的渲染端回传。
    seen_feedback: ([bool; 4], usize),
}

impl SimChannel {
    pub fn new(
        snapshots: Publisher<SimSnapshot>,
        state: StateCell,
        feedback: Arc<RenderFeedback>,
        make_sink: SinkFactory,
    ) -> Self {
        Self {
            snapshots,
            state,
            feedback,
            make_sink,
            session: None,
            serial: 0,
            motion: Motion::new(None),
            sfx_config: SfxConfig::default(),
            rival_sfx_enabled: true,
            perspective: PlayfieldPerspective::default(),
            surface: None,
            published: None,
            state_dirty: true,
            seen_feedback: ([false; 4], 0),
        }
    }

    /// 处理一条控制命令。`now_ns` 是 `CLOCK_MONOTONIC` 纳秒。
    pub fn command(&mut self, command: SimCommand, now_ns: MonotonicNs) {
        match command {
            SimCommand::LoadSession(load) => self.load(*load),
            SimCommand::Play => {
                if let Some(active) = self.session.as_mut() {
                    if let Err(error) = active.play(now_ns) {
                        error!("play request failed: {error}");
                    }
                }
                info!("play requested: session {}", self.serial);
                self.state_dirty = true;
            }
            SimCommand::Pause => {
                if let Some(active) = self.session.as_mut() {
                    active.pause();
                }
                self.state_dirty = true;
            }
            SimCommand::Resume => {
                if let Some(active) = self.session.as_mut() {
                    active.resume(now_ns);
                }
                self.state_dirty = true;
            }
            SimCommand::Stop => {
                if let Some(active) = self.session.as_mut() {
                    if let Err(error) = active.stop() {
                        error!("stop request failed: {error}");
                    }
                }
                self.state_dirty = true;
            }
            SimCommand::SetAudioOffsetMs(ms) => {
                if let Some(active) = self.session.as_mut() {
                    active.set_user_offset_ms(ms);
                }
                self.state_dirty = true;
            }
            SimCommand::SetSfxConfig(config) => {
                self.sfx_config = config;
                if let Some(active) = self.session.as_mut() {
                    active.set_sfx_config(config);
                }
            }
            SimCommand::SetRivalSfx(enabled) => {
                self.rival_sfx_enabled = enabled;
                if let Some(active) = self.session.as_mut() {
                    active.set_rival_sfx_enabled(enabled);
                }
            }
            SimCommand::SetPerspective(perspective) => {
                self.perspective = perspective;
                if let Some(active) = self.session.as_mut() {
                    active.set_perspective(perspective);
                }
            }
            SimCommand::SetAnimations(asset) => {
                self.motion = Motion::new(Some(&asset));
            }
            SimCommand::SkipResultEntrance => {
                if let Some(active) = self.session.as_mut() {
                    active.skip_result_entrance(now_ns);
                }
                self.state_dirty = true;
            }
            SimCommand::DebugSession(reply) => {
                if reply.send(self.debug_session_json()).is_err() {
                    log::warn!(target: "rbtelemetry", "debug snapshot receiver was dropped");
                }
            }
            SimCommand::RunReport(serial, started_ns, reply) => {
                let answer = self
                    .run_report(serial, started_ns)
                    .unwrap_or_else(|error| serde_json::json!({ "error": error }).to_string());
                if reply.send(answer).is_err() {
                    log::warn!(target: "rbtelemetry", "result reader disconnected");
                }
            }
        }
    }

    /// 排队一次触摸。`ACTION_DOWN` 在场地外、非 `Playing` 或回放会话都会被会话自己忽略。
    pub fn push_touch(&mut self, raw: RawTouch) {
        if let Some(active) = self.session.as_mut() {
            active.push_touch(raw);
        }
    }

    /// 表面尺寸（触摸反投影用）。渲染端在 surface 创建/尺寸变化时更新。
    ///
    /// 尺寸记在通道上：换局时新的 `Session` 一创建就重新套用它，即使尺寸与上一局相同
    /// （渲染端只在尺寸变化时上报，靠它自己比较会漏掉换局后的那一次）。
    pub fn set_surface(&mut self, width: u32, height: u32) {
        self.surface = Some((width, height));
        if let Some(active) = self.session.as_mut() {
            active.set_surface(width, height);
        }
    }

    /// 推进模拟并按需发布最新快照，返回本轮的 HUD 帧。
    ///
    /// 场景只在「渲染端已经取走上一份快照」且「本步状态确实变化」时产出：渲染停摆期间一步
    /// 都不生产，触点与时钟照常推进，但每一步都把当前逻辑步记在信箱上（[`Publisher::note_step`]），
    /// 读端据此认出过期快照并要一份新的。相位/装载切换是紧急的，即使渲染端没取走也要立刻可见。
    /// 读端丢弃过期快照后留下的补发请求（[`Publisher::take_refresh_request`]）同样立刻兑现。
    pub fn tick(&mut self, now_ns: MonotonicNs, bigbang_shake: bool) -> Option<HudFrame> {
        let serial = self.serial;
        let entrance_frames = self.feedback.entrance_frames();
        let seen = (self.feedback.available(), entrance_frames);
        let published = self.published;
        let mailbox_free = !self.snapshots.pending();
        let refresh = self.snapshots.take_refresh_request();
        // 显示端要求的采样时刻在借用会话之前读出来：这一 tick 要不要按它取样只取决于信箱
        // 里的设置，跟会话状态无关。
        let display_target = self.display_target(now_ns);

        let session = self.session.as_mut()?;
        let previous_phase = session.phase();
        if previous_phase == Phase::Playing {
            if let Err(error) = session.advance(now_ns) {
                error!("frame advance failed: {error}");
            }
        }
        let hud = self.motion.apply(session.hud_frame(serial), bigbang_shake);
        let phase = session.phase();
        // 谱面自己在 `advance` 里走到结束（时间耗尽或 HARD 里程表归零）时没有命令进来，
        // 状态 JSON 只能靠这里标记重建；否则 Kotlin 那边还停在 playing，结算界面不会出现。
        if phase != previous_phase {
            self.state_dirty = true;
        }
        let mark = Published {
            step: hud.words()[46],
            phase,
            result: session
                .result_animation(now_ns)
                .map(|(rank, tick)| ResultView {
                    tick,
                    rank,
                    opponent_rank: session.opponent_result_rank(),
                    clear: session.result_is_clear(),
                    entrance_tick: session.result_entrance_tick(tick, entrance_frames),
                }),
            sample_milli: display_target
                .and_then(|target| session.display_step_fraction(target, now_ns))
                .map(|fraction| (fraction * FRACTION_SCALE).round() as i16),
        };
        // 不管这一步产不产场景，信箱都要知道当前逻辑帧，读端才能识别过期快照。
        self.snapshots.note_serial(serial);
        self.snapshots.note_step(mark.step);
        // 相位或装载切换必须立刻可见；其余情况等渲染端取走上一份再产出。
        let urgent = published.is_none_or(|last| last.phase != phase);
        // 显示端唤醒只为重排超时。过早发布会占住信箱，挡住更接近目标的那一帧。
        let sample_due = phase != Phase::Playing
            || display_target
                .is_none_or(|target| target <= now_ns.saturating_add(DISPLAY_LEAD.as_nanos()));
        if urgent || (mailbox_free && (refresh || (sample_due && published != Some(mark)))) {
            // 上一次产出的场景由读端归还在这里，复用它的 Vec 容量，不重新分配。
            let spare = self.snapshots.take_spare();
            let fraction = mark
                .sample_milli
                .map(|milli| f32::from(milli) / FRACTION_SCALE);
            let snapshot = SimSnapshot {
                serial,
                step: mark.step,
                phase,
                scene: Some(produce_scene(session, spare, fraction)),
                hud: Some(hud),
                view: SessionView {
                    serial,
                    player_side: session.player_side(),
                    shows_opponent: session.shows_opponent(),
                    rings: rings_for(session.difficulty()),
                },
                result: mark.result,
            };
            self.snapshots.publish(snapshot);
            self.published = Some(mark);
        }
        // 状态变化立即发布；游玩期不再定时序列化，Kotlin 的游玩指标走 HUD 帧通道。
        if self.state_dirty || self.seen_feedback != seen {
            self.state_dirty = false;
            self.seen_feedback = seen;
            rebuild_state(session, &self.state, serial, seen);
        }
        Some(hud)
    }

    /// 到下一个该醒来的时刻还要等多久；`None` 表示没有定时任务，只等触摸与控制命令。
    ///
    /// 逻辑步边界唤醒把触摸判定与发声从 VSync 相位里解绑：`rb-sim` 恰好在下一个 1/60 s
    /// 边界醒来，而不是等到下一次显示刷新。边界由会话自己算（`Session::next_step_wait`），
    /// 这里只把两端钳住：太短会空转，太长会拖慢判定。
    ///
    /// 显示端登记了采样时刻时，还要在它之前的 [`DISPLAY_LEAD`] 醒一次（[`Self::display_wake`]），
    /// 提前产出采样在该时刻的亚步场景；两者取更近的那个。
    pub fn next_wait(&self, now_ns: MonotonicNs) -> Option<Duration> {
        let session = self.session.as_ref()?;
        match session.phase() {
            Phase::Playing => {
                let step = session.next_step_wait(now_ns).clamp(MIN_WAIT, MAX_WAIT);
                Some(match self.display_wake(now_ns) {
                    Some(display) => step.min(display),
                    None => step,
                })
            }
            Phase::Ended if session.result_animation(now_ns).is_some() => Some(RESULT_STEP),
            _ => None,
        }
    }

    /// 显示采样唤醒：显示端下一次读快照的时刻减去 [`DISPLAY_LEAD`]，换算成还要等多久。
    ///
    /// 只在该时刻还没过去时返回；`None` 表示没有显示采样请求，按逻辑步边界采样。这里是模拟
    /// 端主动排唤醒，显示端从不等模拟端，模拟端也不为了采样等显示端。
    fn display_wake(&self, now_ns: MonotonicNs) -> Option<Duration> {
        let target = u128::try_from(self.snapshots.display_target()?).ok()?;
        let wake = target.saturating_sub(DISPLAY_LEAD.as_nanos());
        let wait = wake.checked_sub(now_ns)?;
        Some(Duration::from_nanos(
            u64::try_from(wait).unwrap_or(u64::MAX).max(1),
        ))
    }

    /// 显示端登记的、还没过期的采样时刻；`None` 表示这一 tick 不按显示时刻采样。
    ///
    /// 过期的请求（显示端停摆或 surface 已释放）当作没有请求，否则它会一直把一个陈旧时刻
    /// 算出的分数摊到每个唤醒上，让步内的触摸唤醒也去生产场景。
    fn display_target(&self, now_ns: MonotonicNs) -> Option<MonotonicNs> {
        let target = u128::try_from(self.snapshots.display_target()?).ok()?;
        (now_ns <= target.saturating_add(DISPLAY_STALE.as_nanos())).then_some(target)
    }

    /// 当前输出流累计的 XRun 次数（遥测汇总用）。
    pub fn audio_xruns(&self) -> u64 {
        self.session.as_ref().map_or(0, Session::audio_xruns)
    }

    /// 会话侧调试快照（`nativeDebugJson` 的 session 部分）。
    pub fn debug_session_json(&self) -> String {
        match self.session.as_ref().map(Session::debug_json) {
            Some(Ok(json)) => json,
            Some(Err(error)) => serde_json::json!({ "error": error }).to_string(),
            None => "null".to_owned(),
        }
    }

    /// 结算报告；`serial` 与 `started_ns` 必须仍是当前这一局，否则拒绝。
    pub fn run_report(&self, serial: u64, started_ns: u64) -> Result<String, String> {
        self.session
            .as_ref()
            .filter(|_| self.serial == serial)
            .ok_or_else(|| "session changed".to_owned())
            .and_then(|active| active.finished_report(started_ns))
    }

    fn load(&mut self, load: SimLoad) {
        let SimLoad {
            load,
            sfx_config,
            rival_sfx_enabled,
            perspective,
            animations,
        } = load;
        let LoadSong {
            serial,
            loaded,
            record_path,
            other_record,
            collection_enabled,
            player_side,
            hi_speed,
            gauge_mode,
            opponent_opacity_percent,
            autoplay,
            judge_area_percent,
            audio_offset_ms,
            vertical_fall,
            infinite_just_reflec,
            opponent_level,
            opponent_just_reflec,
            mods,
            replay_trace,
            pcm,
        } = *load;
        // 新装载接管之前不再发布旧局的快照与状态。
        self.published = None;
        self.state_dirty = true;
        // 旧局的快照立刻算过期：换局后渲染端不该再画上一首的场景。
        self.snapshots.note_serial(serial);
        self.snapshots.note_step(0);
        self.sfx_config = sfx_config;
        self.rival_sfx_enabled = rival_sfx_enabled;
        self.perspective = perspective;
        self.motion = Motion::new(animations.as_deref());
        let opponent = if opponent_opacity_percent > 0 || player_side == 2 {
            OpponentVisibility::Shown
        } else {
            OpponentVisibility::Hidden
        };
        let autoplay = if autoplay {
            AutoPlay::On
        } else {
            AutoPlay::Off
        };
        // Close the previous output stream before constructing the replacement. Overlapping
        // AAudio streams can force the new one onto a deep-buffer legacy route even when both
        // individually request low-latency mode.
        if let Some(mut active) = self.session.take() {
            if let Err(error) = active.stop() {
                error!("stopping previous session failed: {error}");
            }
            drop(active);
        }
        // From here on the snapshots describe this load, whether a session comes out of it or
        // not: the previous session is already back in Ready.
        self.serial = serial;
        let ready_frames = animations
            .as_ref()
            .and_then(|source| source.ready_frames().map(|count| count as i32))
            .unwrap_or(BUILTIN_READY_FRAMES);
        let audio_file = loaded
            .audio_path
            .as_deref()
            .map_or_else(|| "none".to_owned(), |path| path.display().to_string());
        info!("loading song: audio {audio_file}");
        let summary = serde_json::json!({
            "title": loaded.summary.title,
            "artist": loaded.summary.artist,
            "difficulty": loaded.summary.difficulty,
            "level": loaded.summary.level,
            "notes": loaded.summary.notes,
            "duration_s": loaded.summary.duration_s,
        });
        let built = {
            let make_sink = &mut self.make_sink;
            Session::with_setup_tempo(
                loaded,
                SessionSetup {
                    player_side,
                    hi_speed,
                    gauge_mode,
                    opponent,
                    opponent_opacity_percent,
                    rival_sfx_enabled,
                    autoplay,
                    judge_area_percent,
                    audio_offset_ms,
                    fall_mode: if vertical_fall {
                        rbviewer_core::FallMode::Vertical
                    } else {
                        rbviewer_core::FallMode::Arcade
                    },
                    infinite_just_reflec,
                    opponent_level,
                    opponent_just_reflec,
                    ready_frames,
                    mods,
                },
                |lead, tempo, pitch, muted| make_sink(pcm, lead, tempo, pitch, muted),
            )
        };
        match built {
            Ok(mut fresh) => {
                let replay = replay_trace.as_ref().map(|trace| fresh.begin_replay(trace));
                if let Some(Err(message)) = replay {
                    error!("replay rejected: {message}");
                    return;
                }
                if replay_trace.is_none() {
                    fresh.load_collection(
                        record_path,
                        other_record.as_deref(),
                        if collection_enabled {
                            CollectionDisplay::Show
                        } else {
                            CollectionDisplay::Hide
                        },
                    );
                }
                fresh.set_sfx_config(self.sfx_config);
                fresh.set_rival_sfx_enabled(self.rival_sfx_enabled);
                fresh.set_perspective(self.perspective);
                // 新会话默认 (1, 1)：把渲染端最近一次上报的尺寸套上去，触摸反投影才对。
                // 渲染端只在尺寸变化时上报，同尺寸换局时这一步只能在这里做。
                if let Some((width, height)) = self.surface {
                    fresh.set_surface(width, height);
                }
                info!("song loaded: {summary}");
                self.session = Some(fresh);
            }
            Err(message) => error!("session failed: {message}"),
        }
    }
}

/// 生成一份场景，并把所有权交给渲染端。
///
/// 只在渲染端已经取走上一份快照、且状态真的变化时调用（见 [`SimChannel::tick`]），
/// 所以渲染停摆期间不产出任何中间帧。`spare` 是渲染端归还的上一份场景，各容器的容量在
/// [`Session::scene_with_spare`] 里被直接复用，连续生产不再重新分配。
///
/// `fraction` 是显示端要求的步内采样位置：`Some` 时按它提取（同一个逻辑步内的高刷亚步
/// 坐标随显示刷新变化），`None` 时按游标所在的步边界采样。
fn produce_scene(session: &mut Session, spare: Option<Scene>, fraction: Option<f32>) -> Scene {
    match fraction {
        Some(fraction) => session.scene_at_fraction(fraction, spare),
        None => session.scene_with_spare(spare),
    }
}

/// 把等待时长换算成 `ALooper` 能用的超时：向上取整到毫秒，至少 1 ms。
///
/// `ALooper_pollOnce` 的超时是毫秒整数，NDK 的 `poll_once_timeout` 直接向下取整：亚毫秒的
/// 逻辑步边界（比如还剩 300 µs）会被截成 0，`pollOnce(0)` 立刻返回，线程于是空转做忙等。
/// 向上取整保证每次等待真的睡下去，代价是边界最多晚 1 ms，对判定与发声可以忽略。
pub fn looper_timeout(wait: Duration) -> Duration {
    let millis = wait.as_nanos().div_ceil(1_000_000).max(1);
    Duration::from_millis(u64::try_from(millis.min(1_000_000)).unwrap_or(1))
}

/// 判定环个数：BASIC/MEDIUM 两环，其余难度三环（与 `Presenter` 的旧规则一致）。
fn rings_for(difficulty: &str) -> u8 {
    match difficulty {
        "b" | "m" => 2,
        _ => 3,
    }
}

/// 重建 `nativeState` 的会话 JSON。调用点只在状态变化或渲染端回传变化时。
fn rebuild_state(
    session: &Session,
    state: &StateCell,
    serial: u64,
    (available, entrance_frames): ([bool; 4], usize),
) {
    // 判定字幕由渲染器全部绘制：`Renderer::draws_caption` 对五个判定等级恒为 true，
    // 而等级只有这五个，所以这里恒 true。
    match session.state_json_for_field(serial, available, entrance_frames, |_| true) {
        Ok(snapshot) => {
            if let Ok(mut guard) = state.lock() {
                *guard = snapshot;
            }
        }
        Err(error) => error!("HUD snapshot failed: {error}"),
    }
}

#[cfg(test)]
mod tests;
