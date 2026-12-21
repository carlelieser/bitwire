//! The mount point a folder is under, on Linux and the other Unixes.

use std::path::Path;

pub(super) fn volume_name(folder: &Path) -> String {
    mount_point(folder).display().to_string()
}

/// The deepest mount point above `folder`, from the kernel's mount table.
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
