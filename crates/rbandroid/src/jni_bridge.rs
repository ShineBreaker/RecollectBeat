//! JNI exports matching `object RbPlayer` in player/. Kotlin declares them as instance methods
//! on the singleton, so every entry point receives the singleton as `jobject`.
//!
//! jni 0.22 hands native methods an [`EnvUnowned`]; the usable `Env` is borrowed inside
//! `with_env`, which also catches panics so nothing unwinds into the JVM. Heavy work (audio
//! decoding) happens on the calling thread here; the render thread only receives ready objects.

use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::Arc;

use jni::objects::{JObject, JString};
use jni::sys::{jboolean, jfloat, jint, JNI_FALSE, JNI_TRUE};
use jni::{EnvUnowned, Outcome};
use ndk::native_window::NativeWindow;
use ndk_sys::{AMotionEvent_fromJava, ANativeWindow_fromSurface};

use crate::input::ffi::decode_motion_event;
use crate::shell::{self, Command};
use crate::skin;
use crate::song;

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
    let window = if surface.is_null() {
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
    };
    shell::send(Command::SetSurface(window));
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeLoadSong<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    dir: JString<'local>,
    difficulty: JString<'local>,
    player_side: jint,
    hi_speed: jfloat,
) -> JString<'local> {
    let dir = PathBuf::from(java_string(&mut env, &dir));
    let difficulty = java_string(&mut env, &difficulty);
    let reply = song::load_dir(&dir, &difficulty).and_then(|loaded| {
        let summary = serde_json::json!({
            "ok": true,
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
            loaded,
            player_side: player_side.clamp(0, 1) as u8,
            hi_speed,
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
