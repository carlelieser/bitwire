//! Repository tasks: layer and test-time checks, benchmarks, release
//! helpers, and the torrent adapter's vendored sources.

pub mod bench;
pub mod bridge_symbols;
pub mod bundled_binaries;
pub mod feed;
pub mod fuzz_lock;
pub mod fuzzing;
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
pub mod sbom;
mod settling;
pub mod shell_lines;
pub mod test_time;
pub mod vendor;
pub mod version;

use std::path::{Path, PathBuf};

pub use layers::{Layer, Violation};
pub use metadata::MetadataError;

/// How a task ended: the usage was wrong, or the task itself failed.
pub enum Failure {
    Usage,
    Task(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Task(message)
    }
}

/// The repository root, one level above the `xtask` manifest.
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Checks the workspace at `manifest_path` against the dependency rules in
/// `docs/ARCHITECTURE.md` §3.
///
/// It sees the workspace's members only: `fuzz/`, excluded from the
/// workspace, is outside the layer rule.
pub fn check_layers(manifest_path: &Path) -> Result<Vec<Violation>, MetadataError> {
    let workspace = metadata::load(manifest_path)?;
    Ok(layers::check(&workspace))
}
