//! JNI exports matching `object RbPlayer` in player/. Kotlin declares them as instance methods
//! on the singleton, so every entry point receives the singleton as `jobject`.
//!
//! jni 0.22 hands native methods an [`EnvUnowned`]; the usable `Env` is borrowed inside
//! `with_env`, which also catches panics so nothing unwinds into the JVM. Heavy work (audio
//! decoding) happens on the calling thread here; the render thread only receives ready objects.

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::Arc;

use jni::errors::LogContextErrorAndDefault;
use jni::objects::{JByteArray, JObject, JString};
use jni::refs::Global;
use jni::sys::{jboolean, jfloat, jint, jlong, JNI_FALSE, JNI_TRUE};
use jni::{EnvUnowned, Outcome};
use ndk::native_window::NativeWindow;
use ndk_sys::{AInputEvent_release, AMotionEvent_fromJava, ANativeWindow_fromSurface};

/// JVM handle captured at `nativeInit`, for render-thread upcalls into the
/// SoundPool hit-sound player.
static JAVA_VM: std::sync::OnceLock<jni::vm::JavaVM> = std::sync::OnceLock::new();

/// Process-lifetime global reference backing the raw context pointer stored by `ndk-context`.
static ANDROID_CONTEXT_REF: std::sync::OnceLock<Global<JObject<'static>>> =
    std::sync::OnceLock::new();

use crate::input::ffi::decode_motion_event;
use crate::input::OwnedNativeEvent;
use crate::shell::{self, Command};
use crate::skin;
use crate::song;

mod hit;
pub(crate) use hit::queue_hit_via_pool;

/// Song cards and the result screen use the same seven grades.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeRankIndex(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
    basis_points: jint,
) -> jint {
    rbsim::score::ResultRate::from_basis_points(basis_points.clamp(0, 10_000) as u16).rank() as jint
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeCardComplete<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    directory: JString<'local>,
    diff: JString<'local>,
    records: JString<'local>,
    dual: jboolean,
) -> jboolean {
    let Some(records) = java_string(&mut env, &records) else {
        return JNI_FALSE;
    };
    let records = PathBuf::from(records);
    if !records.is_dir() {
        return JNI_FALSE;
    }
    let Some(dir) = java_string(&mut env, &directory) else {
        return JNI_FALSE;
    };
    let Some(diff) = java_string(&mut env, &diff) else {
        return JNI_FALSE;
    };
    let dir = PathBuf::from(dir);
    let result = song::load_dir(&dir, &diff).and_then(|song| {
        let paths = crate::collection::record_paths(&records, &dir, &diff, &song.chart)
            .map_err(|error| error.to_string())?;
        let sides = if dual != JNI_FALSE {
            crate::collection::CollectionPlaySides::Dual
        } else {
            crate::collection::CollectionPlaySides::Single
        };
        crate::collection::card_complete(&paths, &song.chart, sides).map_err(|e| e.to_string())
    });
    if result.unwrap_or(false) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSkillTenths(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
    coefficient: jint,
    score: jint,
    combo: jint,
    units: jint,
    targets: jint,
    launches: jint,
) -> jint {
    rbsim::score::skill_tenths(
        coefficient.clamp(0, i32::from(u16::MAX)) as u16,
        score.max(0) as u32,
        combo.max(0) as u32,
        units.max(0) as u32,
        targets.max(0) as u32,
        launches.max(0) as u32,
    ) as jint
}

/// Reads a Java byte array fully; the skin assets are a few hundred kilobytes, small enough
/// to copy through JNI once at startup. JNI errors and panics become `None`, never an abort.
fn java_bytes(env: &mut EnvUnowned<'_>, array: &jni::objects::JByteArray<'_>) -> Option<Vec<u8>> {
    env.with_env(|env| -> jni::errors::Result<Option<Vec<u8>>> {
        // SAFETY: read-only access (`NoCopyBack`); the array is not mutated by anyone else
        // while this call runs, and only one guard exists at a time.
        let elements = unsafe { array.get_elements(env, jni::objects::ReleaseMode::NoCopyBack)? };
        // `jbyte` is `i8`; the PNG bytes are bit-copied, so reinterpret them.
        Ok(Some(elements.iter().map(|byte| *byte as u8).collect()))
    })
    .resolve_with::<LogContextErrorAndDefault, _>(|| "reading a Java byte array".to_owned())
}

/// Builds a Java string for a value produced outside the env (panics inside are caught by
/// `with_env`). A failed allocation returns null, which the Kotlin declarations accept.
fn json_string<'local, T: serde::Serialize>(
    env: &mut EnvUnowned<'local>,
    value: &T,
) -> JString<'local> {
    let text = serde_json::to_string(value)
        .unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":{e:?}}}"));
    rust_string(env, &text, "building a Java JSON string")
}

fn rust_string<'local>(
    env: &mut EnvUnowned<'local>,
    text: &str,
    context: &'static str,
) -> JString<'local> {
    env.with_env(|env| env.new_string(text))
        .resolve_with::<LogContextErrorAndDefault, _>(|| context.to_owned())
}

fn java_string(env: &mut EnvUnowned<'_>, value: &JString<'_>) -> Option<String> {
    env.with_env(|env| value.try_to_string(env).map(Some))
        .resolve_with::<LogContextErrorAndDefault, _>(|| "reading a Java string".to_owned())
}

fn string_error<'local>(env: &mut EnvUnowned<'local>, message: &str) -> JString<'local> {
    json_string(env, &serde_json::json!({"ok": false, "error": message}))
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSolveLayout<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    input: JString<'local>,
) -> JString<'local> {
    let Some(text) = java_string(&mut env, &input) else {
        return string_error(&mut env, "invalid layout input");
    };
    match rbskin::layout::solve_json(&text) {
        Ok(result) => rust_string(&mut env, &result, "nativeSolveLayout"),
        Err(error) => string_error(&mut env, &error),
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeResolveSkin<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    input: JString<'local>,
) -> JString<'local> {
    let Some(input) = java_string(&mut env, &input) else {
        return string_error(&mut env, "missing skin input");
    };
    match rbskin::resolve_json(&input) {
        Ok(result) => rust_string(&mut env, &result, "returning skin catalog"),
        Err(e) => string_error(&mut env, &e),
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeCompileSkin<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    resolved: JString<'local>,
    root: JString<'local>,
    dest: JString<'local>,
) -> JString<'local> {
    let (Some(resolved), Some(root), Some(dest)) = (
        java_string(&mut env, &resolved),
        java_string(&mut env, &root),
        java_string(&mut env, &dest),
    ) else {
        return string_error(&mut env, "missing skin compiler arguments");
    };
    match skin::compile_into(
        &resolved,
        std::path::Path::new(&root),
        std::path::Path::new(&dest),
    ) {
        Ok(()) => json_string(&mut env, &serde_json::json!({"ok":true})),
        Err(e) => string_error(&mut env, &e),
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeVersion<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
) -> JString<'local> {
    let text = format!("rbandroid {}", env!("CARGO_PKG_VERSION"));
    rust_string(&mut env, &text, "nativeVersion")
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeInit<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    context: JObject<'local>,
) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("RecollectBeat")
            .with_max_level(log::LevelFilter::Info),
    );
    install_panic_hook();
    // cpal's AAudio host reads the Android context through ndk-context; it must be set before
    // any audio device is enumerated.
    let outcome = env
        .with_env(|env| {
            let vm = env.get_java_vm()?;
            let context_ref = env.new_global_ref(context)?;
            let context_raw = context_ref.as_raw();
            // SAFETY: `ANDROID_CONTEXT_REF` keeps the global reference alive for the process
            // lifetime, and `ndk-context` stores only the raw JVM/context pointers.
            if ANDROID_CONTEXT_REF.set(context_ref).is_ok() {
                // SAFETY: `context_raw` belongs to the global reference above and `vm` owns the VM.
                unsafe {
                    ndk_context::initialize_android_context(vm.get_raw().cast(), context_raw.cast())
                };
            }
            let _ = JAVA_VM.set(vm);
            Ok::<_, jni::errors::Error>(())
        })
        .into_outcome();
    match outcome {
        Outcome::Ok(()) => {}
        Outcome::Err(error) => {
            log::error!("nativeInit: {error}");
            return;
        }
        Outcome::Panic(_) => {
            log::error!("nativeInit panicked");
            return;
        }
    }
    if let Err(error) = shell::init() {
        log::error!("nativeInit: {error}");
    }
}

/// Release builds abort on panic, so the default stderr report never reaches logcat.
/// Record the panic location and payload before the process dies; a real-device crash then
/// has a concrete Rust site instead of an unexplained SIGABRT.
fn install_panic_hook() {
    use std::sync::Once;

    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let thread = std::thread::current();
            let thread_name = thread.name().unwrap_or("<unnamed>");
            let location = info.location().map_or_else(
                || "<unknown>".to_owned(),
                |location| {
                    format!(
                        "{}:{}:{}",
                        location.file(),
                        location.line(),
                        location.column()
                    )
                },
            );
            let payload = if let Some(message) = info.payload().downcast_ref::<&str>() {
                (*message).to_owned()
            } else if let Some(message) = info.payload().downcast_ref::<String>() {
                message.clone()
            } else {
                "<non-string panic payload>".to_owned()
            };
            log::error!(
                "rust panic on thread '{thread_name}' at {location}: {payload}\n{}",
                std::backtrace::Backtrace::force_capture()
            );
        }));
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetSurface<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    surface: JObject<'local>,
) {
    shell::send(Command::SetSurface(native_window(env, surface)));
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetSurfaceSize<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    width: jint,
    height: jint,
) {
    shell::send(Command::SetSurfaceSize(
        u32::try_from(width).unwrap_or(0),
        u32::try_from(height).unwrap_or(0),
    ));
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetResultSurface<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    slot: jint,
    owner: jni::sys::jlong,
    surface: JObject<'local>,
) {
    shell::send(Command::SetResultSurface(
        slot as usize,
        owner,
        native_window(env, surface),
    ));
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetCardSurface<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    id: jni::sys::jlong,
    slot: jint,
    playing: jboolean,
    origin: jni::sys::jlong,
    surface: JObject<'local>,
) {
    shell::send(Command::SetCardSurface {
        id,
        slot,
        playing: playing != JNI_FALSE,
        origin: origin.max(0) as u128,
        window: native_window(env, surface),
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSkipResultEntrance(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
) {
    shell::send(Command::SkipResultEntrance);
}

fn native_window<'local>(
    env: EnvUnowned<'local>,
    surface: JObject<'local>,
) -> Option<NativeWindow> {
    if surface.is_null() {
        None
    } else {
        // SAFETY: `surface` is a live android.view.Surface held by Kotlin for the duration of
        // this call; the returned window carries its own reference. The two `-sys` crates each
        // declare their own `JNINativeInterface_`, hence the cast between identical C types.
        let ptr = unsafe {
            ANativeWindow_fromSurface(env.as_raw() as *mut _, surface.as_raw() as *mut _)
        };
        NonNull::new(ptr).map(|ptr| {
            // SAFETY: non-null and acquired by ANativeWindow_fromSurface; we own that reference.
            unsafe { NativeWindow::from_ptr(ptr) }
        })
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeLoadSong<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    dir: JString<'local>,
    difficulty: JString<'local>,
    player_side: jint,
    hi_speed: jfloat,
    records_dir: JString<'local>,
    collection_enabled: jboolean,
    gauge_mode: JString<'local>,
    opponent_opacity_percent: jint,
    autoplay: jboolean,
    judge_area_percent: jint,
    audio_offset_ms: jint,
    vertical_fall: jboolean,
    infinite_just_reflec: jboolean,
    opponent_level: jint,
    opponent_just_reflec: jboolean,
    mods_json: JString<'local>,
) -> JString<'local> {
    let Some(dir) = java_string(&mut env, &dir) else {
        return string_error(&mut env, "invalid directory string");
    };
    let Some(difficulty) = java_string(&mut env, &difficulty) else {
        return string_error(&mut env, "invalid difficulty string");
    };
    let Some(records_dir) = java_string(&mut env, &records_dir) else {
        return string_error(&mut env, "invalid records directory string");
    };
    let Some(gauge_mode) = java_string(&mut env, &gauge_mode) else {
        return string_error(&mut env, "invalid gauge mode string");
    };
    let Some(mods_json) = java_string(&mut env, &mods_json) else {
        return string_error(&mut env, "invalid mods json string");
    };
    let mut mods = match rbsim::Mods::from_json(&mods_json) {
        Ok(mods) => mods,
        Err(error) => return string_error(&mut env, &format!("invalid mods: {error}")),
    };
    if autoplay == JNI_TRUE {
        mods.autoplay = true;
    }
    if vertical_fall == JNI_TRUE {
        mods.straight_fall = true;
    }
    if infinite_just_reflec == JNI_TRUE {
        mods.infinite_just_reflec = true;
    }
    if let Err(error) = mods.validate() {
        return string_error(&mut env, &format!("invalid mods: {error}"));
    }
    let dir = PathBuf::from(dir);
    let records_dir = PathBuf::from(records_dir);
    let reply = enqueue_song(
        dir,
        difficulty,
        records_dir,
        match gauge_mode.as_str() {
            "hard" => rbsim::GaugeMode::Hard,
            _ => rbsim::GaugeMode::Standard,
        },
        player_side,
        hi_speed,
        collection_enabled == JNI_TRUE,
        opponent_opacity_percent,
        autoplay == JNI_TRUE,
        judge_area_percent,
        audio_offset_ms,
        vertical_fall == JNI_TRUE,
        infinite_just_reflec == JNI_TRUE,
        opponent_level,
        opponent_just_reflec == JNI_TRUE,
        mods,
        None,
    )
    .unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error}));
    json_string(&mut env, &reply)
}

#[allow(clippy::too_many_arguments)]
fn enqueue_song(
    dir: PathBuf,
    difficulty: String,
    records_dir: PathBuf,
    gauge_mode: rbsim::GaugeMode,
    player_side: jint,
    hi_speed: f32,
    collection_enabled: bool,
    opponent_opacity_percent: jint,
    autoplay: bool,
    judge_area_percent: jint,
    audio_offset_ms: jint,
    vertical_fall: bool,
    infinite_just_reflec: bool,
    opponent_level: jint,
    opponent_just_reflec: bool,
    mods: rbsim::Mods,
    replay_trace: Option<rbviewer_core::replay::InputTrace>,
) -> Result<serde_json::Value, String> {
    let loaded = song::load_dir(&dir, &difficulty)?;
    let paths = crate::collection::record_paths(&records_dir, &dir, &difficulty, &loaded.chart)
        .map_err(|error| error.to_string())?;
    let player_side = player_side.clamp(0, 2) as u8;
    let record_path = paths[usize::from(player_side)].clone();
    let other_record = (player_side < 2).then(|| paths[usize::from(1 - player_side)].clone());
    let info = rbviewer_core::ChartInfo::from_chart(&loaded.chart)?;
    let serial = shell::next_session_serial();
    let summary = serde_json::json!({
        "ok": true,
        "session": serial,
        "min_bpm": info.min_bpm.round() as i32,
        "max_bpm": info.max_bpm.round() as i32,
        "title": loaded.summary.title,
        "artist": loaded.summary.artist,
        "difficulty": loaded.summary.difficulty,
        "level": loaded.summary.level,
        "notes": loaded.summary.notes,
        "duration_s": loaded.summary.duration_s,
    });
    // Decoding is the slow part and happens here, on the caller's thread.
    let pcm = match loaded.audio_path.as_deref() {
        Some(path) => Some(Arc::new(
            rbaudio::decode_file(path).map_err(|e| format!("audio: {e}"))?,
        )),
        None => None,
    };
    let delivered = shell::send(Command::LoadSong(Box::new(shell::LoadSong {
        serial,
        loaded,
        record_path,
        other_record,
        collection_enabled,
        player_side,
        hi_speed,
        gauge_mode,
        opponent_opacity_percent: opponent_opacity_percent.clamp(0, 100) as u8,
        autoplay,
        judge_area_percent: judge_area_percent.clamp(
            i32::from(rbsim::JUDGE_AREA_MIN_PERCENT),
            i32::from(rbsim::JUDGE_AREA_MAX_PERCENT),
        ) as u16,
        audio_offset_ms: audio_offset_ms.clamp(
            rbviewer_core::AUDIO_OFFSET_MIN_MS,
            rbviewer_core::AUDIO_OFFSET_MAX_MS,
        ),
        vertical_fall,
        infinite_just_reflec,
        opponent_level: opponent_level.clamp(1, 10) as u8,
        opponent_just_reflec,
        mods,
        replay_trace,
        pcm,
    })));
    Ok(if delivered {
        summary
    } else {
        serde_json::json!({"ok": false, "error": "render thread unavailable"})
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeLoadReplay<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    dir: JString<'local>,
    difficulty: JString<'local>,
    records_dir: JString<'local>,
    trace_json: JString<'local>,
) -> JString<'local> {
    let (Some(dir), Some(difficulty), Some(records_dir), Some(trace_json)) = (
        java_string(&mut env, &dir),
        java_string(&mut env, &difficulty),
        java_string(&mut env, &records_dir),
        java_string(&mut env, &trace_json),
    ) else {
        return string_error(&mut env, "invalid replay input");
    };
    let trace: rbviewer_core::replay::InputTrace = match serde_json::from_str(&trace_json) {
        Ok(trace) => trace,
        Err(error) => {
            return string_error(&mut env, &format!("invalid input trace: {error}"));
        }
    };
    let gauge_mode = match trace.gauge_mode.as_str() {
        "hard" => rbsim::GaugeMode::Hard,
        _ => rbsim::GaugeMode::Standard,
    };
    let opacity = if trace.show_opponent {
        i32::from(trace.opponent_opacity_percent.max(1))
    } else {
        0
    };
    let mut mods = match rbsim::Mods::from_snapshot(&trace.mods) {
        Ok(mods) => mods,
        Err(error) => return string_error(&mut env, &format!("invalid mods: {error}")),
    };
    if trace.fall_mode == "vertical" {
        mods.straight_fall = true;
    }
    mods.infinite_just_reflec |= trace.infinite_just_reflec;
    if let Err(error) = mods.validate() {
        return string_error(&mut env, &format!("invalid mods: {error}"));
    }
    let reply = enqueue_song(
        PathBuf::from(dir),
        difficulty,
        PathBuf::from(records_dir),
        gauge_mode,
        i32::from(trace.player_side),
        trace.hi_speed,
        false,
        opacity,
        false,
        i32::from(trace.judge_area_percent),
        0,
        trace.fall_mode == "vertical",
        mods.infinite_just_reflec,
        i32::from(trace.opponent_level),
        trace.opponent_just_reflec,
        mods,
        Some(trace),
    )
    .unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error}));
    json_string(&mut env, &reply)
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativePlay<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
) -> jboolean {
    if shell::send(Command::Play) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

/// Judgement sound volumes in percent (0-100). `hit` drives the graded tap sounds,
/// `correct` the 正解音 JUST accent; zero mutes that layer entirely.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetHitSfxConfig<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    hit_volume: jint,
    correct_volume: jint,
) {
    let pct = |value: jint| (value.clamp(0, 100) as f32) / 100.0;
    shell::send(Command::SetSfxConfig(crate::session::SfxConfig {
        hit_gain: pct(hit_volume),
        correct_gain: pct(correct_volume),
    }));
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetRivalSfx<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    enabled: jboolean,
) {
    shell::send(Command::SetRivalSfx(enabled == JNI_TRUE));
}

/// Note size in renderer scale units plus the profile's step-0 baseline: Android phones send
/// 4/3 + steps * 0.1 around base 4/3; tablets send 1 + steps * 0.1 around base 1.0.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetObjectScale<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    scale: jfloat,
    base: jfloat,
) {
    shell::send(Command::SetObjectScale(scale, base));
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetCaptionLayout<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    scale: jfloat,
    position: jfloat,
) {
    shell::send(Command::SetCaptionLayout(scale, position));
}

/// Lane-guide beams announcing incoming objects at each judgement slot.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetLaneGuide<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    enabled: jboolean,
) {
    shell::send(Command::SetLaneGuide(enabled));
}

/// Judgement-area overlay: corner brackets marking where taps are judged (default off).
/// The procedural field furniture (lane dividers, border, entry lines) is always drawn.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetJudgeAreaOverlay<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    enabled: jboolean,
) {
    shell::send(Command::SetJudgeAreaOverlay(enabled));
}

/// Switch of the bigbang HUD shake (the arcade's customize page 4 option).
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetBigbangShake(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
    enabled: jboolean,
) {
    shell::send(Command::SetBigbangShake(enabled));
}

/// Simultaneous-beam visibility and colour (RGB in 0-255). Hidden when `enabled` is false.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetBeam<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    enabled: jboolean,
    r: jint,
    g: jint,
    b: jint,
) {
    let color = [
        (r.clamp(0, 255) as f32) / 255.0,
        (g.clamp(0, 255) as f32) / 255.0,
        (b.clamp(0, 255) as f32) / 255.0,
    ];
    shell::send(Command::SetBeam { enabled, color });
}

/// Tilted-track perspective settings (`lane_cover_percent` is 0..70, `scene_scale` 0.50..1.25).
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetPerspective<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    enabled: jboolean,
    tilt_deg: jfloat,
    lane_cover_percent: jfloat,
    scene_scale: jfloat,
) {
    let perspective = rbviewer_core::layout::PlayfieldPerspective {
        enabled,
        tilt_deg,
        lane_cover: lane_cover_percent / 100.0,
        scene_scale,
    }
    .sanitized();
    shell::set_perspective(perspective);
}

/// 性能保护档位：0 自动、1 仅跳帧、2 始终极简（`crate::pacer::set_mode` 负责清洗与生效）。
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetPerformanceMode(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
    mode: jint,
) {
    crate::pacer::set_mode(mode);
}

/// 性能统计位域：低 8 位当前降级档位，其余高位为累计主动跳帧数（`crate::pacer::stats`）。
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativePerformanceStats(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
) -> jlong {
    crate::pacer::stats()
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetHitStyles<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    alternate_lower: jboolean,
    alternate_upper: jboolean,
) {
    shell::send(Command::SetHitStyles([alternate_lower, alternate_upper]));
}

/// Selects a stage background package by index (gmbg_00..02); -1 = plain panel.
/// The client only offers indices whose animation is present on the device.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetBackgroundStyle<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    style: jint,
) {
    shell::send(Command::SetBackgroundStyle(style as u32));
}

/// Uploads fullscreen cover art in RGBA8; `null` or non-positive dimensions clear it back to
/// the default night-sky backdrop. Decoding and blurring run on the Android side.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetCoverBackground<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    pixels: jni::objects::JByteArray<'local>,
    width: jint,
    height: jint,
) {
    let data = if width <= 0 || height <= 0 || pixels.as_raw().is_null() {
        None
    } else {
        java_bytes(&mut env, &pixels)
    };
    let (width, height, pixels) = match data {
        Some(bytes) if !bytes.is_empty() => (width as u32, height as u32, bytes),
        _ => (0, 0, Vec::new()),
    };
    shell::send(Command::SetCoverBackground {
        width,
        height,
        pixels: Arc::from(pixels),
    });
}

/// Uploads one behind-notes HUD snapshot as straight RGBA8 pixels (`width * height * 4`).
/// The `id` matches the `id` field of the quad entry sent to `nativeSetHudUnderQuads`.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetHudUnderImage<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    id: jint,
    pixels: JByteArray<'local>,
    width: jint,
    height: jint,
) {
    let data = if width <= 0 || height <= 0 || pixels.as_raw().is_null() {
        None
    } else {
        java_bytes(&mut env, &pixels)
    };
    let (width, height, pixels) = match data {
        Some(bytes) if !bytes.is_empty() => (width as u32, height as u32, bytes),
        _ => (0, 0, Vec::new()),
    };
    shell::send(Command::SetHudUnderImage {
        id: id.max(0) as u32,
        width,
        height,
        pixels: Arc::from(pixels),
    });
}

/// Replaces the normalized screen-space behind-notes HUD quads. Each array entry is
/// `{"id":1,"x":..,"y":..,"w":..,"h":..,"angle":..,"alpha":..}` with top-left normalized
/// `0..1` coordinates; an empty array hides the layer. Invalid JSON keeps the old quads.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetHudUnderQuads<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    json: JString<'local>,
) {
    let Some(text) = java_string(&mut env, &json) else {
        return;
    };
    shell::send(Command::SetHudUnderQuads(text));
}

/// Clears all behind-notes HUD snapshots and quads.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeClearHudUnder<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
) {
    shell::send(Command::ClearHudUnder);
}

/// Background brightness multiplier (`0.0..=1.0`); notes, judge lines and HUD are unaffected.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetBackgroundBrightness<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    brightness: jfloat,
) {
    shell::send(Command::SetBackgroundBrightness(brightness));
}

/// No temporary Java array or JSON on the display path. Reject short buffers before JNI
/// can raise ArrayIndexOutOfBoundsException.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativePollHudFrame<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    words: jni::objects::JIntArray<'local>,
) -> jboolean {
    let Some(frame) = shell::hud_frame() else {
        return JNI_FALSE;
    };
    env.with_env(|env| -> jni::errors::Result<jboolean> {
        if words.len(env)? < rbviewer_core::hud::WORD_COUNT {
            return Ok(JNI_FALSE);
        }
        words.set_region(env, 0, &frame.words())?;
        Ok(JNI_TRUE)
    })
    .resolve_with::<LogContextErrorAndDefault, _>(|| "writing HUD frame".to_owned())
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeHudGaugeInfo<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    role: jint,
) -> JString<'local> {
    let Some((generation, gauge)) = shell::hud_gauge(role) else {
        return JString::default();
    };
    json_string(&mut env, &gauge.info(generation))
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSampleHudGauge<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    role: jint,
    generation: jni::sys::jlong,
    value: jint,
    out: jni::objects::JFloatArray<'local>,
) -> jint {
    let Some((current, gauge)) = shell::hud_gauge(role) else {
        return -1;
    };
    if current != generation {
        return -1;
    }
    let frame = gauge.sample(value);
    env.with_env(|env| -> jni::errors::Result<Option<jint>> {
        if out.len(env)? < frame.len() {
            return Ok(None);
        }
        if !frame.is_empty() {
            out.set_region(env, 0, frame)?;
        }
        Ok(Some((frame.len() / skin::hud::TRIANGLE_FLOATS) as jint))
    })
    .resolve_with::<LogContextErrorAndDefault, _>(|| "writing HUD gauge".to_owned())
    .unwrap_or(-1)
}

/// Black alpha of the semi-transparent stage panel (`0.0..=1.0`).
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetStageOpacity<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    opacity: jfloat,
) {
    shell::send(Command::SetStageOpacity(opacity));
}

/// Selects a stage frame package by index (gmframe_00..05); -1 = no frame overlay.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetFrameStyle<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    style: jint,
) {
    shell::send(Command::SetFrameStyle(style as u32));
}

/// Simultaneous-press ring style: flat gold ring or the classic radiance variant.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetMultiFxClassic<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    classic: jboolean,
) {
    shell::send(Command::SetMultiFxClassic(classic));
}

/// Applies the user's audio-offset calibration (milliseconds, positive = notes arrive later).
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetAudioOffset<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    offset_ms: jint,
) {
    shell::send(Command::SetAudioOffsetMs(offset_ms));
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativePause<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
) {
    shell::send(Command::Pause);
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeResume<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
) {
    shell::send(Command::Resume);
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeStop<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
) {
    shell::send(Command::Stop);
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeState<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
) -> JString<'local> {
    let json = shell::state_json();
    rust_string(&mut env, &json, "nativeState")
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeAnalysis<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    input: JString<'local>,
    mode: jni::sys::jint,
) -> JString<'local> {
    let Some(text) = java_string(&mut env, &input) else {
        return string_error(&mut env, "invalid analysis input");
    };
    let result = match mode {
        1 => rbviewer_core::analysis::profile_json(&text),
        2 => rbviewer_core::analysis::analyze_charts_json(&text),
        _ => rbviewer_core::analysis::analyze_chart_json(&text, "[]"),
    };
    match result {
        Ok(value) => rust_string(&mut env, &value, "nativeAnalysis"),
        Err(error) => string_error(&mut env, &error),
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeVerifyReplay<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    chart: JString<'local>,
    difficulty: JString<'local>,
    trace: JString<'local>,
    expected: JString<'local>,
) -> JString<'local> {
    let (Some(chart), Some(difficulty), Some(trace), Some(expected)) = (
        java_string(&mut env, &chart),
        java_string(&mut env, &difficulty),
        java_string(&mut env, &trace),
        java_string(&mut env, &expected),
    ) else {
        return string_error(&mut env, "invalid replay input");
    };
    match rbviewer_core::replay::verify_replay_json(&chart, &difficulty, &trace, &expected) {
        Ok(value) => rust_string(&mut env, &value, "nativeVerifyReplay"),
        Err(error) => string_error(&mut env, &error),
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeRunReport<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    session: jni::sys::jlong,
    started_ns: jni::sys::jlong,
) -> JString<'local> {
    let json = shell::request_snapshot(|reply| {
        Command::RunReport(session as u64, started_ns as u64, reply)
    });
    rust_string(&mut env, &json, "nativeRunReport")
}

/// Full-fidelity debug snapshot (session scene + renderer diagnostics) as JSON. Blocks up to
/// two seconds while the render thread answers; meant for the debug-mode dump button only.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeDebugJson<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
) -> JString<'local> {
    let json = shell::debug_json();
    rust_string(&mut env, &json, "nativeDebugJson")
}

fn decode_and_queue_skin<'local>(
    env: &mut EnvUnowned<'local>,
    atlas_png: jni::objects::JByteArray<'local>,
    manifest_json: JString<'local>,
    wrap: impl FnOnce(Box<skin::SkinSource>) -> Command,
) -> JString<'local> {
    let Some(png) = java_bytes(env, &atlas_png) else {
        return string_error(env, "invalid atlas byte array");
    };
    let Some(manifest) = java_string(env, &manifest_json) else {
        return string_error(env, "invalid atlas manifest string");
    };
    let reply = match skin::decode_png_rgba(&png, &manifest).and_then(|decoded| {
        let skin::DecodedSkin {
            pixels,
            width,
            height,
            manifest_json,
        } = decoded;
        drop(pixels);
        let (sprites, roles) = rbrender::validate_skin_manifest(&manifest_json, width, height)?;
        Ok((width, height, manifest_json, sprites, roles))
    }) {
        Ok((width, height, manifest_json, sprites, roles)) => {
            let summary = serde_json::json!({
                "ok": true,
                "width": width,
                "height": height,
                "sprites": sprites,
                "roles": roles,
            });
            let source = skin::SkinSource {
                png,
                manifest_json,
                width,
                height,
            };
            if shell::send(wrap(Box::new(source))) {
                summary
            } else {
                serde_json::json!({"ok": false, "error": "render thread unavailable"})
            }
        }
        Err(error) => serde_json::json!({"ok": false, "error": error}),
    };
    json_string(env, &reply)
}

/// Installs the bundled built-in skin atlas (`assets/skin/`) as the permanent fallback base.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetBuiltinSkin<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    atlas_png: jni::objects::JByteArray<'local>,
    manifest_json: JString<'local>,
) -> JString<'local> {
    decode_and_queue_skin(&mut env, atlas_png, manifest_json, Command::SetBuiltinSkin)
}

/// Installs an imported note/judgement skin override above the built-in skin. Returns a JSON
/// status; a rejected skin leaves the active/built-in skin untouched.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetSkin<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    atlas_png: jni::objects::JByteArray<'local>,
    manifest_json: JString<'local>,
) -> JString<'local> {
    decode_and_queue_skin(&mut env, atlas_png, manifest_json, Command::SetSkin)
}

/// Clears any imported skin override so the built-in skin is active directly.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeClearImportedSkin(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
) {
    shell::send(Command::ClearImportedSkin);
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeLoadAnimations<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    directory: JString<'local>,
) -> JString<'local> {
    let Some(directory) = java_string(&mut env, &directory) else {
        return string_error(&mut env, "invalid animation directory string");
    };
    let path = PathBuf::from(directory);
    let result = skin::load_animations(&path).and_then(|loaded| {
        let skin::LoadedAnimations {
            source,
            touch,
            pitch,
            result_layouts,
            warnings,
        } = loaded;
        for warning in &warnings {
            log::warn!("animation load warning: {warning}");
        }
        let count = source.role_count();
        let cards = rbrender::animation::Role::MENU_MOVIES.map(|role| source.contains(role));
        let result_difficulty_light =
            source.contains(rbrender::animation::Role::ResultDifficultyLight);
        if !shell::install_animations(source) {
            return Err("render thread unavailable".into());
        }
        Ok(serde_json::json!({"ok":true, "animation_scenes":count, "warnings":warnings, "result_difficulty_light":result_difficulty_light, "card_select":cards[0], "card_movies":cards, "card_light":rbrender::animation::builtin_card_light().as_slice(),
            "card_touch":touch, "card_pitch":pitch, "result_layouts":result_layouts}))
    });
    let reply = match result {
        Ok(success) => success,
        Err(error) => serde_json::json!({"ok":false, "error":error}),
    };
    json_string(&mut env, &reply)
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeTouch<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    event: JObject<'local>,
) {
    if event.is_null() {
        return;
    }
    let decoded = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let raw =
            // SAFETY: `event` is a live android.view.MotionEvent for the duration of this call.
            unsafe { AMotionEvent_fromJava(env.as_raw() as *mut _, event.as_raw() as *mut _) };
        // SAFETY: `AMotionEvent_fromJava` returns an owned copy (or null) that
        // `AInputEvent_release` must consume exactly once after decoding.
        let owned = unsafe { OwnedNativeEvent::new(raw, AInputEvent_release) };
        let Some(owned) = owned else {
            return Vec::new();
        };
        // SAFETY: `owned` keeps the native copy alive through decoding and releases it on drop,
        // including if decoding unwinds.
        let touches = unsafe { decode_motion_event(owned.as_ptr()) };
        drop(owned);
        touches
    }));
    let Ok(touches) = decoded else {
        log::error!("nativeTouch decode panicked; event dropped");
        return;
    };
    for touch in touches {
        shell::send(Command::Touch(touch));
    }
}
