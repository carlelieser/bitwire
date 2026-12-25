//! Reading an owner and an access list back from the system, and setting
//! the owner-only list on a folder that was already there.
#![allow(unsafe_code, reason = "security descriptors have no safe wrapper")]

use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE, INVALID_HANDLE_VALUE, WIN32_ERROR};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, READ_CONTROL,
};
use windows_sys::core::PWSTR;

use super::sid::sid_text;
use super::{Local, wide_text};
use crate::UserSid;

/// The access list of `descriptor` in SDDL, as the system writes it.
pub(super) fn dacl_text(descriptor: PSECURITY_DESCRIPTOR) -> io::Result<String> {
    let mut text: PWSTR = null_mut();
    // SAFETY: the descriptor is valid while the caller holds it; the system
    // writes one pointer to `text`, and no length is asked for.
    let is_converted = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            null_mut(),
        )
    } != 0;
    if !is_converted {
        return Err(io::Error::last_os_error());
    }
    let _text = Local(text.cast());
    // SAFETY: `text` is the NUL-terminated string just allocated, freed when
    // `_text` drops, after this read.
    Ok(unsafe { wide_text(text) })
}

/// The owner and the access list of the folder at `path`, a NUL-terminated
/// verbatim path with no link in it; no owner when the descriptor has none.
pub(super) fn folder(path: &[u16]) -> io::Result<(Option<UserSid>, String)> {
    let mut owner: PSID = null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the path is NUL-terminated and outlives the call; the owner
    // pointer points into the descriptor, which `_descriptor` frees with
    // LocalFree after both are read.
    let status = unsafe {
        GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    succeeded(status)?;
    let _descriptor = Local(descriptor);
    Ok((owner_text(owner)?, dacl_text(descriptor)?))
}

/// The owner and the access list of the open file.
pub(super) fn file(file: &File) -> io::Result<(Option<UserSid>, String)> {
    // The handle is open while `file` is borrowed, and opened with
    // GENERIC_WRITE, which holds READ_CONTROL.
    handle_security(
        file.as_raw_handle(),
        OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
    )
}

/// The owner of the link at `path` itself, not of what it names: the link
/// is opened as a reparse point, for READ_CONTROL only.
pub(super) fn link_owner(path: &[u16]) -> io::Result<Option<UserSid>> {
    let flags = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS;
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    // SAFETY: the path is NUL-terminated and outlives the call; no security
    // attributes or template are passed; OPEN_EXISTING makes nothing.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            READ_CONTROL,
            share,
            null(),
            OPEN_EXISTING,
            flags,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateFileW returned an open handle that nothing else owns.
    let link = unsafe { OwnedHandle::from_raw_handle(handle) };
    Ok(handle_security(link.as_raw_handle(), OWNER_SECURITY_INFORMATION)?.0)
}

/// The owner, and the access list when `information` asks for it, of the
/// open `handle`, which must hold READ_CONTROL.
fn handle_security(handle: HANDLE, information: u32) -> io::Result<(Option<UserSid>, String)> {
    let mut owner: PSID = null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the handle is open for the call; the owner pointer points into
    // the descriptor, which `_descriptor` frees with LocalFree after both
    // are read.
    let status = unsafe {
        GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            information,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    succeeded(status)?;
    let _descriptor = Local(descriptor);
    let list = if information & DACL_SECURITY_INFORMATION == 0 {
        String::new()
    } else {
        dacl_text(descriptor)?
    };
    Ok((owner_text(owner)?, list))
}

/// A descriptor may have no owner, as on FAT32 or exFAT: then none, never a
/// NULL handed on as a SID.
fn owner_text(owner: PSID) -> io::Result<Option<UserSid>> {
    if owner.is_null() {
        return Ok(None);
    }
    sid_text(owner).map(Some)
}

/// Gives the folder at `path` the protected access list of `descriptor`,
/// keeping its owner.
pub(super) fn set_folder(path: &[u16], descriptor: PSECURITY_DESCRIPTOR) -> io::Result<()> {
    let mut is_present = 0;
    let mut is_defaulted = 0;
    let mut dacl: *mut ACL = null_mut();
    // SAFETY: the descriptor is valid while the caller holds it; the system
    // writes a pointer into it and two flags.
    let is_read =
        unsafe { GetSecurityDescriptorDacl(descriptor, &mut is_present, &mut dacl, &mut is_defaulted) } != 0;
    if !is_read {
        return Err(io::Error::last_os_error());
    }
    if is_present == 0 || dacl.is_null() {
        return Err(io::Error::other("the owner-only descriptor holds no access list"));
    }
    let information = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
    // SAFETY: the path is NUL-terminated and the list lives in `descriptor`,
    // both past the call; no owner, group or audit list is passed, so they
    // are left as they are.
    let status = unsafe {
        SetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            information,
            null_mut(),
            null_mut(),
            dacl,
            null_mut(),
        )
    };
    succeeded(status)
}

fn succeeded(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        return Ok(());
    }
    let code = i32::try_from(status).map_err(|_| io::Error::other(format!("Windows error {status}")))?;
    Err(io::Error::from_raw_os_error(code))
}
