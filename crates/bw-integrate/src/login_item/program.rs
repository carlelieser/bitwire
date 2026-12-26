use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{LoginItemError, Operation};

#[derive(Clone, Debug)]
pub struct Running {
    pub is_packaged_appimage: bool,
    /// A program an AppImage starts inherits `$APPIMAGE`, so it alone tells
    /// nothing.
    pub appimage: Option<OsString>,
    pub temp: PathBuf,
    pub executable: Result<PathBuf, String>,
    pub is_runnable: fn(&Path) -> bool,
}

/// What Linux adds to the running program's path once its file is gone,
/// as after a package upgrade.
const DELETED: &str = " (deleted)";

impl Running {
    fn is_appimage(&self) -> bool {
        let is_mounted = self
            .executable
            .as_deref()
            .is_ok_and(|executable| in_appimage_mount(executable, &self.temp));
        self.is_packaged_appimage || is_mounted
    }
}

/// Never the program inside an AppImage's mount, which is gone once it is
/// unmounted.
pub fn program(running: Running) -> Result<PathBuf, LoginItemError> {
    if running.is_appimage() {
        return image(running.appimage, &running.temp);
    }
    let executable = running
        .executable
        .map_err(|reason| LoginItemError::failed(Operation::FindProgram, &reason))?;
    in_place(executable, running.is_runnable)
}

/// On Linux a rooted path is absolute, and the rule reads the same everywhere.
fn image(appimage: Option<OsString>, temp: &Path) -> Result<PathBuf, LoginItemError> {
    appimage
        .map(PathBuf::from)
        .filter(|image| image.has_root() && !in_appimage_mount(image, temp))
        .ok_or(LoginItemError::AppImageUnknown)
}

/// A file named with the ` (deleted)` suffix is the program; only when there
/// is none is its file gone and the suffix stripped.
fn in_place(executable: PathBuf, is_runnable: fn(&Path) -> bool) -> Result<PathBuf, LoginItemError> {
    let Some(path) = strip_deleted(&executable) else {
        return Ok(executable);
    };
    let (named, missing) = if is_there(&executable) {
        (executable, "the running program is not one this user may run")
    } else {
        (
            path,
            "the running program was replaced, and no program is in its place",
        )
    };
    if is_runnable(&named) {
        return Ok(named);
    }
    Err(LoginItemError::failed(Operation::FindProgram, &missing))
}

/// The suffix is ASCII, so it is stripped from the name's bytes, never
/// through UTF-8: a name that is not UTF-8 is checked like any other.
#[cfg(unix)]
fn strip_deleted(executable: &Path) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let stripped = executable
        .as_os_str()
        .as_bytes()
        .strip_suffix(DELETED.as_bytes())?;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(stripped)))
}

#[cfg(not(unix))]
fn strip_deleted(executable: &Path) -> Option<PathBuf> {
    executable
        .to_str()
        .and_then(|path| path.strip_suffix(DELETED))
        .map(PathBuf::from)
}

/// One the system cannot look at counts as there, so the suffix is not
/// stripped from a program it cannot see.
fn is_there(path: &Path) -> bool {
    !matches!(std::fs::symlink_metadata(path), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
}

#[cfg(target_os = "linux")]
pub fn is_runnable(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // `/proc/self` belongs to the process's own user.
    std::fs::metadata("/proc/self").is_ok_and(|me| is_runnable_by(path, me.uid()))
}

#[cfg(not(target_os = "linux"))]
pub fn is_runnable(_path: &Path) -> bool {
    false
}

#[cfg(unix)]
pub fn is_runnable_by(path: &Path, user: u32) -> bool {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    std::fs::symlink_metadata(path).is_ok_and(|file| {
        let is_owned = file.uid() == user || file.uid() == 0;
        file.is_file() && file.permissions().mode() & 0o111 != 0 && is_owned
    })
}

pub fn in_appimage_mount(executable: &Path, temp: &Path) -> bool {
    executable
        .strip_prefix(temp)
        .ok()
        .and_then(|inside| inside.components().next())
        .is_some_and(|folder| folder.as_os_str().to_string_lossy().starts_with(".mount_"))
}
