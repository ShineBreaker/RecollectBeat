//! The `rb-render` thread, the `rb-sim` thread and the command channel that reaches them.
//!
//! Two threads split the work so that a blocked render can never stop the clock, the
//! judgement or the hit sounds:
//!
//! * `rb-sim` owns the play session (clock model, input, audio sink). It wakes on its own
//!   logic-step boundary timer and on a dedicated touch channel, and publishes the newest
//!   snapshot into a bounded triple buffer.
//! * `rb-render` owns the presenter (surface + renderer). It reads the newest snapshot
//!   without waiting and never locks anything the sim thread touches.
//!
//! Commands travel over bounded channels; each thread has its own looper wake. The JNI side
//! only ever sends commands and reads the two published values (`HUD_FRAME` and `state`).

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use log::{error, info, warn};
use ndk::looper::{ForeignLooper, ThreadLooper};
use ndk::native_window::NativeWindow;
use ndk_sys::{AChoreographer, AChoreographer_getInstance, AChoreographer_postFrameCallback64};
use rbrender::{
    animation::Role, FeatureState, HitStyle, MultiFx,
    OpponentVisibility as RenderOpponentVisibility, Renderer,
};
use rbtime::{MonotonicClock, SystemMonotonic};
use rbviewer_core::layout::{
    PlayfieldPerspective, DEFAULT_SCENE_SCALE, DEFAULT_TILT_DEG, MIN_LANE_COVER,
};
use rbviewer_core::Scene;

use crate::audio;
use crate::input::RawTouch;
use crate::session::{self, Phase};
use crate::sim_channel::{SimCommand, SimLoad};
use crate::skin::hud::{Gauge, Gauges};
use crate::skin::{AnimationSource, SkinSource};
use crate::snapshots::{RenderFeedback, SessionView, SimSnapshot};

mod presenter;
mod render_thread;
mod sim_thread;
use presenter::Presenter;

/// 装载请求经 `shell::LoadSong` 这个路径构造（JNI 侧一直这么写），实现在便携的模拟通道里。
pub use crate::sim_channel::LoadSong;

/// `nativeState` 读取的最新低频状态 JSON；现在由 `rb-sim` 线程发布。
pub type StateCell = crate::sim_channel::StateCell;

/// Control message from the Java thread to the threads.
pub enum Command {
    /// Present to this window from now on; `None` releases the current one (surface destroyed).
    SetSurface(Option<NativeWindow>),
    /// Main surface dimensions reported from `SurfaceHolder.Callback.surfaceChanged`.
    SetSurfaceSize(u32, u32),
    SetResultSurface(usize, i64, Option<NativeWindow>),
    SetCardSurface {
        id: i64,
        slot: i32,
        playing: bool,
        origin: u128,
        window: Option<NativeWindow>,
    },
    SkipResultEntrance,
    /// Replace the session (boxed: the chart dwarfs the other variants). The song PCM (if any)
    /// was decoded on the calling thread; the audio sink is opened on `rb-sim`, because the
    /// output stream never leaves that thread.
    LoadSong(Box<LoadSong>),
    Play,
    Pause,
    Resume,
    Stop,
    Touch(RawTouch),
    /// User audio offset calibration in milliseconds; applies to the running session.
    SetAudioOffsetMs(i32),
    /// Judgement sound volumes; zero mutes. Applies to the running session and future ones.
    SetSfxConfig(session::SfxConfig),
    SetRivalSfx(bool),
    /// Note object scale and its profile's step-0 baseline (renderer-only, never judgement).
    SetObjectScale(f32, f32),
    SetCaptionLayout(f32, f32),
    /// Classic vs flat simultaneous-press ring.
    SetMultiFxClassic(bool),
    SetHitStyles([bool; 2]),
    SetBackgroundStyle(u32),
    SetCoverBackground {
        width: u32,
        height: u32,
        pixels: Arc<[u8]>,
    },
    /// One behind-notes HUD snapshot uploaded from Compose as straight RGBA8 bytes.
    SetHudUnderImage {
        id: u32,
        width: u32,
        height: u32,
        pixels: Arc<[u8]>,
    },
    /// Normalized screen-space quads rendered between lane guides and notes.
    SetHudUnderQuads(String),
    /// Drops all behind-notes HUD snapshots and quads.
    ClearHudUnder,
    SetBackgroundBrightness(f32),
    SetStageOpacity(f32),
    SetFrameStyle(u32),
    /// Lane-guide beams announcing incoming objects per judgement slot.
    SetLaneGuide(bool),
    /// Judgement-area overlay (corner brackets on the judgement zones); default off.
    /// The procedural field furniture (lane dividers, border, entry lines) stays on.
    SetJudgeAreaOverlay(bool),
    /// Switch of the bigbang HUD shake (the arcade's customize page 4 option).
    SetBigbangShake(bool),
    SetBeam {
        enabled: bool,
        color: [f32; 3],
    },
    /// Tilted-track perspective settings (presentation + touch inverse mapping).
    SetPerspective(PlayfieldPerspective),
    /// Compressed built-in note/judgement skin (permanent fallback beneath any imported skin).
    SetBuiltinSkin(Box<SkinSource>),
    /// Compressed note/judgement skin; decoded only while uploading to a presenter.
    SetSkin(Box<SkinSource>),
    /// Drop any imported primary skin and promote the built-in skin.
    ClearImportedSkin,
    /// Animation geometry plus compressed textures; decoded per archive while uploading.
    Animations(Arc<AnimationSource>),
    /// Renderer diagnostics only; `shell::debug_json` joins them with the session part.
    DebugDump(SyncSender<String>),
    RunReport(u64, u64, SyncSender<String>),
}

/// Only the sim thread publishes here; JNI copies the frame before touching Java memory.
static HUD_FRAME: Mutex<Option<rbviewer_core::hud::HudFrame>> = Mutex::new(None);

pub fn hud_frame() -> Option<rbviewer_core::hud::HudFrame> {
    *HUD_FRAME.lock().ok()?
}

/// Store a freshly published HUD frame (sim thread only).
fn publish_hud_frame(frame: rbviewer_core::hud::HudFrame) {
    if let Ok(mut slot) = HUD_FRAME.lock() {
        *slot = Some(frame);
    }
}

/// Drop the previous round's HUD frame so no stale serial is visible while a load is running.
fn clear_hud_frame() {
    if let Ok(mut slot) = HUD_FRAME.lock() {
        *slot = None;
    }
}

/// The field's GPU swap can be deferred, but the client must see the new gauge table as
/// soon as nativeLoadAnimations returns (even when it contains no gauge roles).
static HUD_GAUGES: std::sync::LazyLock<Mutex<Gauges>> = std::sync::LazyLock::new(Mutex::default);

pub(crate) fn install_animations(mut source: AnimationSource) -> bool {
    let next = Gauges::take_from(&mut source);
    // Serialize concurrent loads in command order. Neither thread takes this lock.
    let Ok(mut gauges) = HUD_GAUGES.lock() else {
        return false;
    };
    if !send(Command::Animations(Arc::new(source))) {
        return false;
    }
    gauges.replace(next);
    true
}

pub(crate) fn hud_gauge(role: i32) -> Option<(i64, Arc<Gauge>)> {
    HUD_GAUGES.lock().ok()?.get(role)
}

/// 当前主 surface 尺寸（打包成 `宽 << 32 | 高`）。渲染端在 presenter 创建/尺寸变化时写，
/// 模拟端每次唤醒读一次同步给会话，供触摸反投影使用：不经过命令队列，永远是最新值。
static SURFACE_SIZE: AtomicU64 = AtomicU64::new(0);

/// Render thread reports the surface it presents to; `(0, 0)` before the first presenter.
pub(super) fn publish_surface_size(width: u32, height: u32) {
    SURFACE_SIZE.store(
        (u64::from(width) << 32) | u64::from(height),
        Ordering::Release,
    );
}

/// `(width, height)` of the surface the render thread last presented to, `None` before.
pub(super) fn surface_size() -> Option<(u32, u32)> {
    let packed = SURFACE_SIZE.load(Ordering::Acquire);
    let width = (packed >> 32) as u32;
    let height = packed as u32;
    (width > 0 && height > 0).then_some((width, height))
}

/// Handle the JNI bridge uses to reach the two threads.
struct Shell {
    render_tx: SyncSender<Command>,
    render_wake: ForeignLooper,
    sim_tx: SyncSender<SimCommand>,
    sim_wake: ForeignLooper,
    /// 触摸专用通道：不与皮肤/封面/布局等重命令争同一个队列，唤醒也不经命令路由。
    touch_tx: SyncSender<RawTouch>,
    state: StateCell,
}

static SHELL: OnceLock<Result<Shell, String>> = OnceLock::new();

/// Permanent built-in skin atlas (`assets/skin/`) used both as the default theme and as the
/// per-role fallback beneath any partial imported skin.
static BUILTIN_SKIN: Mutex<Option<Arc<SkinSource>>> = Mutex::new(None);
/// Latest imported skin override, applied above [`BUILTIN_SKIN`]. Decoded pixels are dropped
/// immediately after GPU upload.
static SKIN: Mutex<Option<Arc<SkinSource>>> = Mutex::new(None);
/// Bumped whenever [`SKIN`] changes. Like animations, a deferred skin is uploaded at the next
/// safe boundary instead of swapping tens of MiB of GPU textures during playback.
static SKIN_GENERATION: AtomicU64 = AtomicU64::new(0);
static ANIMATIONS: Mutex<Option<Arc<AnimationSource>>> = Mutex::new(None);
/// Bumped whenever [`ANIMATIONS`] changes so a presenter can tell whether it uploaded the
/// latest archive set. Playback never swaps large GPU atlases mid-song: a deferred set is
/// installed at the next safe boundary (stop, load, or surface recreation).
static ANIMATIONS_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Decoded judgement sounds. JNI writes entries; sinks read them when a judgement fires.
/// One bank per process: sinks hold an `Arc` to it, so installs need no command round-trip.
pub static SFX_BANK: std::sync::OnceLock<Arc<audio::SfxBank>> = std::sync::OnceLock::new();

pub fn sfx_bank() -> Arc<audio::SfxBank> {
    Arc::clone(
        SFX_BANK.get_or_init(|| Arc::new(std::sync::RwLock::new(std::collections::HashMap::new()))),
    )
}

/// Judgement sound volumes applied to every new session (updated live for the running one).
static SFX_CONFIG: Mutex<session::SfxConfig> = Mutex::new(session::SfxConfig {
    hit_gain: 0.0,
    correct_gain: 0.0,
});

static RIVAL_SFX_ENABLED: AtomicBool = AtomicBool::new(true);

pub fn rival_sfx_enabled() -> bool {
    RIVAL_SFX_ENABLED.load(Ordering::Acquire)
}

pub fn sfx_config() -> session::SfxConfig {
    SFX_CONFIG.lock().map(|guard| *guard).unwrap_or_default()
}

/// 画面震动开关的镜像原子量：模拟线程每个逻辑步都要读它来算 HUD 偏移，不能为它去抢
/// `VISUAL_CONFIG` 的锁。写入点只有 [`set_bigbang_shake`]。
static BIGBANG_SHAKE: AtomicBool = AtomicBool::new(true);

/// HUD 震屏是否开启（模拟线程读）。
pub(super) fn bigbang_shake() -> bool {
    BIGBANG_SHAKE.load(Ordering::Acquire)
}

/// 写入 HUD 震屏开关：同时更新镜像原子量与 `VISUAL_CONFIG`。
fn set_bigbang_shake(enabled: bool) {
    BIGBANG_SHAKE.store(enabled, Ordering::Release);
    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
        guard.bigbang_shake = enabled;
    }
}

/// Renderer-side visual options (note scale, multi-fx ring style, lane guides). Kept in a static
/// for the same reason as the skin: surface rotation/recreation rebuilds the renderer, and the
/// replacement presenter must not silently lose the user's settings.
impl Default for VisualConfig {
    fn default() -> Self {
        Self {
            object_scale: 1.0,
            object_scale_base: 1.0,
            caption_layout: (1.0, 0.5),
            multi_fx_classic: false,
            alternate_hits: [false; 2],
            // `u32::MAX` = plain panel / no frame until the client pushes a style
            // whose imported animation is present (see PlayerSettings).
            background_style: u32::MAX,
            frame_style: u32::MAX,
            lane_guide: true,
            judge_area_overlay: false,
            bigbang_shake: true,
            beam_enabled: true,
            beam_color: [1.0, 0.78, 0.20],
            perspective: PlayfieldPerspective::default(),
            background_brightness: 1.0,
            stage_opacity: None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct VisualConfig {
    pub object_scale: f32,
    pub object_scale_base: f32,
    pub caption_layout: (f32, f32),
    pub multi_fx_classic: bool,
    pub alternate_hits: [bool; 2],
    pub background_style: u32,
    pub frame_style: u32,
    pub lane_guide: bool,
    pub judge_area_overlay: bool,
    /// Bigbang HUD shake; off keeps the HUD at rest.
    pub bigbang_shake: bool,
    pub beam_enabled: bool,
    pub beam_color: [f32; 3],
    pub perspective: PlayfieldPerspective,
    pub background_brightness: f32,
    pub stage_opacity: Option<f32>,
}

static VISUAL_CONFIG: Mutex<VisualConfig> = Mutex::new(VisualConfig {
    object_scale: 1.0,
    object_scale_base: 1.0,
    caption_layout: (1.0, 0.5),
    multi_fx_classic: false,
    alternate_hits: [false; 2],
    background_style: u32::MAX,
    frame_style: u32::MAX,
    lane_guide: true,
    judge_area_overlay: false,
    bigbang_shake: true,
    beam_enabled: true,
    beam_color: [1.0, 0.78, 0.20],
    perspective: PlayfieldPerspective {
        enabled: false,
        tilt_deg: DEFAULT_TILT_DEG,
        lane_cover: MIN_LANE_COVER,
        scene_scale: DEFAULT_SCENE_SCALE,
    },
    background_brightness: 1.0,
    stage_opacity: None,
});
// Note: field order above matches the struct declaration; both mirror `VisualConfig::default`.
/// Latest decoded cover texture (`width`, `height`, RGBA8 pixels). Kept as `Arc` so surface
/// recreation re-uploads it to the fresh `wgpu` device without copying the buffer.
type CoverPixelBuffer = (u32, u32, Arc<[u8]>);
static COVER_BACKGROUND: Mutex<Option<CoverPixelBuffer>> = Mutex::new(None);

/// Behind-notes HUD snapshots and quads. Like the cover image, the renderer is rebuilt on
/// surface recreation and must receive the cached state again without a new Compose upload.
#[derive(Default)]
struct HudUnderCache {
    images: std::collections::HashMap<u32, (u32, u32, Arc<[u8]>)>,
    quads: String,
}
static HUD_UNDER: Mutex<Option<HudUnderCache>> = Mutex::new(None);

fn install_visual_config(presenter: &mut Presenter) {
    let config = VISUAL_CONFIG.lock().map(|guard| *guard).unwrap_or_default();
    presenter
        .renderer
        .set_object_scale(config.object_scale, config.object_scale_base);
    presenter
        .renderer
        .set_caption_layout(config.caption_layout.0, config.caption_layout.1);
    presenter.renderer.set_multi_fx(if config.multi_fx_classic {
        MultiFx::Classic
    } else {
        MultiFx::Standard
    });
    presenter.renderer.set_lane_guide(if config.lane_guide {
        FeatureState::Enabled
    } else {
        FeatureState::Disabled
    });
    // The procedural field furniture (dividers, border, entry lines) is permanent; the
    // player-facing switch controls only the judgement-zone overlay.
    presenter
        .renderer
        .set_playfield_decor(FeatureState::Enabled);
    presenter
        .renderer
        .set_judge_area_overlay(if config.judge_area_overlay {
            FeatureState::Enabled
        } else {
            FeatureState::Disabled
        });
    let [lower, upper] = config.alternate_hits;
    presenter.renderer.set_hit_styles(
        if lower {
            HitStyle::Alternate
        } else {
            HitStyle::Standard
        },
        if upper {
            HitStyle::Alternate
        } else {
            HitStyle::Standard
        },
    );
    presenter
        .renderer
        .set_background_style(config.background_style);
    presenter.renderer.set_frame_style(config.frame_style);
    presenter.renderer.set_perspective(config.perspective);
    presenter
        .renderer
        .set_beam_color(config.beam_enabled.then_some(config.beam_color));
    presenter
        .renderer
        .set_background_brightness(config.background_brightness);
    if let Some(opacity) = config.stage_opacity {
        presenter.renderer.set_stage_opacity(opacity);
    }
    let cover = COVER_BACKGROUND.lock().ok().and_then(|guard| guard.clone());
    if let Some((width, height, pixels)) = cover {
        if let Err(message) = presenter
            .renderer
            .set_cover_background(width, height, &pixels)
        {
            error!("cover background upload failed on install: {message}");
        }
    }
    let hud_under = HUD_UNDER.lock().ok().and_then(|guard| {
        guard.as_ref().map(|cache| {
            (
                cache
                    .images
                    .iter()
                    .map(|(&id, (width, height, pixels))| (id, *width, *height, Arc::clone(pixels)))
                    .collect::<Vec<_>>(),
                cache.quads.clone(),
            )
        })
    });
    if let Some((images, quads)) = hud_under {
        for (id, width, height, pixels) in images {
            if let Err(message) = presenter
                .renderer
                .set_hud_under_image(id, width, height, &pixels)
            {
                error!("hud under image upload failed on install: {message}");
            }
        }
        if !quads.is_empty() {
            if let Err(message) = presenter.renderer.set_hud_under_quads_json(&quads) {
                error!("hud under quads rejected on install: {message}");
            }
        }
    }
}

/// Live-applies tilted-track perspective settings on both threads.
pub fn set_perspective(perspective: PlayfieldPerspective) {
    send(Command::SetPerspective(perspective));
}

fn install_skin(presenter: &mut Presenter) {
    let generation = SKIN_GENERATION.load(Ordering::Acquire);
    let builtin = BUILTIN_SKIN.lock().ok().and_then(|guard| guard.clone());
    if let Some(source) = builtin {
        match crate::skin::decode_skin(&source) {
            Ok(decoded) => {
                let result = presenter.renderer.set_fallback_skin(
                    &source.manifest_json,
                    &decoded.pixels,
                    decoded.width,
                    decoded.height,
                );
                drop(decoded);
                match result {
                    Ok(summary) => info!("built-in fallback skin installed: {summary}"),
                    Err(message) => error!("built-in fallback skin rejected: {message}"),
                }
            }
            Err(message) => error!("built-in fallback skin decode failed: {message}"),
        }
    }
    let imported = SKIN.lock().ok().and_then(|guard| guard.clone());
    if let Some(source) = imported {
        match crate::skin::decode_skin(&source) {
            Ok(decoded) => {
                let result = presenter.renderer.set_skin(
                    &source.manifest_json,
                    &decoded.pixels,
                    decoded.width,
                    decoded.height,
                );
                drop(decoded);
                match result {
                    Ok(summary) => {
                        info!("imported skin installed: {summary}");
                    }
                    Err(message) => {
                        error!("imported skin rejected, using built-in theme: {message}");
                        presenter.renderer.clear_primary_skin();
                    }
                }
            }
            Err(message) => {
                error!("imported skin decode failed, using built-in theme: {message}");
                presenter.renderer.clear_primary_skin();
            }
        }
    } else {
        presenter.renderer.clear_primary_skin();
    }
    presenter.skin_generation = generation;
}

/// Decode and upload only the six menu-card roles. A broken archive leaves the card without
/// animation rather than preventing the card surface from being created.
fn install_card_animations(
    renderer: &mut Renderer,
    source: &AnimationSource,
) -> Result<(), String> {
    let Some(archive) = source.archive("music") else {
        renderer.clear_animation_layers();
        return Ok(());
    };
    let assets =
        crate::skin::decode_archive_assets(archive, &|role| Role::MENU_MOVIES.contains(&role))?;
    renderer.set_animation_layers(&assets, |_| true)
}

/// Large visual assets are safe to upload outside a play session. Changing them while a
/// session is running would spike CPU/GPU memory and stall frames, so defer to the next
/// `Stop` or `LoadSong` boundary and apply them through [`Presenter::sync_deferred_assets`].
pub(super) fn deferred_phase(phase: Option<Phase>) -> Option<Phase> {
    (phase == Some(Phase::Playing)).then_some(Phase::Playing)
}

/// Set from the choreographer callback (same thread, inside the poll); the loop renders on it.
static FRAME_TIME_NS: AtomicI64 = AtomicI64::new(-1);

/// Starts the two shell threads once per process. Later calls are no-ops.
pub fn init() -> Result<(), String> {
    match SHELL.get_or_init(initialize_shell) {
        Ok(_) => Ok(()),
        Err(error) => Err(error.clone()),
    }
}

fn initialize_shell() -> Result<Shell, String> {
    let (render_tx, render_rx) = std::sync::mpsc::sync_channel(1024);
    let (sim_tx, sim_rx) = std::sync::mpsc::sync_channel(256);
    let (touch_tx, touch_rx) = std::sync::mpsc::sync_channel(256);
    // 两个线程各自回传自己的 looper：唤醒句柄由发起方线程保存并直接调用。
    let (wake_tx, wake_rx) = std::sync::mpsc::sync_channel(2);
    let state: StateCell = Arc::new(Mutex::new(String::from("{\"phase\":\"ready\"}")));
    let (publisher, consumer) = crate::snapshots::mailbox();
    let feedback = Arc::new(RenderFeedback::new());

    thread::Builder::new()
        .name("rb-sim".into())
        .spawn({
            let state = Arc::clone(&state);
            let feedback = Arc::clone(&feedback);
            let wake_tx = wake_tx.clone();
            move || {
                let looper = ThreadLooper::prepare();
                if wake_tx
                    .send((thread_label::SIM, looper.as_foreign().clone()))
                    .is_ok()
                {
                    sim_thread::run(sim_rx, touch_rx, publisher, state, feedback, looper);
                }
            }
        })
        .map_err(|error| format!("spawn sim thread: {error}"))?;
    thread::Builder::new()
        .name("rb-render".into())
        .spawn(move || {
            let looper = ThreadLooper::prepare();
            if wake_tx
                .send((thread_label::RENDER, looper.as_foreign().clone()))
                .is_ok()
            {
                render_thread::run(render_rx, consumer, feedback, looper);
            }
        })
        .map_err(|error| format!("spawn render thread: {error}"))?;

    let mut sim_wake = None;
    let mut render_wake = None;
    for _ in 0..2 {
        match wake_rx.recv_timeout(Duration::from_secs(5)) {
            Ok((thread_label::SIM, looper)) => sim_wake = Some(looper),
            Ok((_, looper)) => render_wake = Some(looper),
            Err(error) => return Err(format!("shell threads did not initialize: {error}")),
        }
    }
    let (Some(sim_wake), Some(render_wake)) = (sim_wake, render_wake) else {
        return Err("shell threads did not report both loopers".to_owned());
    };
    Ok(Shell {
        render_tx,
        render_wake,
        sim_tx,
        sim_wake,
        touch_tx,
        state,
    })
}

/// 线程自报身份用的标签；启动握手时区分两个 looper。
mod thread_label {
    pub(super) const SIM: u8 = 0;
    pub(super) const RENDER: u8 = 1;
}

/// Monotonic count of song loads, started at 1 so that 0 never names a load.
static SESSION_SERIAL: AtomicU64 = AtomicU64::new(0);

/// Reserve the serial of the load about to be sent with [`Command::LoadSong`].
pub fn next_session_serial() -> u64 {
    SESSION_SERIAL.fetch_add(1, Ordering::Relaxed) + 1
}

/// Latest low-frequency session state as JSON; empty object before `init`.
pub fn state_json() -> String {
    SHELL
        .get()
        .and_then(|shell| shell.as_ref().ok())
        .and_then(|shell| shell.state.lock().ok().map(|guard| guard.clone()))
        .unwrap_or_else(|| "{}".to_owned())
}

/// Full debug snapshot: session scene + renderer diagnostics.
///
/// 两端各答一份再拼起来：会话部分问 `rb-sim`，渲染部分问 `rb-render`，都不经过对方。
pub fn debug_json() -> String {
    if SHELL.get().and_then(|shell| shell.as_ref().ok()).is_none() {
        return "{\"error\":\"nativeInit was not called\"}".to_owned();
    }
    let session_json = request_sim(SimCommand::DebugSession)
        .unwrap_or_else(|error| serde_json::json!({ "error": error }).to_string());
    let renderer_json = request_snapshot(Command::DebugDump);
    let visual = VISUAL_CONFIG.lock().map(|guard| *guard).unwrap_or_default();
    let skin_loaded = SKIN.lock().ok().is_some_and(|guard| guard.is_some());
    let session_value: serde_json::Value =
        serde_json::from_str(&session_json).unwrap_or(serde_json::Value::Null);
    let renderer_value: serde_json::Value =
        serde_json::from_str(&renderer_json).unwrap_or(serde_json::Value::Null);
    serde_json::json!({
        "session": session_value,
        "renderer": renderer_value,
        "visual": {
            "object_scale": visual.object_scale,
            "multi_fx_classic": visual.multi_fx_classic,
            "alternate_hits": visual.alternate_hits,
            "background_style": visual.background_style,
            "frame_style": visual.frame_style,
            "lane_guide": visual.lane_guide,
            "judge_area_overlay": visual.judge_area_overlay,
        },
        "skin_loaded": skin_loaded,
        "telemetry": crate::telemetry::TELEMETRY.value(),
    })
    .to_string()
}

/// Sends a reply-carrying command through the router and waits for its answer.
pub fn request_snapshot(command: impl FnOnce(SyncSender<String>) -> Command) -> String {
    if SHELL.get().and_then(|shell| shell.as_ref().ok()).is_none() {
        return "{\"error\":\"nativeInit was not called\"}".to_owned();
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    if !send(command(tx)) {
        return "{\"error\":\"shell threads unreachable\"}".to_owned();
    }
    match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(dump) => dump,
        Err(_) => "{\"error\":\"shell threads did not answer in time\"}".to_owned(),
    }
}

/// 向 `rb-sim` 发一条带回复的命令并等待，语义与 [`request_snapshot`] 一致。
fn request_sim(command: impl FnOnce(SyncSender<String>) -> SimCommand) -> Result<String, String> {
    let shell = SHELL
        .get()
        .and_then(|shell| shell.as_ref().ok())
        .ok_or_else(|| "nativeInit was not called".to_owned())?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    if !shell.send_sim(command(tx)) {
        return Err("sim thread unreachable".to_owned());
    }
    rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "sim thread did not answer in time".to_owned())
}

/// Queues a command and wakes the thread that owns it. Returns `false` if it was dropped.
pub fn send(command: Command) -> bool {
    let Some(shell) = SHELL.get().and_then(|shell| shell.as_ref().ok()) else {
        warn!("nativeInit is unavailable; command dropped");
        return false;
    };
    shell.dispatch(command)
}

impl Shell {
    /// 路由：会话/时钟/触摸归 `rb-sim`，surface/皮肤/投影上传归 `rb-render`。
    fn dispatch(&self, command: Command) -> bool {
        match command {
            // 触摸专用通道 + 独立唤醒：不排在任何需要上传纹理的命令后面。
            Command::Touch(raw) => self.push_touch(raw),
            Command::LoadSong(load) => self.send_sim(SimCommand::LoadSession(Box::new(SimLoad {
                load,
                sfx_config: sfx_config(),
                rival_sfx_enabled: rival_sfx_enabled(),
                perspective: VISUAL_CONFIG
                    .lock()
                    .map(|guard| guard.perspective)
                    .unwrap_or_default(),
                animations: ANIMATIONS.lock().ok().and_then(|guard| guard.clone()),
            }))),
            Command::Play => self.send_sim(SimCommand::Play),
            Command::Pause => self.send_sim(SimCommand::Pause),
            Command::Resume => self.send_sim(SimCommand::Resume),
            // 停止也是渲染端的资产边界（延后的皮肤/动画在这里落地），所以两边都要收到。
            Command::Stop => {
                let sim = self.send_sim(SimCommand::Stop);
                let render = self.send_render(Command::Stop);
                sim && render
            }
            Command::SkipResultEntrance => self.send_sim(SimCommand::SkipResultEntrance),
            Command::SetAudioOffsetMs(ms) => self.send_sim(SimCommand::SetAudioOffsetMs(ms)),
            Command::SetSfxConfig(config) => {
                if let Ok(mut guard) = SFX_CONFIG.lock() {
                    *guard = config;
                }
                self.send_sim(SimCommand::SetSfxConfig(config))
            }
            Command::SetRivalSfx(enabled) => {
                RIVAL_SFX_ENABLED.store(enabled, Ordering::Release);
                self.send_sim(SimCommand::SetRivalSfx(enabled))
            }
            // HUD 震屏开关：模拟端每步读镜像原子量，渲染端只负责暂停/READY 时立刻重绘。
            Command::SetBigbangShake(enabled) => {
                set_bigbang_shake(enabled);
                self.send_render(Command::SetBigbangShake(enabled))
            }
            // 投影既改渲染也改触摸反投影，两端都要更新。
            Command::SetPerspective(perspective) => {
                let sim = self.send_sim(SimCommand::SetPerspective(perspective));
                let render = self.send_render(Command::SetPerspective(perspective));
                sim && render
            }
            // 动画包决定 READY 帧数与 HUD 震屏曲线，模拟端也要拿到。
            Command::Animations(source) => {
                let sim = self.send_sim(SimCommand::SetAnimations(Arc::clone(&source)));
                let render = self.send_render(Command::Animations(source));
                sim && render
            }
            Command::RunReport(serial, started_ns, reply) => {
                self.send_sim(SimCommand::RunReport(serial, started_ns, reply))
            }
            // 其余全是渲染端的事：presenter、皮肤、投影上传、卡片/结算窗口。
            command => self.send_render(command),
        }
    }

    fn send_sim(&self, command: SimCommand) -> bool {
        if self.sim_tx.send(command).is_err() {
            error!("sim thread is gone; command dropped");
            return false;
        }
        self.sim_wake.wake();
        true
    }

    fn send_render(&self, command: Command) -> bool {
        if self.render_tx.send(command).is_err() {
            error!("render thread is gone; command dropped");
            return false;
        }
        self.render_wake.wake();
        true
    }

    /// 触摸快车道：专用通道，队列只被模拟线程消费，唤醒直打模拟线程的 looper。
    fn push_touch(&self, raw: RawTouch) -> bool {
        if self.touch_tx.send(raw).is_err() {
            error!("sim thread is gone; touch dropped");
            return false;
        }
        self.sim_wake.wake();
        true
    }
}

/// 渲染端取走一份快照后叫醒模拟端：上一份已被消费，可以按需生产下一份场景了。
pub(super) fn wake_sim() {
    if let Some(shell) = SHELL.get().and_then(|shell| shell.as_ref().ok()) {
        shell.sim_wake.wake();
    }
}

extern "C" fn frame_callback(frame_time_nanos: i64, _data: *mut core::ffi::c_void) {
    FRAME_TIME_NS.store(frame_time_nanos, Ordering::Relaxed);
}

// Order is shared with ResultSlot in the Android UI.
const ENTRANCE: usize = 4;
const RESULT_SURFACES: usize = ENTRANCE + 2;
