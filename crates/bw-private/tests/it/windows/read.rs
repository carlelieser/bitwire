//! Reading back what Windows made: the access list and the owner as SDDL,
//! and the user's SID as `whoami` gives it.
#![allow(unsafe_code, reason = "reading an access list back has no safe wrapper")]

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::null_mut;

use bw_private::pipe_security;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, INVALID_HANDLE_VALUE, LocalFree, WIN32_ERROR};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
};
use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_INBOUND;
use windows_sys::Win32::System::Pipes::{CreateNamedPipeW, PIPE_TYPE_BYTE};
use windows_sys::core::PWSTR;

pub(super) fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// The access list as SDDL, split into its flags (`P` for protected) and
/// its entries.
pub(super) struct Read {
    pub(super) flags: String,
    pub(super) entries: String,
}

pub(super) fn read_back(status: WIN32_ERROR, descriptor: PSECURITY_DESCRIPTOR) -> Read {
    assert_eq!(status, ERROR_SUCCESS, "read the security descriptor");
    let mut text: PWSTR = null_mut();
    // SAFETY: the descriptor is the one the system just returned; one
    // pointer is written to `text`, and no length is asked for.
    let is_converted = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            null_mut(),
        )
    } != 0;
    assert!(is_converted, "as SDDL: {}", std::io::Error::last_os_error());
    // SAFETY: `text` is the NUL-terminated string just allocated; it is read
    // to its NUL, then it and the descriptor are freed once each.
    let sddl = unsafe {
        let mut length = 0;
        while *text.add(length) != 0 {
            length += 1;
        }
        let sddl = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast::<c_void>());
        LocalFree(descriptor);
        sddl
    };
    split(&sddl)
}

pub(super) fn split(sddl: &str) -> Read {
    let list = sddl.strip_prefix("D:").expect("a DACL");
    let (flags, entries) = list.split_at(list.find('(').expect("entries"));
    Read {
        flags: flags.to_owned(),
        entries: entries.to_owned(),
    }
}

pub(super) fn access_list(path: &Path) -> Read {
    let name = wide(path.as_os_str());
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the name is NUL-terminated and outlives the call; only the
    // descriptor is asked for, and `read_back` frees it.
    let status = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    read_back(status, descriptor)
}

/// The user's SID, from `whoami /user`: `"machine\\user","S-1-5-…"`. None
/// for an account the system writes by an alias.
pub(super) fn user_sid() -> Option<String> {
    let said = std::process::Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .expect("run whoami");
    let said = String::from_utf8(said.stdout).expect("UTF-8");
    let sid = said
        .trim()
        .rsplit(',')
        .next()
        .expect("a SID")
        .trim_matches('"')
        .to_owned();
    assert!(sid.starts_with("S-1-"), "whoami said {said}");
    let is_aliased = sid.starts_with("S-1-5-21-") && (sid.ends_with("-500") || sid.ends_with("-501"));
    (!is_aliased).then_some(sid)
}

/// Says, on stderr, that a test asserted nothing.
#[allow(clippy::print_stderr, reason = "a skipped test says so, and why")]
pub(super) fn skipped() {
    eprintln!("skipped: the system writes this account by an alias, which no literal SID matches");
}

/// The owner of `path`, as SDDL's `O:` gives it.
pub(super) fn owner(path: &Path) -> String {
    let name = wide(path.as_os_str());
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the name is NUL-terminated and outlives the call; only the
    // descriptor is asked for, and it is freed once below.
    let status = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    assert_eq!(status, ERROR_SUCCESS, "read the owner");
    let mut text: PWSTR = null_mut();
    // SAFETY: the descriptor is the one just returned; one pointer is
    // written to `text`, freed once with it below.
    let sddl = unsafe {
        let is_converted = ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            OWNER_SECURITY_INFORMATION,
            &mut text,
            null_mut(),
        ) != 0;
        assert!(is_converted, "as SDDL: {}", std::io::Error::last_os_error());
        let mut length = 0;
        while *text.add(length) != 0 {
            length += 1;
        }
        let sddl = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast::<c_void>());
        LocalFree(descriptor);
        sddl
    };
    sddl.strip_prefix("O:").expect("an owner").to_owned()
}

/// `flags` is `OICI` for a folder, which its files inherit, else empty.
pub(super) fn assert_owner_only(read: &Read, flags: &str) {
    let Some(sid) = user_sid() else {
        skipped();
        return;
    };
    assert!(read.flags.contains('P'), "not protected: {}", read.flags);
    assert_eq!(read.entries, format!("(A;{flags};FA;;;{sid})(A;{flags};FA;;;SY)"));
}

pub(super) fn owner_only_pipe() -> OwnedHandle {
    let mut security = pipe_security().expect("the pipe's attributes");
    let name = wide(format!(r"\\.\pipe\bw-private-test-{}", std::process::id()).as_ref());
    // SAFETY: the name is NUL-terminated, and the attributes live in
    // `security` past the call.
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_INBOUND,
            PIPE_TYPE_BYTE,
            1,
            0,
            0,
            0,
            security.as_mut_ptr().cast::<SECURITY_ATTRIBUTES>(),
        )
    };
    assert_ne!(
        handle,
        INVALID_HANDLE_VALUE,
        "make the pipe: {}",
        std::io::Error::last_os_error()
    );
    // SAFETY: CreateNamedPipeW returned an open handle nothing else owns.
    unsafe { OwnedHandle::from_raw_handle(handle) }
}

pub(super) fn handle_access_list(handle: &OwnedHandle) -> Read {
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the handle is open; only the descriptor is asked for, and
    // `read_back` frees it.
    let status = unsafe {
        GetSecurityInfo(
            handle.as_raw_handle(),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    read_back(status, descriptor)
}
