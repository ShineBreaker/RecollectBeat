//! The render thread and the command channel that reaches it from JNI.
//!
//! The thread runs an `ALooper` so both wake-ups arrive as fd events on one poll: the
//! choreographer's vsync dispatch and the shell's wake pipe. Commands themselves travel over a
//! channel; the pipe only breaks the poll. The thread owns the presenter (surface + renderer) and
//! the play session; nothing else touches them.

use std::fs::File;
use std::io::{pipe, Read, Write};
use std::mem::ManuallyDrop;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use log::{error, info, warn};
use ndk::looper::{FdEvent, ThreadLooper};
use ndk::native_window::NativeWindow;
use ndk_sys::{AChoreographer, AChoreographer_getInstance, AChoreographer_postFrameCallback64};
use rbaudio::Pcm;
use rbrender::Renderer;
use rbtime::{MonotonicClock, SystemMonotonic};
use rbviewer_core::Scene;

use crate::audio;
use crate::input::RawTouch;
use crate::session::{self, Session};
use crate::skin::DecodedSkin;
use crate::song::LoadedSong;

/// Control message from the Java thread to the render thread.
pub enum Command {
    /// Present to this window from now on; `None` releases the current one (surface destroyed).
    SetSurface(Option<NativeWindow>),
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
    /// Note object scale (renderer-only, never judgement).
    SetObjectScale(f32),
    /// Classic vs flat simultaneous-press ring.
    SetMultiFxClassic(bool),
    /// Lane-guide beams announcing incoming objects per judgement slot.
    SetLaneGuide(bool),
    SetBeam {
        enabled: bool,
        color: [f32; 3],
    },
    /// Decoded note/judgement skin; applies immediately and to every future presenter.
    SetSkin(Box<crate::skin::DecodedSkin>),
    /// Build the full debug snapshot on the render thread (it owns the session and the
    /// presenter) and send it back over the attached channel.
    DebugDump(Sender<String>),
}

/// Payload of [`Command::LoadSong`].
pub struct LoadSong {
    pub loaded: LoadedSong,
    pub player_side: u8,
    pub hi_speed: f32,
    pub pcm: Option<Arc<Pcm>>,
}

/// Latest HUD snapshot, written by the render thread and read by `nativeState()`.
pub type StateCell = Arc<Mutex<String>>;

/// Handle the JNI bridge uses to reach the render thread.
struct Shell {
    tx: Sender<Command>,
    /// Write end of the wake pipe; the render looper drains the read end.
    wake: File,
    state: StateCell,
}

static SHELL: OnceLock<Shell> = OnceLock::new();

/// Latest decoded skin, applied to the presenter and to any presenter built later
/// (surface rotation/recreation rebuilds the renderer). Written once at startup in practice.
static SKIN: Mutex<Option<Arc<DecodedSkin>>> = Mutex::new(None);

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
            multi_fx_classic: false,
            lane_guide: true,
            beam_enabled: true,
            beam_color: [1.0, 0.78, 0.20],
        }
    }
}

#[derive(Clone, Copy)]
pub struct VisualConfig {
    pub object_scale: f32,
    pub multi_fx_classic: bool,
    pub lane_guide: bool,
    pub beam_enabled: bool,
    pub beam_color: [f32; 3],
}

static VISUAL_CONFIG: Mutex<VisualConfig> = Mutex::new(VisualConfig {
    object_scale: 1.0,
    multi_fx_classic: false,
    lane_guide: true,
    beam_enabled: true,
    beam_color: [1.0, 0.78, 0.20],
});
// Note: field order above matches the struct declaration; both mirror `VisualConfig::default()`.

fn install_visual_config(presenter: &mut Presenter) {
    let config = VISUAL_CONFIG.lock().map(|guard| *guard).unwrap_or_default();
    presenter.renderer.set_object_scale(config.object_scale);
    presenter
        .renderer
        .set_multi_fx_classic(config.multi_fx_classic);
    presenter.renderer.set_lane_guide(config.lane_guide);
}

fn install_skin(presenter: &mut Presenter) {
    let skin = SKIN.lock().ok().and_then(|guard| guard.clone());
    if let Some(skin) = skin {
        match presenter.renderer.set_skin(
            &skin.manifest_json,
            &skin.pixels,
            skin.width,
            skin.height,
        ) {
            Ok(summary) => info!("skin installed: {summary}"),
            Err(message) => error!("skin rejected: {message}"),
        }
    }
}
/// Set from the choreographer callback (same thread, inside the poll); the loop renders on it.
static FRAME_DUE: AtomicBool = AtomicBool::new(false);

/// Starts the render thread once per process. Later calls are no-ops.
pub fn init() {
    if SHELL.get().is_some() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let (wake_read, wake_write) = pipe().expect("wake pipe");
    let state = Arc::new(Mutex::new(String::from("{\"phase\":\"ready\"}")));
    thread::Builder::new()
        .name("rb-render".into())
        .spawn({
            let state = Arc::clone(&state);
            move || run(rx, wake_read.into(), state)
        })
        .expect("spawn render thread");
    let _ = SHELL.set(Shell {
        tx,
        wake: File::from(OwnedFd::from(wake_write)),
        state,
    });
}

/// Latest HUD snapshot as JSON; empty object before `init`.
pub fn state_json() -> String {
    SHELL
        .get()
        .and_then(|shell| shell.state.lock().ok().map(|guard| guard.clone()))
        .unwrap_or_else(|| "{}".to_owned())
}

/// Full debug snapshot: session scene + renderer diagnostics, built on the render thread.
/// Blocks the caller for at most two seconds; a missing render thread yields an error object.
pub fn debug_json() -> String {
    if SHELL.get().is_none() {
        return "{\"error\":\"nativeInit was not called\"}".to_owned();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    if !send(Command::DebugDump(tx)) {
        return "{\"error\":\"render thread unreachable\"}".to_owned();
    }
    match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(dump) => dump,
        Err(_) => "{\"error\":\"render thread did not answer in time\"}".to_owned(),
    }
}

/// Queues a command and wakes the render thread. Returns `false` if it could not be delivered.
pub fn send(command: Command) -> bool {
    let Some(shell) = SHELL.get() else {
        warn!("nativeInit was not called; command dropped");
        return false;
    };
    if shell.tx.send(command).is_err() {
        error!("render thread is gone; command dropped");
        return false;
    }
    // `&File` implements `Write`; the shell is shared, so the fd is never borrowed mutably.
    let byte = [0u8; 1];
    (&shell.wake).write_all(&byte).is_ok()
}

extern "C" fn frame_callback(_frame_time_nanos: i64, _data: *mut core::ffi::c_void) {
    FRAME_DUE.store(true, Ordering::SeqCst);
}

/// What the render thread currently presents to. Dropped before the window reference is released.
struct Presenter {
    renderer: Renderer,
    window: NativeWindow,
    width: u32,
    height: u32,
    /// A choreographer callback is outstanding; none is posted until it fires.
    posted: bool,
}

impl Presenter {
    fn new(window: NativeWindow) -> Result<Presenter, String> {
        let width = window.width().max(1) as u32;
        let height = window.height().max(1) as u32;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        // An `ANativeWindow` carries no display handle, and `ndk::NativeWindow` only implements
        // `HasWindowHandle`; wgpu-core refuses a surface that has no display handle from either
        // the instance or the target, so the Android empty marker is supplied explicitly. SAFETY:
        // the raw window handle must outlive the surface — `Presenter` keeps `window` alive and
        // drops `renderer` first. The surface is claimed for `'static` because the presenter, not
        // a borrow, owns the window.
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Android(
                wgpu::rwh::AndroidDisplayHandle::new(),
            )),
            raw_window_handle: wgpu::rwh::RawWindowHandle::AndroidNdk(
                wgpu::rwh::AndroidNdkWindowHandle::new(window.ptr().cast()),
            ),
        };
        let surface = unsafe { instance.create_surface_unsafe(target) }
            .map_err(|e| format!("surface: {e}"))?;
        let mut renderer =
            Renderer::new(&instance, surface, width, height).map_err(|e| e.to_string())?;
        // Phones are always wider than the 768x1360 field aspect: width-first fit keeps the
        // judgement lines at their measured positions and crops only dead margin.
        renderer.set_fit(rbviewer_core::layout::Fit::WidthFirst);
        info!(
            "presenter ready: {} on {}x{}",
            renderer.backend(),
            width,
            height
        );
        Ok(Presenter {
            renderer,
            window,
            width,
            height,
            posted: false,
        })
    }

    fn post_frame(&mut self, choreographer: *mut AChoreographer) {
        if self.posted {
            return;
        }
        // SAFETY: `choreographer` is the process-lifetime instance obtained on this thread; the
        // callback only flips a static flag and reads no pointer state.
        unsafe {
            AChoreographer_postFrameCallback64(
                choreographer,
                Some(frame_callback),
                std::ptr::null_mut(),
            )
        };
        self.posted = true;
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn render(&mut self, scene: Option<&Scene>, show_opponent: bool) {
        let width = self.window.width().max(1) as u32;
        let height = self.window.height().max(1) as u32;
        if (width, height) != (self.width, self.height) {
            self.renderer.resize(width, height);
            self.width = width;
            self.height = height;
        }
        self.renderer.render(scene, show_opponent);
    }
}

fn run(rx: Receiver<Command>, wake_read: OwnedFd, state: StateCell) {
    let looper = ThreadLooper::prepare();
    looper
        .add_fd_with_callback(wake_read.as_fd(), FdEvent::INPUT, |fd, _| {
            // The pipe is blocking, so read once per event; leftovers re-trigger this callback.
            // `File::from_raw_fd` on a borrowed fd must not close it, hence the `ManuallyDrop`.
            let mut reader = ManuallyDrop::new(unsafe { File::from_raw_fd(fd.as_raw_fd()) });
            let mut sink = [0u8; 16];
            let _ = reader.read(&mut sink);
            true
        })
        .expect("register wake pipe with the render looper");

    // SAFETY: called on a thread that owns a looper; the instance lives for the process.
    let choreographer = unsafe { AChoreographer_getInstance() };
    if choreographer.is_null() {
        // Unreachable on minSdk 31 (API 24+); surfaced rather than unwrapped.
        error!("AChoreographer_getInstance returned null; frames will not be paced");
    }

    let monotonic = SystemMonotonic;
    let mut presenter: Option<Presenter> = None;
    let mut session: Option<Session> = None;
    loop {
        match presenter.as_mut() {
            Some(current) => {
                if !choreographer.is_null() {
                    current.post_frame(choreographer);
                }
                // vsync normally wakes us; the timeout is a watchdog for displays going away.
                let _ = looper.poll_once_timeout(Duration::from_millis(250));
            }
            // Nothing to present: sleep until the shell sends a command.
            None => {
                let _ = looper.poll_once();
            }
        }

        loop {
            match rx.try_recv() {
                Ok(Command::SetSurface(Some(window))) => {
                    presenter = match Presenter::new(window) {
                        Ok(mut current) => {
                            install_skin(&mut current);
                            install_visual_config(&mut current);
                            Some(current)
                        }
                        Err(message) => {
                            error!("presenter failed: {message}");
                            None
                        }
                    };
                    if let (Some(current), Some(active)) = (presenter.as_ref(), session.as_mut()) {
                        let (width, height) = current.size();
                        active.set_surface(width, height);
                    }
                }
                Ok(Command::SetSurface(None)) => {
                    if presenter.take().is_some() {
                        info!("surface released");
                    }
                }
                Ok(Command::LoadSong(load)) => {
                    let LoadSong {
                        loaded,
                        player_side,
                        hi_speed,
                        pcm,
                    } = *load;
                    if let Some(active) = session.as_mut() {
                        active.stop();
                    }
                    let audio = audio::sink_for(pcm, session::LEAD_S, sfx_bank());
                    let audio_file = loaded
                        .audio_path
                        .as_deref()
                        .map_or_else(|| "none".to_owned(), |path| path.display().to_string());
                    info!("loading song: audio {audio_file}");
                    let summary = serde_json::json!({
                        "ok": true,
                        "title": loaded.summary.title,
                        "artist": loaded.summary.artist,
                        "difficulty": loaded.summary.difficulty,
                        "level": loaded.summary.level,
                        "notes": loaded.summary.notes,
                        "duration_s": loaded.summary.duration_s,
                    });
                    // Ring count follows the original difficulty split (docs/ui-design.md):
                    // BASIC/MEDIUM two outer rings, HARD/WHITE HARD all three. The key, not the
                    // level number, decides — community charts carry no reliable ring metadata.
                    let two_ring = matches!(loaded.summary.difficulty.as_str(), "b" | "m");
                    let ring_xs = if two_ring {
                        vec![128.0, 640.0]
                    } else {
                        vec![128.0, 384.0, 640.0]
                    };
                    // Judgement-line palette follows the chart side the player is on: blue-side
                    // solo play turns the lower (local) line blue, red-side keeps it pink. Dual
                    // always runs the versus layout (upper blue / lower pink).
                    let lower_red = player_side != 0;
                    match Session::new(loaded, player_side, hi_speed, audio) {
                        Ok(mut fresh) => {
                            fresh.set_sfx_config(sfx_config());
                            if let Some(current) = presenter.as_mut() {
                                let (width, height) = current.size();
                                fresh.set_surface(width, height);
                                current.renderer.set_ring_xs(ring_xs);
                                current.renderer.set_half_red(false, lower_red);
                            }
                            info!("song loaded: {}", summary);
                            session = Some(fresh);
                        }
                        Err(message) => error!("session failed: {message}"),
                    }
                }
                Ok(Command::Play) => {
                    if let Some(active) = session.as_mut() {
                        active.play(monotonic.now_ns());
                    }
                }
                Ok(Command::Pause) => {
                    if let Some(active) = session.as_mut() {
                        active.pause();
                    }
                }
                Ok(Command::Resume) => {
                    if let Some(active) = session.as_mut() {
                        active.resume(monotonic.now_ns());
                    }
                }
                Ok(Command::Stop) => {
                    if let Some(active) = session.as_mut() {
                        active.stop();
                    }
                }
                Ok(Command::Touch(raw)) => {
                    if let Some(active) = session.as_mut() {
                        active.push_touch(raw);
                    }
                }
                Ok(Command::SetAudioOffsetMs(ms)) => {
                    if let Some(active) = session.as_mut() {
                        active.set_user_offset_ms(ms);
                    }
                }
                Ok(Command::SetObjectScale(scale)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.object_scale = scale;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_object_scale(scale);
                    }
                }
                Ok(Command::SetMultiFxClassic(classic)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.multi_fx_classic = classic;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_multi_fx_classic(classic);
                    }
                }
                Ok(Command::SetLaneGuide(enabled)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.lane_guide = enabled;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_lane_guide(enabled);
                    }
                }
                Ok(Command::SetBeam { enabled, color }) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.beam_enabled = enabled;
                        guard.beam_color = color;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current
                            .renderer
                            .set_beam_color(if enabled { Some(color) } else { None });
                    }
                }
                Ok(Command::SetSfxConfig(config)) => {
                    if let Ok(mut guard) = SFX_CONFIG.lock() {
                        *guard = config;
                    }
                    if let Some(active) = session.as_mut() {
                        active.set_sfx_config(config);
                    }
                }
                Ok(Command::SetSkin(decoded)) => {
                    info!(
                        "skin received: {}x{}, {} px",
                        decoded.width,
                        decoded.height,
                        decoded.pixels.len()
                    );
                    if let Ok(mut guard) = SKIN.lock() {
                        *guard = Some(Arc::new(*decoded));
                    }
                    if let Some(current) = presenter.as_mut() {
                        install_skin(current);
                        // No continuous scene needed: the skin shows at the next frame.
                        current.render(
                            None,
                            session.as_ref().map_or(false, Session::shows_opponent),
                        );
                    }
                }
                Ok(Command::DebugDump(reply)) => {
                    let session_json = session
                        .as_ref()
                        .map_or_else(|| "null".to_owned(), Session::debug_json);
                    let renderer_json = presenter.as_ref().map_or_else(
                        || "null".to_owned(),
                        |current| {
                            let (width, height) = current.size();
                            serde_json::json!({
                                "backend": current.renderer.backend(),
                                "surface_format": current.renderer.surface_format(),
                                "surface_size": [width, height],
                                "diagnostics": serde_json::from_str::<serde_json::Value>(
                                    &current.renderer.diagnostics_json(),
                                )
                                .unwrap_or(serde_json::Value::Null),
                            })
                            .to_string()
                        },
                    );
                    let visual = VISUAL_CONFIG.lock().map(|guard| *guard).unwrap_or_default();
                    let skin_loaded = SKIN.lock().ok().is_some_and(|guard| guard.is_some());
                    let session_value: serde_json::Value =
                        serde_json::from_str(&session_json).unwrap_or(serde_json::Value::Null);
                    let renderer_value: serde_json::Value =
                        serde_json::from_str(&renderer_json).unwrap_or(serde_json::Value::Null);
                    let dump = serde_json::json!({
                        "session": session_value,
                        "renderer": renderer_value,
                        "visual": {
                            "object_scale": visual.object_scale,
                            "multi_fx_classic": visual.multi_fx_classic,
                            "lane_guide": visual.lane_guide,
                        },
                        "skin_loaded": skin_loaded,
                    })
                    .to_string();
                    let _ = reply.send(dump);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    info!("shell dropped; render thread exits");
                    return;
                }
            }
        }

        if FRAME_DUE.swap(false, Ordering::SeqCst) {
            if let (Some(current), Some(active)) = (presenter.as_mut(), session.as_mut()) {
                current.posted = false;
                let (width, height) = current.size();
                active.set_surface(width, height);
                active.advance(monotonic.now_ns());
                current.render(Some(&active.scene()), active.shows_opponent());
                if let Ok(mut guard) = state.lock() {
                    *guard = active.state_json();
                }
            } else if let Some(current) = presenter.as_mut() {
                current.posted = false;
                current.render(None, false);
            }
        }
    }
}
