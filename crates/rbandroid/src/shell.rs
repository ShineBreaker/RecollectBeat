//! The render thread and the command channel that reaches it from JNI.
//!
//! The thread runs an `ALooper` so choreographer vsync and shell commands wake the same poll.
//! Commands travel over a bounded channel, and the looper handle wakes the render thread. The
//! thread owns the presenter (surface + renderer) and the play session; nothing else touches them.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use log::{error, info, warn};
use ndk::looper::{ForeignLooper, ThreadLooper};
use ndk::native_window::NativeWindow;
use ndk_sys::{AChoreographer, AChoreographer_getInstance, AChoreographer_postFrameCallback64};
use rbaudio::Pcm;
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
use crate::session::{self, AutoPlay, Phase, Session};
use crate::skin::hud::{Gauge, Gauges, Motion};
use crate::skin::{AnimationSource, SkinSource};
use crate::song::LoadedSong;

mod presenter;
mod render_thread;
use presenter::Presenter;

/// Control message from the Java thread to the render thread.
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
    /// was decoded on the calling thread; the audio sink is opened here, on the render thread,
    /// because the output stream never leaves it.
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
    /// Build the full debug snapshot on the render thread (it owns the session and the
    /// presenter) and send it back over the attached channel.
    DebugDump(SyncSender<String>),
    RunReport(u64, u64, SyncSender<String>),
}

/// Payload of [`Command::LoadSong`].
pub struct LoadSong {
    /// Number handed out by [`next_session_serial`]; every HUD snapshot written after this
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
    pub replay_trace: Option<rbviewer_core::replay::InputTrace>,
    pub pcm: Option<Arc<Pcm>>,
}

/// Only the render thread publishes here; JNI copies the frame before touching Java memory.
static HUD_FRAME: Mutex<Option<rbviewer_core::hud::HudFrame>> = Mutex::new(None);

pub fn hud_frame() -> Option<rbviewer_core::hud::HudFrame> {
    *HUD_FRAME.lock().ok()?
}

/// The field's GPU swap can be deferred, but the client must see the new gauge table as
/// soon as nativeLoadAnimations returns (even when it contains no gauge roles).
static HUD_GAUGES: std::sync::LazyLock<Mutex<Gauges>> = std::sync::LazyLock::new(Mutex::default);

pub(crate) fn install_animations(mut source: AnimationSource) -> bool {
    let next = Gauges::take_from(&mut source);
    // Serialize concurrent loads in command order. The render thread never takes this lock.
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

/// Latest low-frequency state, written by the render thread and read by `nativeState`.
pub type StateCell = Arc<Mutex<String>>;

/// State JSON is polled at 20 Hz. Building the full JSON at most every 20 ms keeps it fresh
/// for that poll while avoiding a string, several vectors and a chart-wide count on every
/// display frame.
const HUD_STATE_REFRESH_NS: u128 = 20_000_000;

/// Handle the JNI bridge uses to reach the render thread.
struct Shell {
    tx: SyncSender<Command>,
    wake: ForeignLooper,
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

/// Live-applies tilted-track perspective settings on the render thread.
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
fn deferred_phase(session: Option<&Session>) -> Option<Phase> {
    let phase = session.map(Session::phase)?;
    matches!(phase, Phase::Playing).then_some(phase)
}

/// Set from the choreographer callback (same thread, inside the poll); the loop renders on it.
static FRAME_TIME_NS: AtomicI64 = AtomicI64::new(-1);

/// Starts the render thread once per process. Later calls are no-ops.
pub fn init() -> Result<(), String> {
    match SHELL.get_or_init(initialize_shell) {
        Ok(_) => Ok(()),
        Err(error) => Err(error.clone()),
    }
}

fn initialize_shell() -> Result<Shell, String> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1024);
    let (wake_tx, wake_rx) = std::sync::mpsc::sync_channel(1);
    let state = Arc::new(Mutex::new(String::from("{\"phase\":\"ready\"}")));
    thread::Builder::new()
        .name("rb-render".into())
        .spawn({
            let state = Arc::clone(&state);
            move || {
                let looper = ThreadLooper::prepare();
                if wake_tx.send(looper.as_foreign().clone()).is_ok() {
                    render_thread::run(rx, state, looper);
                }
            }
        })
        .map_err(|error| format!("spawn render thread: {error}"))?;
    let wake = wake_rx
        .recv_timeout(Duration::from_secs(5))
        .map_err(|error| format!("render thread did not initialize: {error}"))?;
    Ok(Shell { tx, wake, state })
}

/// Monotonic count of song loads, started at 1 so that 0 never names a load.
static SESSION_SERIAL: AtomicU64 = AtomicU64::new(0);

/// Reserve the serial of the load about to be sent with [`Command::LoadSong`].
pub fn next_session_serial() -> u64 {
    SESSION_SERIAL.fetch_add(1, Ordering::Relaxed) + 1
}

/// Latest HUD snapshot as JSON; empty object before `init`.
pub fn state_json() -> String {
    SHELL
        .get()
        .and_then(|shell| shell.as_ref().ok())
        .and_then(|shell| shell.state.lock().ok().map(|guard| guard.clone()))
        .unwrap_or_else(|| "{}".to_owned())
}

/// Full debug snapshot: session scene + renderer diagnostics, built on the render thread.
/// Blocks the caller for at most two seconds; a missing render thread yields an error object.
pub fn debug_json() -> String {
    request_snapshot(Command::DebugDump)
}

pub fn request_snapshot(command: impl FnOnce(SyncSender<String>) -> Command) -> String {
    if SHELL.get().and_then(|shell| shell.as_ref().ok()).is_none() {
        return "{\"error\":\"nativeInit was not called\"}".to_owned();
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    if !send(command(tx)) {
        return "{\"error\":\"render thread unreachable\"}".to_owned();
    }
    match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(dump) => dump,
        Err(_) => "{\"error\":\"render thread did not answer in time\"}".to_owned(),
    }
}

/// Queues a command and wakes the render thread. Returns `false` if it could not be delivered.
pub fn send(command: Command) -> bool {
    let Some(shell) = SHELL.get().and_then(|shell| shell.as_ref().ok()) else {
        warn!("nativeInit is unavailable; command dropped");
        return false;
    };
    if shell.tx.send(command).is_err() {
        error!("render thread is gone; command dropped");
        return false;
    }
    shell.wake.wake();
    true
}

extern "C" fn frame_callback(frame_time_nanos: i64, _data: *mut core::ffi::c_void) {
    FRAME_TIME_NS.store(frame_time_nanos, Ordering::Relaxed);
}

// Order is shared with ResultSlot in the Android UI.
const ENTRANCE: usize = 4;
const RESULT_SURFACES: usize = ENTRANCE + 2;
