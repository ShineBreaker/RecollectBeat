//! JNI exports matching `object RbPlayer` in player/. Kotlin declares them as instance methods
//! on the singleton, so every entry point receives the singleton as `jobject`.
//!
//! jni 0.22 hands native methods an [`EnvUnowned`]; the usable `Env` is borrowed inside
//! `with_env`, which also catches panics so nothing unwinds into the JVM. Heavy work (audio
//! decoding) happens on the calling thread here; the render thread only receives ready objects.

use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::Arc;

use jni::objects::{JObject, JObjectArray, JString};
use jni::sys::{jboolean, jfloat, jint, JNI_FALSE, JNI_TRUE};
use jni::{EnvUnowned, Outcome};
use ndk::native_window::NativeWindow;
use ndk_sys::{AMotionEvent_fromJava, ANativeWindow_fromSurface};

use crate::input::ffi::decode_motion_event;
use crate::shell::{self, Command};
use crate::skin;
use crate::song;

/// Song cards and the result screen use the same seven grades (0x1011e6c0).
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
    let records = PathBuf::from(java_string(&mut env, &records));
    if !records.is_dir() {
        return JNI_FALSE;
    }
    let dir = PathBuf::from(java_string(&mut env, &directory));
    let diff = java_string(&mut env, &diff);
    let result = song::load_dir(&dir, &diff).and_then(|song| {
        let paths = crate::collection::record_paths(&records, &dir, &diff, &song.chart);
        crate::collection::card_complete(&paths, &song.chart, dual != JNI_FALSE)
            .map_err(|e| e.to_string())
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
/// to copy through JNI once at startup.
fn java_bytes(env: &mut EnvUnowned<'_>, array: &jni::objects::JByteArray<'_>) -> Vec<u8> {
    let outcome = env
        .with_env(|env| -> jni::errors::Result<Vec<u8>> {
            // SAFETY: read-only access (`NoCopyBack`); the array is not mutated by anyone else
            // while this call runs, and only one guard exists at a time.
            let elements =
                unsafe { array.get_elements(env, jni::objects::ReleaseMode::NoCopyBack)? };
            // `jbyte` is `i8`; the PNG bytes are bit-copied, so reinterpret them.
            Ok(elements.iter().map(|byte| *byte as u8).collect())
        })
        .into_outcome();
    match outcome {
        Outcome::Ok(bytes) => bytes,
        Outcome::Err(error) => panic!("reading a Java byte array failed: {error}"),
        Outcome::Panic(_) => std::process::abort(),
    }
}

/// Builds a Java string for a value produced outside the env (panics inside are caught by
/// `with_env`; a panic payload aborts because nothing may unwind into the JVM).
fn json_string<'local, T: serde::Serialize>(
    env: &mut EnvUnowned<'local>,
    value: &T,
) -> JString<'local> {
    let text = serde_json::to_string(value)
        .unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":{e:?}}}"));
    let outcome = env.with_env(|env| env.new_string(&text)).into_outcome();
    match outcome {
        Outcome::Ok(value) => value,
        Outcome::Err(error) => panic!("new_string failed: {error}"),
        Outcome::Panic(_) => std::process::abort(),
    }
}

fn java_string(env: &mut EnvUnowned<'_>, value: &JString<'_>) -> String {
    let outcome = env.with_env(|env| value.try_to_string(env)).into_outcome();
    match outcome {
        Outcome::Ok(text) => text,
        Outcome::Err(error) => panic!("reading a Java string failed: {error}"),
        Outcome::Panic(_) => std::process::abort(),
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeVersion<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
) -> JString<'local> {
    let text = format!("rbandroid {}", env!("CARGO_PKG_VERSION"));
    let outcome = env.with_env(|env| env.new_string(&text)).into_outcome();
    match outcome {
        Outcome::Ok(value) => value,
        // A Java string cannot be fabricated without the env; OOM here is unrecoverable.
        Outcome::Err(error) => panic!("nativeVersion: new_string failed: {error}"),
        Outcome::Panic(_) => std::process::abort(),
    }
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
    // cpal's AAudio host reads the Android context through ndk-context; it must be set before
    // any audio device is enumerated.
    let outcome = env
        .with_env(|env| {
            let vm = env.get_java_vm()?;
            // SAFETY: the JVM and the context object outlive this process's audio use.
            unsafe {
                ndk_context::initialize_android_context(
                    vm.get_raw().cast(),
                    context.as_raw().cast(),
                )
            };
            Ok::<_, jni::errors::Error>(())
        })
        .into_outcome();
    match outcome {
        Outcome::Ok(()) => {}
        Outcome::Err(error) => panic!("nativeInit: {error}"),
        Outcome::Panic(_) => std::process::abort(),
    }
    shell::init();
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
    show_opponent: jboolean,
    autoplay: jboolean,
    judge_area_percent: jint,
) -> JString<'local> {
    let dir = PathBuf::from(java_string(&mut env, &dir));
    let difficulty = java_string(&mut env, &difficulty);
    let records_dir = PathBuf::from(java_string(&mut env, &records_dir));
    let gauge_mode = match java_string(&mut env, &gauge_mode).as_str() {
        "hard" => rbsim::GaugeMode::Hard,
        _ => rbsim::GaugeMode::Standard,
    };
    let reply = song::load_dir(&dir, &difficulty).and_then(|loaded| {
        let paths = crate::collection::record_paths(&records_dir, &dir, &difficulty, &loaded.chart);
        let player_side = player_side.clamp(0, 2) as u8;
        let record_path = paths[usize::from(player_side)].clone();
        let other_record = (player_side < 2).then(|| paths[usize::from(1 - player_side)].clone());
        let info = rbviewer_core::ChartInfo::from_chart(&loaded.chart);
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
            collection_enabled: collection_enabled == JNI_TRUE,
            player_side,
            hi_speed,
            gauge_mode,
            show_opponent: show_opponent == JNI_TRUE,
            autoplay: autoplay == JNI_TRUE,
            judge_area_percent: judge_area_percent.clamp(
                i32::from(rbsim::JUDGE_AREA_MIN_PERCENT),
                i32::from(rbsim::JUDGE_AREA_MAX_PERCENT),
            ) as u16,
            pcm,
        })));
        Ok(if delivered {
            summary
        } else {
            serde_json::json!({"ok": false, "error": "render thread unavailable"})
        })
    });
    let reply = reply.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error}));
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

/// Installs judgement sound files. `keys` and `paths` are parallel Java arrays
/// (`hit_just`/`hit_great`/`hit_good`/`hit_correct`); each file is decoded now, off the audio
/// path, and atomically replaces that slot. Returns a JSON summary.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeInstallHitSfx<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    keys: JObjectArray<'local>,
    paths: JObjectArray<'local>,
) -> JString<'local> {
    let outcome = env
        .with_env(|env| -> Result<Vec<String>, jni::errors::Error> {
            let count = keys.len(env)?;
            let mut done = Vec::new();
            for index in 0..count {
                let key_obj = keys.get_element(env, index)?;
                let path_obj = paths.get_element(env, index)?;
                let key_jstr = unsafe { JString::from_raw(env, key_obj.as_raw()) };
                let path_jstr = unsafe { JString::from_raw(env, path_obj.as_raw()) };
                let key: String = key_jstr.try_to_string(env)?;
                let path: String = path_jstr.try_to_string(env)?;
                // The wrappers own the local refs `get_element` created and release them on drop.
                match rbaudio::decode_file(std::path::Path::new(&path)) {
                    Ok(pcm) => {
                        if let Ok(mut bank) = shell::sfx_bank().write() {
                            bank.insert(key.clone(), Arc::new(pcm));
                            done.push(key);
                        }
                    }
                    Err(error) => {
                        log::error!("hit sfx {key} decode failed: {error}");
                    }
                }
            }
            Ok(done)
        })
        .into_outcome();
    let reply = match outcome {
        Outcome::Ok(done) => serde_json::json!({"ok": true, "installed": done}),
        Outcome::Err(error) => serde_json::json!({"ok": false, "error": error.to_string()}),
        Outcome::Panic(_) => std::process::abort(),
    };
    json_string(&mut env, &reply)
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

/// Note size in renderer scale units (`1 + steps * 0.1`, MINI -3 .. MAX +1 like the viewer).
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetObjectScale<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    scale: jfloat,
) {
    shell::send(Command::SetObjectScale(scale));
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

/// Procedural playfield decor: lane dividers, the outer border, the hit-zone tint and the
/// entry lines. The base panel is not decor.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetPlayfieldDecor<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    enabled: jboolean,
) {
    shell::send(Command::SetPlayfieldDecor(enabled));
}

/// Switch of the bigbang HUD shake (the arcade's customize page 4 option).
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetBigbangShake<'local>(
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

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetHitStyles<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    alternate_lower: jboolean,
    alternate_upper: jboolean,
) {
    shell::send(Command::SetHitStyles([alternate_lower, alternate_upper]));
}

/// Selects one of the three stage background packages.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetBackgroundStyle<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
    style: jint,
) {
    shell::send(Command::SetBackgroundStyle(style as u32));
}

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
    let outcome = env.with_env(|env| env.new_string(&json)).into_outcome();
    match outcome {
        Outcome::Ok(value) => value,
        Outcome::Err(error) => panic!("nativeState: new_string failed: {error}"),
        Outcome::Panic(_) => std::process::abort(),
    }
}

/// Full-fidelity debug snapshot (session scene + renderer diagnostics) as JSON. Blocks up to
/// two seconds while the render thread answers; meant for the debug-mode dump button only.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeDebugJson<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
) -> JString<'local> {
    let json = shell::debug_json();
    let outcome = env.with_env(|env| env.new_string(&json)).into_outcome();
    match outcome {
        Outcome::Ok(value) => value,
        Outcome::Err(error) => panic!("nativeDebugJson: new_string failed: {error}"),
        Outcome::Panic(_) => std::process::abort(),
    }
}

/// Installs the note/judgement skin from the APK assets (`assets/skin/`). Returns a JSON
/// status; a rejected skin keeps the geometric fallback.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetSkin<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    atlas_png: jni::objects::JByteArray<'local>,
    manifest_json: JString<'local>,
) -> JString<'local> {
    let png = java_bytes(&mut env, &atlas_png);
    let manifest = java_string(&mut env, &manifest_json);
    let reply = match skin::decode_png_rgba(&png, manifest) {
        Ok(decoded) => {
            let summary = serde_json::json!({
                "ok": true,
                "width": decoded.width,
                "height": decoded.height,
            });
            if shell::send(Command::SetSkin(Box::new(decoded))) {
                summary
            } else {
                serde_json::json!({"ok": false, "error": "render thread unavailable"})
            }
        }
        Err(error) => serde_json::json!({"ok": false, "error": error}),
    };
    json_string(&mut env, &reply)
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeLoadAnimations<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    directory: JString<'local>,
) -> JString<'local> {
    let path = PathBuf::from(java_string(&mut env, &directory));
    let result = skin::load_animations(&path).and_then(|loaded| {
        let count = loaded.assets.len();
        let cards = rbrender::animation::Role::MENU_MOVIES.map(|role| loaded.assets.contains_key(&role));
        let result_difficulty_light = loaded.assets.contains_key(&rbrender::animation::Role::ResultDifficultyLight);
        if !shell::send(Command::Animations(Arc::new(loaded.assets))) {
            return Err("render thread unavailable".into());
        }
        Ok(serde_json::json!({"ok":true, "animation_scenes":count, "result_difficulty_light":result_difficulty_light, "card_select":cards[0], "card_movies":cards, "card_light":rbrender::animation::builtin_card_light().as_slice(),
            "card_touch":loaded.touch, "card_pitch":loaded.pitch, "result_layouts":loaded.result_layouts}))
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
    // SAFETY: `event` is a live android.view.MotionEvent for the duration of this call; the
    // returned AInputEvent is read immediately and not retained.
    let raw = unsafe { AMotionEvent_fromJava(env.as_raw() as *mut _, event.as_raw() as *mut _) };
    if raw.is_null() {
        return;
    }
    // SAFETY: `raw` is a valid AInputEvent from AMotionEvent_fromJava (see above).
    for touch in unsafe { decode_motion_event(raw) } {
        shell::send(Command::Touch(touch));
    }
}
