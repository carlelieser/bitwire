//! How much room the volume under a folder has left, and what to call it.

use std::path::Path;

use bw_core::ports::{FreeSpace, StorageError, StorageErrorKind};

use crate::io::storage_error;

pub fn of(folder: &Path) -> Result<FreeSpace, StorageError> {
    let failed = |error: std::io::Error| storage_error("free_space", folder, &error);
    let canonical = folder.canonicalize().map_err(failed)?;
    if !canonical.is_dir() {
        return Err(StorageError {
            kind: StorageErrorKind::NotFound,
            operation: "free_space",
            path: Some(folder.to_owned()),
            message: "not a folder".to_owned(),
        });
    }
    let available_bytes = fs4::available_space(&canonical).map_err(failed)?;
    Ok(FreeSpace {
        volume: volume_name(&canonical),
        available_bytes,
    })
}

#[cfg(windows)]
fn volume_name(folder: &Path) -> String {
    use std::path::{Component, Prefix};

    let Some(Component::Prefix(prefix)) = folder.components().next() else {
        return folder.display().to_string();
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => format!("{}:", char::from(letter)),
        _ => prefix.as_os_str().to_string_lossy().into_owned(),
    }
}

/// `/Volumes/<name>` for an external volume; for anything else the startup
/// volume, which `/Volumes` lists as a link to `/`.
#[cfg(target_os = "macos")]
fn volume_name(folder: &Path) -> String {
    let external = folder
        .strip_prefix("/Volumes")
        .ok()
        .and_then(|rest| rest.components().next());
    match external {
        Some(name) => name.as_os_str().to_string_lossy().into_owned(),
        None => startup_volume().unwrap_or_else(|| "/".to_owned()),
    }
}

#[cfg(target_os = "macos")]
fn startup_volume() -> Option<String> {
    let entries = std::fs::read_dir("/Volumes").ok()?;
    entries
        .flatten()
        .find(|entry| {
            entry
                .path()
                .canonicalize()
                .is_ok_and(|path| path == Path::new("/"))
        })
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn volume_name(folder: &Path) -> String {
    mount_point(folder).display().to_string()
}

/// The deepest mount point above `folder`, from the kernel's mount table.
#[cfg(not(any(windows, target_os = "macos")))]
fn mount_point(folder: &Path) -> std::path::PathBuf {
    let table = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    table
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .map(|field| std::path::PathBuf::from(field.replace("\\040", " ")))
        .filter(|point| folder.starts_with(point))
        .max_by_key(|point| point.components().count())
        .unwrap_or_else(|| "/".into())
}
