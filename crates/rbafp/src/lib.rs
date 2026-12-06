//! AFP animation IR runtime.
//!
//! This crate evaluates animation IR packages (`.anim.json`, see `docs/anim-format.md`): the
//! faithful transcription of the arcade's AFP (Flash-like) timelines, or user-authored animations
//! in the same open format. It owns timeline semantics — frame stepping, orphan tags, placement,
//! updates, removal, looping — and produces flattened display lists (leaf shapes with world
//! matrices, colors and blend modes) that a renderer consumes.
//!
//! Nothing here touches the file system, a device, a GPU or the wall clock: the caller steps
//! instances explicitly, mirroring the arcade's frame-driven logic (contract F17).

pub mod bytecode;
pub mod eval;
pub mod ir;
mod projection;

pub use eval::{ClipInstance, EvalError, SceneInstance};
pub use ir::{AnimPackage, IrTag, Scene};
