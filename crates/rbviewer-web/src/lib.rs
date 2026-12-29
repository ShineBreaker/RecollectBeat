//! WebAssembly bindings for the RecollectBeat playfield viewer.
//!
//! Native builds contain no code: the interesting part is the browser presentation of
//! `rbviewer_core` through `rbrender`. Keeping the wasm-only module behind
//! `cfg(target_arch = "wasm32")` means `cargo test` on the host can test the playback core and the
//! renderer without compiling wasm-bindgen.

#[cfg(target_arch = "wasm32")]
mod animations;
#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod preview;
#[cfg(target_arch = "wasm32")]
mod skin;
#[cfg(target_arch = "wasm32")]
mod wire;

#[cfg(target_arch = "wasm32")]
pub use app::{builtin_card_touch, create_viewer, Viewer};
