//! JNI exports matching `object RbPlayer` in player/. Kotlin declares them as instance methods
//! on the singleton, so every entry point receives the singleton as `jobject`.
//!
//! jni 0.22 hands native methods an [`EnvUnowned`]; the usable `Env` is borrowed inside
//! `with_env`, which also catches panics so nothing unwinds into the JVM.

use std::ptr::NonNull;

use jni::objects::{JObject, JString};
use jni::{EnvUnowned, Outcome};
use ndk::native_window::NativeWindow;
use ndk_sys::ANativeWindow_fromSurface;

use crate::shell::{self, Command};

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeVersion<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
) -> JString<'local> {
    let text = format!("rbandroid {}", env!("CARGO_PKG_VERSION"));
    let outcome = env
        .with_env(|env| Ok::<_, jni::errors::Error>(env.new_string(&text)?))
        .into_outcome();
    match outcome {
        Outcome::Ok(value) => value,
        // A Java string cannot be fabricated without the env; OOM here is unrecoverable.
        Outcome::Err(error) => panic!("nativeVersion: new_string failed: {error}"),
        Outcome::Panic(_) => std::process::abort(),
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeInit<'local>(
    _env: EnvUnowned<'local>,
    _this: JObject<'local>,
) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("RecollectBeat")
            .with_max_level(log::LevelFilter::Info),
    );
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
