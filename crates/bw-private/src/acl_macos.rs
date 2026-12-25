//! macOS extended access lists, read as `acl_to_text` writes them and
//! removed by giving the path an empty list (A-167). libc has no binding
//! for these libSystem calls, so they are declared here. No rule lives
//! here: [`crate::acl`] decides.
#![allow(
    unsafe_code,
    reason = "the acl(3) calls have no binding in libc or any crate in the lock"
)]

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;

use crate::acl::{AccessList, acl_lets_others_change, parse_acl_text};

/// `ACL_TYPE_EXTENDED` of `<sys/acl.h>`, the only type macOS keeps.
const ACL_TYPE_EXTENDED: c_int = 0x0000_0100;

unsafe extern "C" {
    fn acl_get_file(path: *const c_char, kind: c_int) -> *mut c_void;
    fn acl_to_text(acl: *mut c_void, length: *mut isize) -> *mut c_char;
    fn acl_init(count: c_int) -> *mut c_void;
    fn acl_set_file(path: *const c_char, kind: c_int, acl: *mut c_void) -> c_int;
    fn acl_free(object: *mut c_void) -> c_int;
}

/// What acl(3) allocated, freed with `acl_free` once.
struct Allocated(*mut c_void);

impl Drop for Allocated {
    fn drop(&mut self) {
        // SAFETY: the pointer came from an acl(3) call documented to be
        // freed with acl_free, and is freed here only.
        unsafe { acl_free(self.0) };
    }
}

/// The list of the thing at `path` as text; none when it has none.
fn text(path: &Path) -> io::Result<Option<String>> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: the path is NUL-ended and outlives the call.
    let acl = unsafe { acl_get_file(path.as_ptr(), ACL_TYPE_EXTENDED) };
    if acl.is_null() {
        let error = io::Error::last_os_error();
        // ENOENT: the thing is there (the caller read it) but has no list.
        return match error.kind() {
            io::ErrorKind::NotFound => Ok(None),
            _ => Err(error),
        };
    }
    let acl = Allocated(acl);
    // SAFETY: the list is valid while `acl` holds it; no length is asked.
    let text = unsafe { acl_to_text(acl.0, null_mut()) };
    if text.is_null() {
        return Err(io::Error::last_os_error());
    }
    let text = Allocated(text.cast());
    // SAFETY: acl_to_text returns a NUL-ended string, alive until freed.
    let read = unsafe { CStr::from_ptr(text.0.cast::<c_char>()) };
    Ok(Some(read.to_string_lossy().into_owned()))
}

/// The thing at `path` has an extended list with any entry in it.
pub(crate) fn has_extended(path: &Path) -> io::Result<bool> {
    Ok(text(path)?.is_some_and(|text| !parse_acl_text(&text).is_empty()))
}

/// The list of the folder at `path` allows anyone but `trusted` a right
/// that changes what it holds.
pub(crate) fn lets_others_change(path: &Path, trusted: &[u32]) -> io::Result<bool> {
    Ok(text(path)?.is_some_and(|text| acl_lets_others_change(&parse_acl_text(&text), trusted)))
}

/// The folder's extended list, as reading it went.
pub(crate) fn access_list(path: &Path) -> AccessList {
    match text(path) {
        Ok(None) => AccessList::Absent,
        Ok(Some(text)) => AccessList::Extended(parse_acl_text(&text)),
        Err(_) => AccessList::Unread,
    }
}

/// The mode's group bits are the group's own on macOS: a list is kept
/// beside the mode, not in it.
pub(crate) fn base_mode(_: &Path, mode: u32) -> io::Result<u32> {
    Ok(mode)
}

/// Removes the whole extended list of the thing at `path`: the owner's own
/// entries add nothing to its owner-only mode.
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: acl_init makes an empty list, freed by `empty`.
    let empty = unsafe { acl_init(0) };
    if empty.is_null() {
        return Err(io::Error::last_os_error());
    }
    let empty = Allocated(empty);
    // SAFETY: the path is NUL-ended and the list valid, both past the call.
    let status = unsafe { acl_set_file(path.as_ptr(), ACL_TYPE_EXTENDED, empty.0) };
    if status != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
