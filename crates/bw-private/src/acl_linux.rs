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

const ACCESS: &CStr = c"system.posix_acl_access";
/// What a folder passes to what is made in it.
const DEFAULT: &CStr = c"system.posix_acl_default";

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

/// Real folders and real POSIX lists, set as `nobody`'s entries (#586).
#[cfg(test)]
mod tests {
    use std::ffi::CStr;
    use std::fs::{self, Permissions};
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use rustix::fs::{XattrFlags, getxattr, setxattr};
    use rustix::io::Errno;

    use super::{ACCESS, DEFAULT, removal};
    use crate::acl::Removal;
    use crate::{Folder, ensure_dir_private};

    const NO_ID: u32 = u32::MAX;
    const NOBODY: u32 = 65_534;
    const USER: u16 = 0x02;
    const MASK: u16 = 0x10;
    const WRITE: u16 = 0o2;

    /// A list in which the owner may do all, `nobody` and the mask
    /// `rights`, and the group and others nothing.
    fn nobodys_list(rights: u16) -> Vec<u8> {
        let entries = [
            (0x01, 7, NO_ID),
            (USER, rights, NOBODY),
            (0x04, 0, NO_ID),
            (MASK, rights, NO_ID),
            (0x20, 0, NO_ID),
        ];
        let mut bytes = 2_u32.to_le_bytes().to_vec();
        for (tag, perm, id) in entries {
            bytes.extend(u16::to_le_bytes(tag));
            bytes.extend(u16::to_le_bytes(perm));
            bytes.extend(u32::to_le_bytes(id));
        }
        bytes
    }

    fn set_list(path: &Path, name: &CStr, bytes: &[u8]) {
        setxattr(path, name, bytes, XattrFlags::empty()).expect("the list is set");
    }

    /// The list `name` of `path`; none when it has none.
    fn list(path: &Path, name: &CStr) -> Option<Vec<u8>> {
        let mut buffer = [0_u8; 256];
        match getxattr(path, name, &mut buffer[..]) {
            Ok(length) => Some(buffer[..length].to_vec()),
            Err(Errno::NODATA) => None,
            Err(error) => panic!("{name:?} of {} reads: {error}", path.display()),
        }
    }

    /// The rights of the first entry tagged `tag` in the list `bytes`.
    fn rights_of(bytes: &[u8], tag: u16) -> Option<u16> {
        bytes[4..]
            .chunks_exact(8)
            .find(|entry| u16::from_le_bytes([entry[0], entry[1]]) == tag)
            .map(|entry| u16::from_le_bytes([entry[2], entry[3]]))
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).expect("the folder reads").permissions().mode() & 0o777
    }

    fn state_of(path: &Path) -> Result<Folder, crate::Refusal> {
        ensure_dir_private(path).map(|ensured| ensured.folder)
    }

    #[test]
    fn a_removal_passes_a_list_not_there_or_not_kept_and_fails_on_any_other_error() {
        let failed = |errno| removal(Err(io::Error::from_raw_os_error(errno)));

        assert!(matches!(removal(Ok(())), Removal::Removed));
        assert!(matches!(failed(libc::ENODATA), Removal::Removed));
        assert!(matches!(failed(libc::ENOTSUP), Removal::Unkept));
        assert!(matches!(failed(libc::EPERM), Removal::Failed(_)));
        assert!(matches!(failed(libc::EROFS), Removal::Failed(_)));
    }

    #[test]
    fn a_data_folder_with_a_default_list_has_both_lists_removed_and_starts() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("data");
        fs::create_dir(&path).expect("an earlier folder");
        fs::set_permissions(&path, Permissions::from_mode(0o700)).expect("owner-only");
        set_list(&path, ACCESS, &nobodys_list(0o5));
        set_list(&path, DEFAULT, &nobodys_list(0o7));

        let state = state_of(&path);

        assert!(matches!(state, Ok(Folder::Repaired)), "{state:?}");
        assert_eq!(mode(&path), 0o700);
        assert_eq!((list(&path, ACCESS), list(&path, DEFAULT)), (None, None));
    }

    /// The level made above keeps what it inherits, but is made `0755`,
    /// which sets its mask to `r-x` (#583).
    #[test]
    fn under_a_default_list_the_level_made_above_grants_no_write_and_the_data_folder_has_no_list() {
        let dir = tempfile::tempdir().expect("temp dir");
        set_list(dir.path(), DEFAULT, &nobodys_list(0o7));
        let level = dir.path().join("level");
        let path = level.join("data");

        let state = state_of(&path);

        assert!(matches!(state, Ok(Folder::Made)), "{state:?}");
        assert_eq!(mode(&path), 0o700);
        assert_eq!((list(&path, ACCESS), list(&path, DEFAULT)), (None, None));
        assert_eq!(mode(&level), 0o755);
        let inherited = list(&level, ACCESS).expect("the level inherits nobody's entry");
        let named = rights_of(&inherited, USER).expect("nobody's entry");
        let mask = rights_of(&inherited, MASK).expect("its mask");
        assert_eq!(named & mask & WRITE, 0, "nobody may write in the level");
    }
}
