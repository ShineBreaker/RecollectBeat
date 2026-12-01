//! Android JNI shell for the RecollectBeat playfield renderer.
//!
//! Kotlin (`player/`) owns the Activity, the Compose UI and the lifecycle. This library owns one
//! render thread that presents `rbrender` into a `SurfaceView`'s `ANativeWindow`, paced by
//! `AChoreographer`. It carries no game state yet; play logic arrives in later milestones on the
//! same thread, behind the same command channel.
//!
//! Every timestamp that crosses into Rust is `CLOCK_MONOTONIC` nanoseconds — the time base of
//! `AChoreographer` frame callbacks and of NDK input events.

#[cfg(target_os = "android")]
mod jni_bridge;
#[cfg(target_os = "android")]
mod shell;
