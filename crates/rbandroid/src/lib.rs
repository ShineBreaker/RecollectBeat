//! Android JNI shell for the RecollectBeat player.
//!
//! Kotlin 持有 Activity、Compose 界面和生命周期。`rb-sim` 独占音频时钟、输入和玩法；
//! `rb-render` 在 `AChoreographer` 回调后读取快照并向 `SurfaceView` 呈现。
//!
//! Every timestamp that crosses into Rust is `CLOCK_MONOTONIC` nanoseconds — the time base of
//! `AChoreographer` frame callbacks, NDK input events and AAudio timestamps.

// The session and song modules are portable so they can be unit-tested on the host; outside the
// Android build nothing in the library references them except those tests.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

#[cfg(target_os = "android")]
pub(crate) mod adpf;
#[cfg(target_os = "android")]
pub mod audio;
mod collection;
pub mod input;
#[cfg(target_os = "android")]
mod jni_bridge;
mod pacer;
pub mod session;
#[cfg(any(target_os = "android", test))]
mod sfx_bank;
// 模拟通道与快照信箱不依赖 Android：主机测试直接驱动它们，Android 侧由 `shell/sim_thread`
// 与 `shell/render_thread` 各持一端。两者都用到 `skin::hud` / `AnimationSource`，
// 而它们和 `skin` 一样只在 Android 或单元测试里编译（集成测试链接的非测试 lib 里没有）。
#[cfg(target_os = "android")]
pub mod shell;
#[cfg(any(target_os = "android", test))]
mod sim_channel;
pub mod skin;
#[cfg(any(target_os = "android", test))]
mod snapshots;
pub mod song;
pub mod telemetry;
