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
use crate::package::{MAX_ARCHIVE_BYTES, Origin, Package, PackageError, Target};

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
    if cfg!(windows) && is_device_or_share(&path.to_string_lossy()) {
        return Err(unreadable("the path is a device or a network share".to_owned()));
    }
    let file = open(path).map_err(|error| unreadable(format!("the file cannot be opened: {error}")))?;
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

/// How a package is opened: without waiting, so a named pipe with no
/// writer opens at once, and never as the engine's terminal.
#[cfg(unix)]
const OPEN_FLAGS: i32 = libc::O_NONBLOCK | libc::O_NOCTTY;

/// Opens without waiting ([`OPEN_FLAGS`]), and the open handle, not the
/// path, is then checked to be a regular file.
#[cfg(unix)]
fn open(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(OPEN_FLAGS)
        .open(path)
}

#[cfg(not(unix))]
fn open(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

/// Windows device names, which name a device in any folder and with any
/// extension.
const DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];

/// Whether `path`, read as a Windows path, is a network share or a device
/// (`\\server\share`, `\\?\…`, `\\.\…`, or a name such as `NUL.bwx` or
/// `COM1`), which a package is never read from. Checked on Windows only.
pub fn is_device_or_share(path: &str) -> bool {
    if path.starts_with(r"\\") || path.starts_with("//") {
        return true;
    }
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    let is_numbered = NUMBERED_DEVICES.iter().any(|prefix| {
        stem.strip_prefix(prefix)
            .is_some_and(|digit| digit.len() == 1 && digit.chars().all(|c| c.is_ascii_digit()))
    });
    DEVICES.contains(&stem.as_str()) || is_numbered
}

/// The package in `archive`, if this engine can install it.
pub fn package(archive: &[u8], engine: &Version) -> Result<Package, PluginRefusal> {
    let target = Target {
        engine: engine.clone(),
        origin: Origin::Sideloaded,
    };
    let package = Package::read(archive, &target).map_err(|error| invalid(&error))?;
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

#[cfg(all(test, unix))]
mod tests {
    use super::open;

    /// Read from the open handle: a check that never opens a pipe, so a
    /// lost flag fails it instead of leaving it waiting for a writer.
    #[test]
    fn a_package_is_opened_without_waiting() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let path = folder.path().join("plugin.bwx");
        std::fs::write(&path, b"package").expect("written");
        let file = open(&path).expect("opens");

        let flags = rustix::fs::fcntl_getfl(&file).expect("its flags read");

        assert!(
            flags.contains(rustix::fs::OFlags::NONBLOCK),
            "opened without waiting"
        );
    }
}
