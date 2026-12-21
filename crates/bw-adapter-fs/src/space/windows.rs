//! The drive a folder is on, on Windows.

use std::path::Path;

pub(super) fn volume_name(folder: &Path) -> String {
    use std::path::{Component, Prefix};

    let Some(Component::Prefix(prefix)) = folder.components().next() else {
        return folder.display().to_string();
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => format!("{}:", char::from(letter)),
        _ => prefix.as_os_str().to_string_lossy().into_owned(),
    }
}
