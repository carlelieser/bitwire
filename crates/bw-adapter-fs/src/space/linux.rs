//! A volume's label, else its mount point, on Linux and the other Unixes.

use std::path::{Path, PathBuf};

use super::mounts::{self, Mount};

const MOUNT_TABLE: &str = "/proc/self/mounts";
const LABEL_LINKS: &str = "/dev/disk/by-label";

/// The label udev knows the volume by; else where it is mounted; else `/`
/// when the mount table cannot be read.
pub(super) fn volume_name(folder: &Path) -> String {
    let Ok(table) = std::fs::read_to_string(MOUNT_TABLE) else {
        return "/".to_owned();
    };
    let Some(Mount { device, point }) = mounts::holding(&table, folder) else {
        return "/".to_owned();
    };
    labelled(&device).unwrap_or_else(|| point.display().to_string())
}

fn labelled(device: &Path) -> Option<String> {
    let device = device.canonicalize().ok()?;
    mounts::label_of(&device, &label_links())
}

/// Each link in `/dev/disk/by-label` and the device it resolves to. A
/// machine without udev has no such folder, and so no labels.
fn label_links() -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(LABEL_LINKS) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let target = entry.path().canonicalize().ok()?;
            Some((entry.file_name().to_string_lossy().into_owned(), target))
        })
        .collect()
}
