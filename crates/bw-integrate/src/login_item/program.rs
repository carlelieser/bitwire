//! Which program a login item names.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{LoginItemError, Operation};

/// What the system says of the running program.
#[derive(Clone, Debug)]
pub struct Running {
    /// The bundler marked this build as an AppImage.
    pub is_packaged_appimage: bool,
    /// `$APPIMAGE`, the image's own path, which its runtime sets. A program
    /// an AppImage starts inherits it, so it alone tells nothing.
    pub appimage: Option<OsString>,
    /// The system's folder for temporary files, where an AppImage mounts.
    pub temp: PathBuf,
    /// The running program's path, or why the system could not give it.
    pub executable: Result<PathBuf, String>,
    /// Whether the file at a path is a program this user may run: the
    /// system's [`is_runnable`].
    pub is_runnable: fn(&Path) -> bool,
}

/// What Linux adds to the running program's path once its file is gone,
/// as after a package upgrade.
const DELETED: &str = " (deleted)";

impl Running {
    /// Bitwire runs from an AppImage: its package says so, or its program
    /// lies in an AppImage's mount.
    fn is_appimage(&self) -> bool {
        let is_mounted = self
            .executable
            .as_deref()
            .is_ok_and(|executable| in_appimage_mount(executable, &self.temp));
        self.is_packaged_appimage || is_mounted
    }
}

/// The program the item starts: the AppImage itself when Bitwire runs from
/// one, never the program inside its mount, which is gone once it is
/// unmounted; otherwise the installed program.
pub fn program(running: Running) -> Result<PathBuf, LoginItemError> {
    if running.is_appimage() {
        return image(running.appimage, &running.temp);
    }
    let executable = running
        .executable
        .map_err(|reason| LoginItemError::failed(Operation::FindProgram, &reason))?;
    in_place(executable, running.is_runnable)
}

/// The runtime sets an absolute path, outside the mount; anything else
/// names no image. On Linux a rooted path is absolute, and the rule reads
/// the same everywhere.
fn image(appimage: Option<OsString>, temp: &Path) -> Result<PathBuf, LoginItemError> {
    appimage
        .map(PathBuf::from)
        .filter(|image| image.has_root() && !in_appimage_mount(image, temp))
        .ok_or(LoginItemError::AppImageUnknown)
}

/// A program whose path ends ` (deleted)` is first taken as named: a file
/// of that name, if there is one, is the program. Only when there is none
/// is its file gone, and the item then names its path without the suffix,
/// the upgraded program in the same place. Whichever path is named must be
/// a program this user may run; otherwise the item would name nothing.
fn in_place(executable: PathBuf, is_runnable: fn(&Path) -> bool) -> Result<PathBuf, LoginItemError> {
    let Some(path) = executable.to_str().and_then(|path| path.strip_suffix(DELETED)) else {
        return Ok(executable);
    };
    let path = PathBuf::from(path);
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

/// Whether a file, or a link, is at `path`. One the system cannot look at
/// counts as there, so the suffix is not stripped from a program it cannot
/// see.
fn is_there(path: &Path) -> bool {
    !matches!(std::fs::symlink_metadata(path), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
}

/// Whether the file at `path` is a program this user may run: a regular
/// file, not a link, executable, and owned by this user or by root.
#[cfg(target_os = "linux")]
pub fn is_runnable(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // `/proc/self` belongs to the process's own user.
    std::fs::metadata("/proc/self").is_ok_and(|me| is_runnable_by(path, me.uid()))
}

/// Only Linux names a program whose file is gone; elsewhere none is.
#[cfg(not(target_os = "linux"))]
pub fn is_runnable(_path: &Path) -> bool {
    false
}

/// Whether the file at `path` is a program `user` may run: a regular file,
/// not a link, executable, and owned by `user` or by root.
#[cfg(unix)]
pub fn is_runnable_by(path: &Path, user: u32) -> bool {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    std::fs::symlink_metadata(path).is_ok_and(|file| {
        let is_owned = file.uid() == user || file.uid() == 0;
        file.is_file() && file.permissions().mode() & 0o111 != 0 && is_owned
    })
}

/// Whether the program lies in an AppImage's mount, `<temp>/.mount_<name>`.
pub fn in_appimage_mount(executable: &Path, temp: &Path) -> bool {
    executable
        .strip_prefix(temp)
        .ok()
        .and_then(|inside| inside.components().next())
        .is_some_and(|folder| folder.as_os_str().to_string_lossy().starts_with(".mount_"))
}
