//! WebAssembly bindings and the wgpu renderer.
//!
//! Native builds contain no code: the interesting part is the browser presentation of
//! [`rbviewer_core`]. Keeping the wasm-only modules behind `cfg(target_arch = "wasm32")` means
//! `cargo test` on the host can test the playback core without compiling wgpu.

#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod render;

#[cfg(target_arch = "wasm32")]
pub use app::{create_viewer, Viewer};
