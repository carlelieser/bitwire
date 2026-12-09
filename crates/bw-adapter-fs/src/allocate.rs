//! Reserving a part file's space before the first write (ARCHITECTURE §7.5,
//! `storage.preallocate`), so a full disk shows up at the start and the
//! file stays contiguous.

use std::fs::File;
use std::io;

use fs4::FileExt;

/// How much a part reserves up front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preallocate {
    /// Reserves the blocks on Linux and macOS; a sparse file on Windows,
    /// where reserving would zero-fill ahead of out-of-order writes.
    #[default]
    Auto,
    /// Reserves the blocks everywhere.
    Full,
    /// Lets the file grow as bytes arrive.
    None,
}

/// Sizes `file` to `size` as `mode` says; a filesystem that cannot reserve
/// space gets a plain size change instead.
pub(crate) fn reserve(file: &File, size: u64, mode: Preallocate) -> io::Result<()> {
    let reserved = match mode {
        Preallocate::None => return Ok(()),
        Preallocate::Full => FileExt::allocate(file, size),
        // A volume without sparse files (FAT, exFAT) just gets the size.
        Preallocate::Auto if cfg!(windows) => {
            sparse::mark(file).map_err(|_| io::ErrorKind::Unsupported.into())
        }
        Preallocate::Auto => FileExt::allocate(file, size),
    };
    match reserved {
        Err(error) if error.kind() == io::ErrorKind::Unsupported => file.set_len(size),
        Err(error) => Err(error),
        Ok(()) if file.metadata()?.len() < size => file.set_len(size),
        Ok(()) => Ok(()),
    }
}

#[cfg(not(windows))]
mod sparse {
    pub(super) fn mark(_file: &std::fs::File) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
mod sparse {
    use std::fs::File;
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use std::ptr;

    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE;

    /// Marks `file` sparse, so NTFS does not write zeros into the gap before
    /// a write past the end.
    #[allow(unsafe_code, reason = "FSCTL_SET_SPARSE has no safe wrapper")]
    pub(super) fn mark(file: &File) -> io::Result<()> {
        let mut returned = 0u32;
        // SAFETY: the handle is open for the life of `file`; FSCTL_SET_SPARSE
        // takes no input buffer and returns no output.
        let succeeded = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_SPARSE,
                ptr::null(),
                0,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if succeeded == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
