//! Telling a link from other refusals, and how many names a part has.

use std::ffi::OsStr;
use std::fs::File;
use std::io;

use cap_std::fs::Dir;

use super::Refusal;

/// `error` from opening `name` in `parent` without following a link: a
/// link refused when one is there, else the error itself.
pub(super) fn refusal(parent: &Dir, name: &OsStr, error: io::Error) -> Refusal {
    match parent.symlink_metadata(name) {
        Ok(metadata) if metadata.file_type().is_symlink() => Refusal::Link,
        _ => Refusal::Failed(error),
    }
}

/// How many names the open `file` has.
#[cfg(unix)]
pub(super) fn count(file: &File) -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(file.metadata()?.nlink())
}

/// How many names the open `file` has, read from its handle, as cap-fs-ext
/// reads it only on a nightly build there.
#[cfg(windows)]
#[allow(unsafe_code, reason = "GetFileInformationByHandle has no safe wrapper")]
pub(super) fn count(file: &File) -> io::Result<u64> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open for the life of `file`, and `information`
    // is a writable struct of the type the call fills.
    let read = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut information) };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(u64::from(information.nNumberOfLinks))
}
