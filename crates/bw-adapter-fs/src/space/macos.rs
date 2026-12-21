//! The startup volume's name and external volumes' labels on macOS.

use std::path::Path;

/// `/Volumes/<name>` for an external volume; for anything else the startup
/// volume, which `/Volumes` lists as a link to `/`.
pub(super) fn volume_name(folder: &Path) -> String {
    let external = folder
        .strip_prefix("/Volumes")
        .ok()
        .and_then(|rest| rest.components().next());
    match external {
        Some(name) => name.as_os_str().to_string_lossy().into_owned(),
        None => startup_volume().unwrap_or_else(|| "/".to_owned()),
    }
}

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
