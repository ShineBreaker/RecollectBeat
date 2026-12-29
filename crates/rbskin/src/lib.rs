//! Platform-neutral skin plan. Only the host can supply bytes or install a compiled plan.
mod atlas;
mod catalog;
pub mod layout;
mod legacy;
mod resolve;

pub use atlas::{compile_atlas, CompiledAtlas};
pub use catalog::{check_id, check_path, GROUPS};
pub use resolve::resolve_json;
