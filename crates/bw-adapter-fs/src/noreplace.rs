//! Moves that fail with `AlreadyExists` instead of replacing the new name.

use std::io;
use std::path::Path;

use crate::claim;

/// How a no-replace move is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mover {
    /// The platform's rename-unless-taken; `Linked` where the filesystem or
    /// kernel lacks it.
    Native,
    /// A hard link to the new name, which the filesystem creates only when
    /// the name is free, then removal of the old name; `Claimed` where the
    /// filesystem has no hard links.
    Linked,
    /// A placeholder created only when the name is free, then a rename over
    /// it (see [`crate::claim`]).
    Claimed,
}

/// Every mover, each forced on its own.
#[cfg(test)]
pub(crate) const MOVERS: [Mover; 3] = [Mover::Native, Mover::Linked, Mover::Claimed];

impl Mover {
    /// Moves `from` to `to` unless `to` exists.
    pub(crate) fn move_if_free(self, from: &Path, to: &Path) -> io::Result<()> {
        match self {
            Mover::Native => match native::rename(from, to) {
                Err(error) if error.kind() == io::ErrorKind::Unsupported => {
                    Mover::Linked.move_if_free(from, to)
                }
                outcome => outcome,
            },
            Mover::Linked => match std::fs::hard_link(from, to) {
                Err(error) if native::cannot_link(&error) => Mover::Claimed.move_if_free(from, to),
                linked => linked.and_then(|()| std::fs::remove_file(from)),
            },
            Mover::Claimed => claim::move_over(from, to),
        }
    }
}

/// `renameat2(RENAME_NOREPLACE)` on Linux, `renameatx_np(RENAME_EXCL)` on
/// Apple systems.
#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
mod native {
    use std::io;
    use std::path::Path;

    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;

    /// What a filesystem or kernel without the flag returns: Linux gives
    /// `EINVAL`, or `ENOSYS` before 3.15; macOS gives `ENOTSUP`.
    const UNSUPPORTED: [Errno; 4] = [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP];

    /// What `link` returns on a filesystem without hard links: `EPERM` on
    /// Linux (vfat, exFAT), `ENOTSUP` on macOS (exFAT, FAT).
    const CANNOT_LINK: [Errno; 3] = [Errno::PERM, Errno::NOTSUP, Errno::OPNOTSUPP];

    pub(super) fn cannot_link(error: &io::Error) -> bool {
        Errno::from_io_error(error).is_some_and(|errno| CANNOT_LINK.contains(&errno))
    }

    pub(super) fn rename(from: &Path, to: &Path) -> io::Result<()> {
        renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(|errno| {
            let error = io::Error::from(errno);
            if UNSUPPORTED.contains(&errno) {
                return io::Error::new(io::ErrorKind::Unsupported, error);
            }
            error
        })
    }
}

/// `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING`.
#[cfg(windows)]
mod native {
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Foundation::{ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED};
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    const UNSUPPORTED: [u32; 2] = [ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED];

    #[allow(unsafe_code, reason = "MoveFileExW has no safe wrapper")]
    pub(super) fn rename(from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (wide(&verbatim(from)?), wide(&verbatim(to)?));
        // SAFETY: both buffers are NUL-terminated UTF-16 that live past the
        // call; flags 0 makes the call fail rather than replace `to`.
        let moved = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) };
        if moved != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if is_unsupported(&error) {
            return Err(io::Error::new(io::ErrorKind::Unsupported, error));
        }
        Err(error)
    }

    /// `CreateHardLinkW` works on NTFS only.
    pub(super) fn cannot_link(error: &io::Error) -> bool {
        is_unsupported(error)
    }

    fn is_unsupported(error: &io::Error) -> bool {
        let code = error.raw_os_error().and_then(|code| u32::try_from(code).ok());
        code.is_some_and(|code| UNSUPPORTED.contains(&code))
    }

    /// `path` with a `\\?\` prefix, so names past `MAX_PATH` still work.
    fn verbatim(path: &Path) -> io::Result<PathBuf> {
        let folder = path.parent().unwrap_or(path);
        let name = path.file_name().unwrap_or_default();
        Ok(std::fs::canonicalize(folder)?.join(name))
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain([0]).collect()
    }
}

/// Elsewhere every move takes the hard-link path.
#[cfg(not(any(windows, target_os = "linux", target_os = "android", target_vendor = "apple")))]
mod native {
    use std::io;
    use std::path::Path;

    pub(super) fn rename(_from: &Path, _to: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(super) fn cannot_link(error: &io::Error) -> bool {
        [io::ErrorKind::PermissionDenied, io::ErrorKind::Unsupported].contains(&error.kind())
    }
}

#[cfg(all(
    test,
    any(windows, target_os = "linux", target_os = "android", target_vendor = "apple")
))]
mod tests {
    use super::Mover;

    #[test]
    fn a_native_move_needs_no_hard_link() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        // A folder cannot be hard-linked, so only the native call moves it.
        std::fs::create_dir(&from).expect("folder");

        Mover::Native.move_if_free(&from, &to).expect("native move");

        assert!(to.is_dir(), "the folder did not move");
        assert!(!from.exists(), "the folder stayed behind");
    }
}
