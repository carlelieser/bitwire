use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub(crate) struct Workspace {
    pub(crate) packages: Vec<Package>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Package {
    pub(crate) name: String,
    pub(crate) manifest_path: PathBuf,
    pub(crate) dependencies: Vec<Dependency>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Dependency {
    pub(crate) name: String,
    kind: Option<String>,
}

impl Dependency {
    pub(crate) fn is_dev(&self) -> bool {
        self.kind.as_deref() == Some("dev")
    }
}

#[derive(Debug)]
pub enum MetadataError {
    Spawn {
        manifest: PathBuf,
        source: std::io::Error,
    },
    Failed {
        manifest: PathBuf,
        stderr: String,
    },
    Parse {
        manifest: PathBuf,
        source: serde_json::Error,
    },
}

impl fmt::Display for MetadataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn { manifest, source } => write!(
                formatter,
                "could not run `cargo metadata` for {}: {source}",
                manifest.display()
            ),
            Self::Failed { manifest, stderr } => write!(
                formatter,
                "`cargo metadata` failed for {}: {}",
                manifest.display(),
                stderr.trim()
            ),
            Self::Parse { manifest, source } => write!(
                formatter,
                "could not parse `cargo metadata` output for {}: {source}",
                manifest.display()
            ),
        }
    }
}

impl std::error::Error for MetadataError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spawn { source, .. } => Some(source),
            Self::Failed { .. } => None,
            Self::Parse { source, .. } => Some(source),
        }
    }
}

pub(crate) fn load(manifest_path: &Path) -> Result<Workspace, MetadataError> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let manifest = manifest_path.to_owned();
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(manifest_path)
        .output()
        .map_err(|source| MetadataError::Spawn {
            manifest: manifest.clone(),
            source,
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        return Err(MetadataError::Failed { manifest, stderr });
    }
    serde_json::from_slice(&output.stdout).map_err(|source| MetadataError::Parse { manifest, source })
}
