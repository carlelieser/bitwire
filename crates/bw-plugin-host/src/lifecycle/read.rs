//! Reading a sideloaded package from disk and refusing what this engine
//! will not install.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use bw_core::api::plugin::text;
use bw_core::plugin::ExtensionKind;
use bw_core::ports::{PluginRefusal, PluginRefusalKind};
use semver::Version;

use crate::manifest::Manifest;
use crate::package::{MAX_ARCHIVE_BYTES, Package, PackageError};

/// Extension kinds this engine runs; a package declaring another is
/// refused rather than installed half working.
const RUNNABLE: [ExtensionKind; 1] = [ExtensionKind::Resolver];
/// The longest refusal message a package's defect produces.
const MAX_REASON_CHARS: usize = 512;

/// The archive at `path`, read on a blocking thread.
pub async fn archive(path: PathBuf) -> Result<Vec<u8>, PluginRefusal> {
    tokio::task::spawn_blocking(move || read(&path))
        .await
        .map_err(|error| PluginRefusal::new(PluginRefusalKind::UnreadablePath, error.to_string()))?
}

fn read(path: &Path) -> Result<Vec<u8>, PluginRefusal> {
    let unreadable = |reason: String| PluginRefusal::new(PluginRefusalKind::UnreadablePath, reason);
    if !path.is_absolute() {
        return Err(unreadable("the path must be absolute".to_owned()));
    }
    let file = File::open(path).map_err(|error| unreadable(format!("the file cannot be opened: {error}")))?;
    let metadata = file
        .metadata()
        .map_err(|error| unreadable(format!("the file cannot be read: {error}")))?;
    if !metadata.is_file() {
        return Err(unreadable("the path is not a file".to_owned()));
    }
    let limit = u64::try_from(MAX_ARCHIVE_BYTES).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| unreadable(format!("the file cannot be read: {error}")))?;
    if bytes.len() > MAX_ARCHIVE_BYTES {
        let reason = format!("the package is larger than {MAX_ARCHIVE_BYTES} bytes");
        return Err(PluginRefusal::new(PluginRefusalKind::InvalidPackage, reason));
    }
    Ok(bytes)
}

/// The package in `archive`, if this engine can install it.
pub fn package(archive: &[u8], engine: &Version) -> Result<Package, PluginRefusal> {
    let package = Package::read(archive).map_err(|error| invalid(&error))?;
    package
        .check_compatible(engine)
        .map_err(|error| invalid(&error))?;
    check_runnable(&package.manifest).map_err(|refusal| refusal.of(&package.manifest.plugin.id))?;
    Ok(package)
}

fn invalid(error: &PackageError) -> PluginRefusal {
    let reason = text::bounded(&error.to_string(), MAX_REASON_CHARS);
    PluginRefusal::new(PluginRefusalKind::InvalidPackage, reason)
}

fn check_runnable(manifest: &Manifest) -> Result<(), PluginRefusal> {
    let unrunnable = manifest
        .extensions
        .iter()
        .find(|extension| !RUNNABLE.contains(&extension.kind));
    match unrunnable {
        Some(extension) => {
            let reason = format!(
                "this engine does not run {} extensions yet",
                extension.kind.name()
            );
            Err(PluginRefusal::new(PluginRefusalKind::InvalidPackage, reason))
        }
        None => Ok(()),
    }
}
