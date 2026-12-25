//! Repository tasks: layer and test-time checks, benchmarks, release
//! helpers, and the torrent adapter's vendored sources.

pub mod bench;
pub mod bridge_symbols;
pub mod bundled_binaries;
pub mod feed;
pub mod fuzz_lock;
mod hang_guard;
mod layers;
mod library_time;
pub mod measure;
mod metadata;
pub mod msi;
pub mod own_paths;
pub mod paused_sockets;
pub mod release_features;
pub mod release_git;
mod settling;
pub mod shell_lines;
pub mod test_time;
pub mod vendor;
pub mod version;

use std::path::Path;

pub use layers::{Layer, Violation};
pub use metadata::MetadataError;

/// Checks the workspace at `manifest_path` against the dependency rules in
/// `docs/ARCHITECTURE.md` §3.
///
/// It sees the workspace's members only: `fuzz/`, excluded from the
/// workspace, is outside the layer rule.
pub fn check_layers(manifest_path: &Path) -> Result<Vec<Violation>, MetadataError> {
    let workspace = metadata::load(manifest_path)?;
    Ok(layers::check(&workspace))
}
