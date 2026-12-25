//! Linux POSIX access lists, read from and removed as the extended
//! attributes `system.posix_acl_access` and `system.posix_acl_default`
//! through libc (A-167). No rule lives here: [`crate::acl`] decides.
#![allow(
    unsafe_code,
    reason = "getxattr and removexattr have no safe binding in the lock"
)]

use std::ffi::{CStr, CString};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;

use crate::acl::{AccessList, PosixList, Removal, is_extended_posix, posix_base_mode, remove_posix_lists};

pub(crate) const ACCESS: &CStr = c"system.posix_acl_access";
/// What a folder passes to what is made in it.
pub(crate) const DEFAULT: &CStr = c"system.posix_acl_default";

/// The attribute's value; none when the thing has none, or its volume
/// keeps no lists.
fn value(path: &Path, name: &CStr) -> io::Result<Option<Vec<u8>>> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: both strings are NUL-ended and outlive the call; a null
    // buffer of length 0 asks for the value's length only.
    let length = unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), null_mut(), 0) };
    let Ok(length) = usize::try_from(length) else {
        return absent(io::Error::last_os_error());
    };
    let mut buffer = vec![0_u8; length];
    // SAFETY: the buffer holds `length` bytes, the most the call writes.
    let read = unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), buffer.as_mut_ptr().cast(), length) };
    let Ok(read) = usize::try_from(read) else {
        return absent(io::Error::last_os_error());
    };
    buffer.truncate(read);
    Ok(Some(buffer))
}

/// No such attribute, or a volume that keeps none: no list.
fn absent<T>(error: io::Error) -> io::Result<Option<T>> {
    match error.raw_os_error() {
        Some(libc::ENODATA | libc::ENOTSUP) => Ok(None),
        _ => Err(error),
    }
}

/// The thing at `path` has a list beyond its mode's three entries, or a
/// default list that passes entries to what is made in it.
pub(crate) fn has_extended(path: &Path) -> io::Result<bool> {
    let is_extended = value(path, ACCESS)?.is_some_and(|bytes| is_extended_posix(&bytes));
    Ok(is_extended || value(path, DEFAULT)?.is_some())
}

/// Linux folders above are checked by their mode: a named entry that may
/// write shows in the group bits through the mask. Their list is read only
/// when the user's private group decides ([`access_list`]).
pub(crate) fn lets_others_change(_: &Path, _: &[u32]) -> io::Result<bool> {
    Ok(false)
}

/// The folder's `system.posix_acl_access`: none on a volume that keeps no
/// lists, and not read on any other failure.
pub(crate) fn access_list(path: &Path) -> AccessList {
    match value(path, ACCESS) {
        Ok(None) => AccessList::Absent,
        Ok(Some(bytes)) => AccessList::Posix(bytes),
        Err(_) => AccessList::Unread,
    }
}

/// `mode` with its group bits as the group's own entry gives them.
pub(crate) fn base_mode(path: &Path, mode: u32) -> io::Result<u32> {
    Ok(value(path, ACCESS)?.map_or(mode, |bytes| posix_base_mode(mode, &bytes)))
}

/// Removes both lists, leaving the mode's three entries
/// ([`remove_posix_lists`]).
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    remove_posix_lists(|list| {
        // SAFETY: both strings are NUL-ended and outlive the call.
        let status = unsafe { libc::removexattr(path.as_ptr(), attribute(list).as_ptr()) };
        removal(if status == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        })
    })
}

fn attribute(list: PosixList) -> &'static CStr {
    match list {
        PosixList::Access => ACCESS,
        PosixList::Default => DEFAULT,
    }
}

/// How one `removexattr` went: a list the thing did not have is gone too.
fn removal(removed: io::Result<()>) -> Removal {
    let Err(error) = removed else {
        return Removal::Removed;
    };
    match error.raw_os_error() {
        Some(libc::ENODATA) => Removal::Removed,
        Some(libc::ENOTSUP) => Removal::Unkept,
        _ => Removal::Failed(error),
    }
}

/// Real folders with real lists are in `crate::tests::linux`.
#[cfg(test)]
mod tests {
    use std::io;

    use super::removal;
    use crate::acl::Removal;

    #[test]
    fn a_removal_passes_a_list_not_there_or_not_kept_and_fails_on_any_other_error() {
        let failed = |errno| removal(Err(io::Error::from_raw_os_error(errno)));

        assert!(matches!(removal(Ok(())), Removal::Removed));
        assert!(matches!(failed(libc::ENODATA), Removal::Removed));
        assert!(matches!(failed(libc::ENOTSUP), Removal::Unkept));
        assert!(matches!(failed(libc::EPERM), Removal::Failed(_)));
        assert!(matches!(failed(libc::EROFS), Removal::Failed(_)));
    }
}
