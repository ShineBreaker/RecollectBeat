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

pub use renderer::{validate_skin_manifest, MovieSurface, MultiFx, Renderer};

use std::fmt;

/// Stage background style selecting fullscreen cover art (`-2` on the Android JNI side).
/// `u32::MAX` (`-1`) keeps the plain panel and other values keep imported `gmbg` movies.
pub const COVER_BACKGROUND_STYLE: u32 = u32::MAX - 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeatureState {
    Enabled,
    Disabled,
}

impl FeatureState {
    pub(crate) const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HitStyle {
    Standard,
    Alternate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Palette {
    Red,
    Blue,
}

impl Palette {
    pub(crate) const fn is_red(self) -> bool {
        matches!(self, Self::Red)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnbrokenState {
    Unbroken,
    Broken,
}

impl UnbrokenState {
    pub(crate) const fn is_unbroken(self) -> bool {
        matches!(self, Self::Unbroken)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PlayerSlot {
    Local,
    Rival,
}

impl PlayerSlot {
    pub(crate) const fn is_rival(self) -> bool {
        matches!(self, Self::Rival)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SwitchState {
    On,
    Off,
}

impl SwitchState {
    pub(crate) const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ShineState {
    Shown,
    Hidden,
}

impl ShineState {
    pub(crate) const fn is_shown(self) -> bool {
        matches!(self, Self::Shown)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FinishGrade {
    Excellent,
    FullCombo,
}

impl FinishGrade {
    pub(crate) const fn is_excellent(self) -> bool {
        matches!(self, Self::Excellent)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpponentVisibility {
    Shown,
    Hidden,
}

impl OpponentVisibility {
    pub(crate) const fn is_shown(self) -> bool {
        matches!(self, Self::Shown)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum TextureFilter {
    Nearest,
    Linear,
}

impl TextureFilter {
    pub(crate) const fn is_linear(self) -> bool {
        matches!(self, Self::Linear)
    }
}

/// Failure of the adapter/device/surface set-up that precedes pipeline construction.
#[derive(Debug)]
pub enum RenderInitError {
    /// No wgpu adapter can present to the given surface with the backends the instance allows.
    NoAdapter(String),
    /// The adapter refused the device request.
    Device(String),
    /// The surface offers no usable configuration.
    Surface(String),
    /// A renderer-owned texture failed to decode during initialization.
    Asset(String),
}

impl fmt::Display for RenderInitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderInitError::NoAdapter(message) => write!(f, "no adapter: {message}"),
            RenderInitError::Device(message) => write!(f, "device: {message}"),
            RenderInitError::Surface(message) => write!(f, "surface: {message}"),
            RenderInitError::Asset(message) => write!(f, "asset: {message}"),
        }
    }
}

impl std::error::Error for RenderInitError {}
