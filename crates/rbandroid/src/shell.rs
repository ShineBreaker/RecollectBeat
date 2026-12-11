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
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use log::{error, info, warn};
use ndk::looper::{FdEvent, ThreadLooper};
use ndk::native_window::NativeWindow;
use ndk_sys::{AChoreographer, AChoreographer_getInstance, AChoreographer_postFrameCallback64};
use rbaudio::Pcm;
use rbrender::{animation::Role, Renderer};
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
    /// Note object scale (renderer-only, never judgement).
    SetObjectScale(f32),
    SetCaptionLayout(f32, f32),
    /// Classic vs flat simultaneous-press ring.
    SetMultiFxClassic(bool),
    SetHitStyles([bool; 2]),
    SetBackgroundStyle(u32),
    SetFrameStyle(u32),
    /// Lane-guide beams announcing incoming objects per judgement slot.
    SetLaneGuide(bool),
    /// Procedural playfield decor (lane dividers, outer border, hit-zone tint, entry lines).
    SetPlayfieldDecor(bool),
    /// Switch of the bigbang HUD shake (the arcade's customize page 4 option).
    SetBigbangShake(bool),
    SetBeam {
        enabled: bool,
        color: [f32; 3],
    },
    /// Decoded note/judgement skin; applies immediately and to every future presenter.
    SetSkin(Box<crate::skin::DecodedSkin>),
    Animations(Arc<rbrender::animation::AnimationAssets>),
    /// Build the full debug snapshot on the render thread (it owns the session and the
    /// presenter) and send it back over the attached channel.
    DebugDump(Sender<String>),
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
    /// Presentation toggle for the opponent half; dual play forces it on (session).
    pub show_opponent: bool,
    /// AutoPlay: the engine judges both halves perfectly; no records are persisted.
    pub autoplay: bool,
    /// Judgement rectangle scale in percent (50..=150), a load-time play option.
    pub judge_area_percent: u16,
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
static ANIMATIONS: Mutex<Option<Arc<rbrender::animation::AnimationAssets>>> = Mutex::new(None);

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
            caption_layout: (1.0, 0.5),
            multi_fx_classic: false,
            alternate_hits: [false; 2],
            background_style: 0,
            frame_style: 0,
            lane_guide: true,
            playfield_decor: true,
            bigbang_shake: true,
            beam_enabled: true,
            beam_color: [1.0, 0.78, 0.20],
        }
    }
}

#[derive(Clone, Copy)]
pub struct VisualConfig {
    pub object_scale: f32,
    pub caption_layout: (f32, f32),
    pub multi_fx_classic: bool,
    pub alternate_hits: [bool; 2],
    pub background_style: u32,
    pub frame_style: u32,
    pub lane_guide: bool,
    pub playfield_decor: bool,
    /// Bigbang HUD shake; off keeps the HUD at rest.
    pub bigbang_shake: bool,
    pub beam_enabled: bool,
    pub beam_color: [f32; 3],
}

static VISUAL_CONFIG: Mutex<VisualConfig> = Mutex::new(VisualConfig {
    object_scale: 1.0,
    caption_layout: (1.0, 0.5),
    multi_fx_classic: false,
    alternate_hits: [false; 2],
    background_style: 0,
    frame_style: 0,
    lane_guide: true,
    playfield_decor: true,
    bigbang_shake: true,
    beam_enabled: true,
    beam_color: [1.0, 0.78, 0.20],
});
// Note: field order above matches the struct declaration; both mirror `VisualConfig::default()`.

fn install_visual_config(presenter: &mut Presenter) {
    let config = VISUAL_CONFIG.lock().map(|guard| *guard).unwrap_or_default();
    presenter.renderer.set_object_scale(config.object_scale);
    presenter
        .renderer
        .set_caption_layout(config.caption_layout.0, config.caption_layout.1);
    presenter
        .renderer
        .set_multi_fx_classic(config.multi_fx_classic);
    presenter.renderer.set_lane_guide(config.lane_guide);
    presenter
        .renderer
        .set_playfield_decor(config.playfield_decor);
    presenter.renderer.set_bigbang_shake(config.bigbang_shake);
    // The judgement-rectangle highlight belongs to the decor switch in this client; the
    // renderer keeps it a separate flag so the web viewer can leave it off.
    presenter
        .renderer
        .set_judge_area_overlay(config.playfield_decor);
    let [lower, upper] = config.alternate_hits;
    presenter.renderer.set_hit_styles(lower, upper);
    presenter
        .renderer
        .set_background_style(config.background_style);
    presenter.renderer.set_frame_style(config.frame_style);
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
static FRAME_TIME_NS: AtomicI64 = AtomicI64::new(-1);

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

extern "C" fn frame_callback(frame_time_nanos: i64, _data: *mut core::ffi::c_void) {
    FRAME_TIME_NS.store(frame_time_nanos, Ordering::Relaxed);
}

// Order is shared with ResultSlot in the Android UI.
const ENTRANCE: usize = 4;
const RESULT_SURFACES: usize = ENTRANCE + 2;

/// What the render thread currently presents to. Dropped before the window reference is released.
struct Presenter {
    movies: [Option<(rbrender::MovieSurface, NativeWindow)>; RESULT_SURFACES],
    movie_failed: [bool; RESULT_SURFACES],
    instance: wgpu::Instance,
    renderer: Renderer,
    window: NativeWindow,
    width: u32,
    height: u32,
    /// A choreographer callback is outstanding; none is posted until it fires.
    posted: bool,
}

/// The caller must keep an acquired native window alive until the returned surface drops.
unsafe fn window_surface(
    instance: &wgpu::Instance,
    window: &NativeWindow,
) -> Result<wgpu::Surface<'static>, String> {
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Android(
            wgpu::rwh::AndroidDisplayHandle::new(),
        )),
        raw_window_handle: wgpu::rwh::RawWindowHandle::AndroidNdk(
            wgpu::rwh::AndroidNdkWindowHandle::new(window.ptr().cast()),
        ),
    };
    unsafe { instance.create_surface_unsafe(target) }.map_err(|e| format!("surface: {e}"))
}

/// Visible cards share the menu GPU and the cabinet's 80-step clock (K188).
/// The surface must drop before its native window.
struct CardWindow {
    movie: Option<rbrender::MovieSurface>,
    window: NativeWindow,
    role: Role,
    playing: bool,
    origin: u128,
    last: Option<(i32, u32, u32)>,
}
impl CardWindow {
    fn new(window: NativeWindow, role: Role, playing: bool, origin: u128) -> Self {
        Self {
            movie: None,
            window,
            role,
            playing,
            origin,
            last: None,
        }
    }

    fn reset(&mut self) {
        self.movie = None;
        self.last = None;
    }

    fn present(&mut self, p: &Presenter, frame_time: u128) -> Result<(), String> {
        let w = self.window.width().max(1) as u32;
        let h = self.window.height().max(1) as u32;
        let tick = (frame_time.saturating_sub(self.origin) * 60 / 1_000_000_000)
            .min(i32::MAX as u128) as i32;
        let step = if matches!(self.role, Role::CardSelect | Role::SelectDifficultyLight) {
            tick
        } else if self.playing {
            tick % 80
        } else {
            0
        };
        if self.last == Some((step, w, h)) {
            return Ok(());
        }
        if self.movie.is_none() {
            let surface = unsafe { window_surface(&p.instance, &self.window) }?;
            self.movie = Some(rbrender::MovieSurface::new(&p.renderer, surface, w, h)?);
        }
        if let Some(movie) = self.movie.as_mut() {
            // Static cards also retry a missed acquisition on the next vsync.
            if movie.present(
                &p.renderer,
                self.role,
                step,
                w,
                h,
                rbviewer_core::Difficulty::Basic,
            )? {
                self.last = Some((step, w, h));
            }
        }
        Ok(())
    }
}

impl Presenter {
    fn new(window: NativeWindow) -> Result<Presenter, String> {
        let width = window.width().max(1) as u32;
        let height = window.height().max(1) as u32;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        // The renderer is dropped before its acquired native window.
        let surface = unsafe { window_surface(&instance, &window) }?;
        let mut renderer =
            Renderer::new(&instance, surface, width, height).map_err(|e| e.to_string())?;
        // Width-first fit centres the field when vertical slack remains (typical portrait
        // phones) and falls back to a bottom-aligned crop when the field overflows, so the
        // local judgement line is never cut off in either case. Touch conversion in
        // session.rs uses the same inverse mapping.
        renderer.set_fit(rbviewer_core::layout::Fit::WidthFirst);
        info!(
            "presenter ready: {} on {}x{}",
            renderer.backend(),
            width,
            height
        );
        Ok(Presenter {
            movies: std::array::from_fn(|_| None),
            movie_failed: [false; RESULT_SURFACES],
            instance,
            renderer,
            window,
            width,
            height,
            posted: false,
        })
    }

    fn set_result_surface(&mut self, slot: usize, window: Option<&NativeWindow>) {
        self.movies[slot] = None;
        let Some(window) = window else { return };
        // The tuple owns a window reference and drops its surface first.
        let result = unsafe { window_surface(&self.instance, window) }.and_then(|surface| {
            rbrender::MovieSurface::new(
                &self.renderer,
                surface,
                window.width().max(1) as u32,
                window.height().max(1) as u32,
            )
        });
        match result {
            Ok(movie) => {
                self.movies[slot] = Some((movie, window.clone()));
                self.movie_failed[slot] = false;
            }
            Err(e) => {
                self.movie_failed[slot] = true;
                error!("result surface: {e}");
            }
        }
    }

    fn attach_session(&mut self, session: &mut Session) {
        let (width, height) = self.size();
        session.set_surface(width, height);
        // BASIC/MEDIUM have only the outer two rings (docs/ui-design.md).
        let rings = match session.difficulty() {
            "b" | "m" => vec![128.0, 640.0],
            _ => vec![128.0, 384.0, 640.0],
        };
        self.renderer.set_ring_xs(rings);
        self.renderer.set_player_side(session.player_side());
    }

    fn post_frame(&mut self, choreographer: *mut AChoreographer) {
        if self.posted {
            return;
        }
        // SAFETY: `choreographer` is the process-lifetime instance obtained on this thread; the
        // callback only publishes the frame timestamp and reads no pointer state.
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
    // Serial of the load the rendered session belongs to (0: none loaded in this process).
    let mut session_serial = 0u64;
    let mut card: Option<(i64, Presenter)> = None;
    let mut plates = std::collections::BTreeMap::<i64, CardWindow>::new();
    let mut result_windows: [Option<(i64, NativeWindow)>; RESULT_SURFACES] =
        std::array::from_fn(|_| None);
    loop {
        match presenter.as_mut().or_else(|| card.as_mut().map(|(_, p)| p)) {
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
                            if let Some(asset) =
                                ANIMATIONS.lock().ok().and_then(|guard| guard.clone())
                            {
                                if let Err(message) =
                                    current.renderer.set_animation_layers(&asset, |role| {
                                        !Role::MENU_MOVIES.contains(&role)
                                    })
                                {
                                    error!("animation rejected: {message}");
                                }
                            }
                            install_visual_config(&mut current);
                            for (i, entry) in result_windows.iter().enumerate() {
                                current.set_result_surface(i, entry.as_ref().map(|(_, w)| w));
                            }
                            Some(current)
                        }
                        Err(message) => {
                            error!("presenter failed: {message}");
                            None
                        }
                    };
                    if let (Some(current), Some(active)) = (presenter.as_mut(), session.as_mut()) {
                        current.attach_session(active);
                    }
                }
                Ok(Command::SetCardSurface {
                    id,
                    slot: -1,
                    window,
                    ..
                }) => {
                    if let Some(window) = window {
                        let assets = ANIMATIONS.lock().ok().and_then(|guard| guard.clone());
                        match Presenter::new(window).and_then(|mut p| {
                            p.renderer.enable_transparent_surface()?;
                            if let Some(assets) = assets {
                                p.renderer.set_animation_layers(&assets, |role| {
                                    Role::MENU_MOVIES.contains(&role)
                                })?;
                            }
                            Ok(p)
                        }) {
                            Ok(p) => card = Some((id, p)),
                            Err(e) => {
                                error!("menu renderer: {e}");
                                card = None;
                            }
                        }
                    } else if card.as_ref().is_some_and(|(active, _)| *active == id) {
                        card = None;
                    } else {
                        continue;
                    }
                    for plate in plates.values_mut() {
                        plate.reset();
                    }
                }
                Ok(Command::SetCardSurface {
                    id,
                    slot,
                    playing,
                    window,
                    origin,
                }) => {
                    if let Some(window) = window {
                        if let Some(&role) = Role::MENU_MOVIES.get(slot as usize) {
                            plates.insert(id, CardWindow::new(window, role, playing, origin));
                        }
                    } else {
                        plates.remove(&id);
                    }
                }
                Ok(Command::SetResultSurface(slot, owner, window)) => {
                    let Some(entry) = result_windows.get_mut(slot) else {
                        continue;
                    };
                    if window.is_none() && !entry.as_ref().is_some_and(|(id, _)| *id == owner) {
                        continue;
                    }
                    *entry = window.map(|w| (owner, w));
                    if let Some(current) = presenter.as_mut() {
                        current.set_result_surface(slot, entry.as_ref().map(|(_, w)| w));
                    }
                }
                Ok(Command::SkipResultEntrance) => {
                    if let Some(active) = session.as_mut() {
                        active.skip_result_entrance(monotonic.now_ns());
                    }
                }
                Ok(Command::SetSurface(None)) => {
                    if presenter.take().is_some() {
                        info!("surface released");
                    }
                }
                Ok(Command::LoadSong(load)) => {
                    let LoadSong {
                        serial,
                        loaded,
                        record_path,
                        other_record,
                        collection_enabled,
                        player_side,
                        hi_speed,
                        gauge_mode,
                        show_opponent,
                        autoplay,
                        judge_area_percent,
                        pcm,
                    } = *load;
                    if let Some(active) = session.as_mut() {
                        active.stop();
                    }
                    // From here on the snapshots describe this load, whether a session comes
                    // out of it or not: the previous session is already back in Ready.
                    session_serial = serial;
                    let ready_frames = ANIMATIONS
                        .lock()
                        .ok()
                        .and_then(|assets| {
                            assets
                                .as_ref()?
                                .get(&rbrender::animation::Role::Ready)
                                .map(|ready| ready.animation.frame_count() as i32)
                        })
                        .unwrap_or(rbviewer_core::playback::BUILTIN_READY_FRAMES);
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
                    match Session::with_audio_gauge(
                        loaded,
                        player_side,
                        hi_speed,
                        gauge_mode,
                        show_opponent,
                        autoplay,
                        judge_area_percent,
                        ready_frames,
                        |lead| audio::sink_for(pcm, lead, sfx_bank()),
                    ) {
                        Ok(mut fresh) => {
                            fresh.load_collection(
                                record_path,
                                other_record.as_deref(),
                                collection_enabled,
                            );
                            fresh.set_sfx_config(sfx_config());
                            if let Some(current) = presenter.as_mut() {
                                current.attach_session(&mut fresh);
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
                Ok(Command::SetCaptionLayout(scale, position)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.caption_layout = (scale, position);
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_caption_layout(scale, position);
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
                Ok(Command::SetHitStyles(styles)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.alternate_hits = styles;
                    }
                    if let Some(current) = presenter.as_mut() {
                        let [lower, upper] = styles;
                        current.renderer.set_hit_styles(lower, upper);
                    }
                }
                Ok(Command::SetBackgroundStyle(style)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.background_style = style;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_background_style(style);
                    }
                }
                Ok(Command::SetFrameStyle(style)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.frame_style = style;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_frame_style(style);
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
                Ok(Command::SetPlayfieldDecor(enabled)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.playfield_decor = enabled;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_playfield_decor(enabled);
                        current.renderer.set_judge_area_overlay(enabled);
                    }
                }
                Ok(Command::SetBigbangShake(enabled)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.bigbang_shake = enabled;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_bigbang_shake(enabled);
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
                Ok(Command::Animations(asset)) => {
                    if let Some(current) = presenter.as_mut() {
                        if let Err(message) = current
                            .renderer
                            .set_animation_layers(&asset, |role| !Role::MENU_MOVIES.contains(&role))
                        {
                            error!("animation rejected: {message}");
                            continue;
                        }
                    }
                    if let Some((_, p)) = card.as_mut() {
                        if let Err(e) = p
                            .renderer
                            .set_animation_layers(&asset, |role| Role::MENU_MOVIES.contains(&role))
                        {
                            error!("selection animation rejected: {e}");
                        }
                        for plate in plates.values_mut() {
                            plate.reset();
                        }
                    }
                    if let Ok(mut guard) = ANIMATIONS.lock() {
                        *guard = Some(asset);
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
                            "alternate_hits": visual.alternate_hits,
                            "background_style": visual.background_style,
                            "frame_style": visual.frame_style,
                            "lane_guide": visual.lane_guide,
                            "playfield_decor": visual.playfield_decor,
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

        if let Ok(frame_time) = u128::try_from(FRAME_TIME_NS.swap(-1, Ordering::Relaxed)) {
            if let Some((_, p)) = card.as_mut() {
                p.posted = false;
                plates.retain(|_, plate| match plate.present(p, frame_time) {
                    Ok(()) => true,
                    Err(e) => {
                        error!("menu movie: {e}");
                        false
                    }
                });
            }
            if let (Some(current), Some(active)) = (presenter.as_mut(), session.as_mut()) {
                current.posted = false;
                let (width, height) = current.size();
                active.set_surface(width, height);
                // Frame time and DAC anchors share CLOCK_MONOTONIC. Sampling the
                // looper after dispatch can cross a 60 Hz boundary (K153).
                active.advance(frame_time);
                let scene = active.scene();
                let rows = scene.score_readouts[0]
                    .map_or((false, false), |v| current.renderer.score_rows(v.unbroken));
                current.render(Some(&scene), active.shows_opponent());
                let mut available = [false; ENTRANCE];
                let mut entrance_frames = 0;
                if let Some((rank, tick)) = active.result_animation(frame_time) {
                    let (title, entrance) = if active.result_is_clear() {
                        (Role::ResultClearTitle, Role::ResultClearEntrance)
                    } else {
                        (Role::ResultFailedTitle, Role::ResultFailedEntrance)
                    };
                    let roles = [
                        Role::RESULT_RANKS[rank],
                        Role::NewRecord,
                        title,
                        Role::RESULT_RANKS[active.opponent_result_rank()],
                        entrance,
                        Role::ResultDifficultyLight,
                    ];
                    for (slot, role) in roles.into_iter().enumerate() {
                        if current.movie_failed[slot] || !current.renderer.has_animation(role) {
                            continue;
                        }
                        let frame = if slot == ENTRANCE {
                            entrance_frames = current.renderer.animation_frames(role);
                            active.result_entrance_tick(tick, entrance_frames)
                        } else {
                            tick
                        };
                        if let Some((movie, window)) = current.movies[slot].as_mut() {
                            if let Err(e) = movie.present(
                                &current.renderer,
                                role,
                                frame,
                                window.width().max(1) as u32,
                                window.height().max(1) as u32,
                                scene.difficulty,
                            ) {
                                error!("result movie {slot}: {e}");
                                current.movie_failed[slot] = true;
                                current.movies[slot] = None;
                                if slot == ENTRANCE {
                                    entrance_frames = 0;
                                }
                                continue;
                            }
                        }
                        if let Some(flag) = available.get_mut(slot) {
                            *flag = true;
                        }
                    }
                }
                if let Ok(mut guard) = state.lock() {
                    *guard = active.state_json_for_field(
                        session_serial,
                        current.renderer.draws_judge_counts(),
                        rows,
                        available,
                        entrance_frames,
                        |grade| current.renderer.draws_caption(grade),
                    );
                }
            } else if let Some(current) = presenter.as_mut() {
                current.posted = false;
                current.render(None, false);
            }
        }
    }
}
