//! Chart library for the community JSON chart format.
//!
//! This crate owns that format: the serde types, a strict loader/validator (an unknown value
//! is an error, never a silent fallback), and the derived quantities the simulator needs.
//!
//! Nothing here touches the file system, a device or the wall clock.

pub mod analysis;
pub mod chart;
pub mod model;
pub mod package;

pub use chart::{BpmChange, Chart, Note, SoPoint};
pub use model::{Kind, NoteView, Side};
pub use package::{Difficulty, SongManifest, PACKAGE_FORMAT};

/// Format version of the current game data (`MBR:J:A:A:2019121100` ships version 20).
/// Known earlier RBFF versions are 11, 13 and 14 (see `docs/rbplus-format.md`).
pub const FORMAT_VERSION_CURRENT: u32 = 20;
pub const FORMAT_VERSION_OLD: u32 = 14;
pub const FORMAT_VERSION_V11: u32 = 11;
pub const FORMAT_VERSION_V13: u32 = 13;

/// Whether `version` is one of the supported RBFF format versions (11, 13, 14 or 20).
pub const fn is_known_format_version(version: u32) -> bool {
    matches!(
        version,
        FORMAT_VERSION_V11 | FORMAT_VERSION_V13 | FORMAT_VERSION_OLD | FORMAT_VERSION_CURRENT
    )
}

/// Whether format `version` encodes explicit vertical-object positions for bottom notes.
pub const fn has_vertical_positions(version: u32) -> bool {
    version >= FORMAT_VERSION_V13
}

/// Header value carried by every shipped chart (``, bytes `52 42 46 46`). It is data, not
/// a contract: the reader carries it through without enforcing it.
pub const HEADER_MAGIC: u32 = 0x4646_4252;

#[cfg(test)]
mod tests {
    use super::{has_vertical_positions, is_known_format_version};

    #[test]
    fn format_version_helpers_cover_known_versions_only() {
        for version in [11, 13, 14, 20] {
            assert!(is_known_format_version(version), "version {version}");
        }
        for version in [0, 10, 12, 15, 19, 21, u32::MAX] {
            assert!(!is_known_format_version(version), "version {version}");
        }
        assert!(!has_vertical_positions(11));
        assert!(!has_vertical_positions(12));
        for version in [13, 14, 20, 21] {
            assert!(has_vertical_positions(version), "version {version}");
        }
    }
}
