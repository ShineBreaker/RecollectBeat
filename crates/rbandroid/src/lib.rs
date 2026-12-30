//! Android JNI shell for the RecollectBeat player.
//!
//! Kotlin (`player/`) owns the Activity, the Compose UI and the lifecycle. This library owns one
//! render thread that presents `rbrender` into a `SurfaceView`'s `ANativeWindow`, paced by
//! `AChoreographer`, and runs the play session on that thread: clock model (`rbtime`), playback
//! cursor with pointer input (`rbviewer_core`), and the audio sink.
//!
//! Every timestamp that crosses into Rust is `CLOCK_MONOTONIC` nanoseconds — the time base of
//! `AChoreographer` frame callbacks, NDK input events and AAudio timestamps.

// The session and song modules are portable so they can be unit-tested on the host; outside the
// Android build nothing in the library references them except those tests.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

#[cfg(target_os = "android")]
pub mod audio;
mod collection;
pub mod input;
#[cfg(target_os = "android")]
mod jni_bridge;
pub mod session;
#[cfg(any(target_os = "android", test))]
mod sfx_bank;
#[cfg(target_os = "android")]
pub mod shell;
pub mod skin;
pub mod song;
pub mod telemetry;
