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
}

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
        return image(running.appimage);
    }
    running
        .executable
        .map_err(|reason| LoginItemError::failed(Operation::FindProgram, &reason))
}

/// The runtime sets an absolute path; anything else names no image. On
/// Linux a rooted path is absolute, and the rule reads the same everywhere.
fn image(appimage: Option<OsString>) -> Result<PathBuf, LoginItemError> {
    appimage
        .map(PathBuf::from)
        .filter(|image| image.has_root())
        .ok_or(LoginItemError::AppImageUnknown)
}

/// Whether the program lies in an AppImage's mount, `<temp>/.mount_<name>`.
pub fn in_appimage_mount(executable: &Path, temp: &Path) -> bool {
    executable
        .strip_prefix(temp)
        .ok()
        .and_then(|inside| inside.components().next())
        .is_some_and(|folder| folder.as_os_str().to_string_lossy().starts_with(".mount_"))
}
