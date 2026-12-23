//! Downloading a pinned archive from its official upstream, over HTTPS
//! only, with the system's `curl` (on macOS, Windows 10 and later, and
//! every Linux distribution the release builds on).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Source, VendorError};

/// Where releases of the pinned projects are published by the projects
/// themselves.
const UPSTREAMS: &[&str] = &[
    "https://github.com/arvidn/libtorrent/releases/download/",
    "https://github.com/boostorg/boost/releases/download/",
    "https://archives.boost.io/release/",
];

/// Downloads `source` into `folder` under its file name.
pub fn download(source: &Source, folder: &Path) -> Result<PathBuf, VendorError> {
    check_upstream(source)?;
    fs::create_dir_all(folder).map_err(|error| VendorError::io("create", folder, &error))?;
    let partial = folder.join(format!("{}.part", source.file_name()));
    let archive = folder.join(source.file_name());
    let status = Command::new("curl")
        .args(["--fail", "--location", "--silent", "--show-error", "--tlsv1.2"])
        .args(["--proto", "=https", "--proto-redir", "=https", "--output"])
        .arg(&partial)
        .arg(&source.url)
        .status()
        .map_err(|error| download_error(source, format!("could not run curl: {error}")))?;
    if !status.success() {
        return Err(download_error(source, format!("curl {status}")));
    }
    fs::rename(&partial, &archive).map_err(|error| VendorError::io("rename", &partial, &error))?;
    Ok(archive)
}

/// Refuses a pin whose URL is not an official upstream's.
pub fn check_upstream(source: &Source) -> Result<(), VendorError> {
    if UPSTREAMS.iter().any(|upstream| source.url.starts_with(upstream)) {
        return Ok(());
    }
    Err(VendorError::NotUpstream {
        source: source.name.clone(),
        url: source.url.clone(),
    })
}

fn download_error(source: &Source, reason: String) -> VendorError {
    VendorError::Download {
        source: source.name.clone(),
        url: source.url.clone(),
        reason,
    }
}
