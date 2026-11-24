//! REFLEC BEAT chart library.
//!
//! The chart source format is the JSON used by the custom-chart community (the same field set the
//! reference simulator `rbsimulator` reads: a lossless transcription of the arcade `.ply`). This crate
//! owns that format: the serde types, a strict loader/validator (an unknown value is an error, never a
//! silent fallback — contract F12), and the derived quantities the simulator needs.
//!
//! Nothing here touches the file system, a device or the wall clock.

pub mod chart;
pub mod model;
pub mod package;

pub use chart::{BpmChange, Chart, Note, SoPoint};
pub use model::{Kind, NoteView, Side};
pub use package::{Difficulty, SongManifest, PACKAGE_FORMAT};

/// Format version of the current game data (`MBR:J:A:A:2019121100` ships version 20; older charts in
/// the wild are version 14 and are accepted).
pub const FORMAT_VERSION_CURRENT: u32 = 20;
pub const FORMAT_VERSION_OLD: u32 = 14;

/// Header value carried by every shipped chart (`0x46464252`, bytes `52 42 46 46`). It is data, not
/// a contract: the reader carries it through without enforcing it.
pub const HEADER_MAGIC: u32 = 0x4646_4252;
