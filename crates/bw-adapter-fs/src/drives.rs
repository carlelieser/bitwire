//! Which drive letters are on another machine, as the system tells it.

use bw_core::ports::{DriveKind, DriveLetter, DrivesPort};

/// The system's own drives: on Windows, as `GetDriveTypeW` names them;
/// elsewhere there are no drive letters, so none is on another machine.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemDrives;

impl DrivesPort for SystemDrives {
    #[cfg(windows)]
    fn kind(&self, drive: DriveLetter) -> DriveKind {
        windows::kind(drive)
    }

    #[cfg(not(windows))]
    fn kind(&self, _drive: DriveLetter) -> DriveKind {
        DriveKind::Local
    }
}

#[cfg(windows)]
mod windows {
    use bw_core::ports::{DriveKind, DriveLetter};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows_sys::Win32::System::WindowsProgramming::{
        DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOTE, DRIVE_REMOVABLE,
    };

    /// The drive's kind; one the system cannot place, or does not have,
    /// is `Unknown`, which no file is read from.
    #[allow(unsafe_code, reason = "GetDriveTypeW has no safe wrapper")]
    pub(super) fn kind(drive: DriveLetter) -> DriveKind {
        let root: Vec<u16> = format!("{}:\\", drive.as_char())
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: the root is NUL-terminated and outlives the call.
        match unsafe { GetDriveTypeW(root.as_ptr()) } {
            DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_CDROM | DRIVE_RAMDISK => DriveKind::Local,
            DRIVE_REMOTE => DriveKind::Remote,
            _ => DriveKind::Unknown,
        }
    }
}
