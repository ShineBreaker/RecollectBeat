//! Platform-independent wgpu playfield renderer.
//!
//! One instanced quad pipeline draws the whole playfield: solid rounded rectangles for lane
//! guides, borders and fallback notes, textured quads for an optional skin atlas. The web viewer
//! (`rbviewer-web`) presents it through a WebGL2 canvas surface; the Android player
//! (`rbandroid`) presents it through a Vulkan/GLES surface backed by an `ANativeWindow`. Only
//! surface creation and the frame loop live in those shells.
//!
//! Scene extraction, layout transforms and timing live in `rbviewer-core`; this crate never reads
//! the wall clock and never touches input.

pub mod animation;
mod renderer;

pub use renderer::{MovieSurface, MultiFx, Renderer};
use std::fmt;

/// Failure of the adapter/device/surface set-up that precedes pipeline construction.
#[derive(Debug)]
pub enum RenderInitError {
    /// No wgpu adapter can present to the given surface with the backends the instance allows.
    NoAdapter(String),
    /// The adapter refused the device request.
    Device(String),
    /// The surface offers no usable configuration.
    Surface(String),
}

impl fmt::Display for RenderInitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderInitError::NoAdapter(message) => write!(f, "no adapter: {message}"),
            RenderInitError::Device(message) => write!(f, "device: {message}"),
            RenderInitError::Surface(message) => write!(f, "surface: {message}"),
        }
    }
}

impl std::error::Error for RenderInitError {}
