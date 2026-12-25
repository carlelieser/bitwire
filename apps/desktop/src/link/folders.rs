//! The engine's folders for this user (ARCHITECTURE §8.2).

use std::path::PathBuf;

use bw_core::paths;
use bw_rpc_client::location;

/// Where the engine keeps its files and where it reads `config.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    pub data: PathBuf,
    pub config: PathBuf,
}

impl Folders {
    /// Both in `data`, as `bitwired --data-dir` alone does.
    pub fn in_data(data: PathBuf) -> Self {
        Self {
            config: data.clone(),
            data,
        }
    }

    /// Where this user's engine lives (ARCHITECTURE §8.2), as `bitwired`
    /// and the CLI find it: `BITWIRE_DATA_DIR`, else the platform's
    /// per-user folders.
    pub fn per_user() -> Option<Self> {
        let location = location::this_user(None)?;
        Some(Self {
            data: location.data().to_path_buf(),
            config: location.config().to_path_buf(),
        })
    }

    pub fn config_file(&self) -> PathBuf {
        paths::config_file(&self.config)
    }
}
