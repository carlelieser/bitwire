//! Which drive letters are on another machine, as the system tells it.

use bw_core::ports::{DriveKind, DriveLetter, DrivesPort};

/// `GetDriveTypeW`'s answers that name a drive, as `winbase.h` numbers them.
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;

/// The system's own drives: on Windows, as `GetDriveTypeW` names them;
/// elsewhere there are no drive letters, so none is on another machine.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemDrives;

impl DrivesPort for SystemDrives {
    #[cfg(windows)]
    fn kind(&self, drive: DriveLetter) -> DriveKind {
        kind_of(windows::drive_type(drive))
    }

    #[cfg(not(windows))]
    fn kind(&self, _drive: DriveLetter) -> DriveKind {
        DriveKind::Local
    }
}

/// The kind of a drive `GetDriveTypeW` answered `drive_type` for; one
/// the system cannot place, or does not have, is `Unknown`, which no file
/// is read from.
#[cfg_attr(
    not(any(windows, test)),
    expect(dead_code, reason = "only Windows asks the system for drive types")
)]
fn kind_of(drive_type: u32) -> DriveKind {
    match drive_type {
        DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_CDROM | DRIVE_RAMDISK => DriveKind::Local,
        DRIVE_REMOTE => DriveKind::Remote,
        _ => DriveKind::Unknown,
    }
}

#[cfg(windows)]
mod windows {
    use bw_core::ports::DriveLetter;
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows_sys::Win32::System::WindowsProgramming as system;

    const _: () = assert!(super::DRIVE_REMOVABLE == system::DRIVE_REMOVABLE);
    const _: () = assert!(super::DRIVE_FIXED == system::DRIVE_FIXED);
    const _: () = assert!(super::DRIVE_REMOTE == system::DRIVE_REMOTE);
    const _: () = assert!(super::DRIVE_CDROM == system::DRIVE_CDROM);
    const _: () = assert!(super::DRIVE_RAMDISK == system::DRIVE_RAMDISK);

    /// What `GetDriveTypeW` answers for the drive's root.
    #[allow(unsafe_code, reason = "GetDriveTypeW has no safe wrapper")]
    pub(super) fn drive_type(drive: DriveLetter) -> u32 {
        let root: Vec<u16> = format!("{}:\\", drive.as_char())
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: the root is NUL-terminated and outlives the call.
        unsafe { GetDriveTypeW(root.as_ptr()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_on_this_machine_is_local() {
        let types = [DRIVE_FIXED, DRIVE_REMOVABLE, DRIVE_CDROM, DRIVE_RAMDISK];

        assert_eq!(types.map(kind_of), [DriveKind::Local; 4]);
    }

    #[test]
    fn a_mapped_network_drive_is_remote() {
        assert_eq!(kind_of(DRIVE_REMOTE), DriveKind::Remote);
    }

    #[test]
    fn a_drive_the_system_cannot_place_or_does_not_have_is_unknown() {
        let types = [0, 1, 7, u32::MAX];

        assert_eq!(types.map(kind_of), [DriveKind::Unknown; 4]);
    }
}
