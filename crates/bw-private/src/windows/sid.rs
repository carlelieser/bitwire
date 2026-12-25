//! The SID of the user this process runs as, read from its token.
#![allow(unsafe_code, reason = "a process token has no safe wrapper")]

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, HANDLE};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::core::PWSTR;

use super::{Local, wide_text};
use crate::UserSid;

pub fn current_user_sid() -> io::Result<UserSid> {
    // SAFETY: GetCurrentProcess gives a pseudo-handle that needs no closing.
    user_of(unsafe { GetCurrentProcess() })
}

/// The user the process `id` runs as, such as the server of a pipe a
/// client opened (A-167). Another user's process, or its token, may not be
/// opened at all: that is `PermissionDenied`.
pub fn process_user_sid(id: u32) -> io::Result<UserSid> {
    // SAFETY: a plain call; the handle it returns is owned below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: OpenProcess opened the handle for this call alone.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    user_of(process.as_raw_handle())
}

fn user_of(process: HANDLE) -> io::Result<UserSid> {
    let token = process_token(process)?;
    let user = token_user(&token)?;
    // SAFETY: `user` holds the TOKEN_USER GetTokenInformation wrote, at the
    // start of a buffer aligned for it; the SID it points at is in the same
    // buffer, which lives until the end of this function.
    let sid = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    sid_text(sid)
}

fn process_token(process: HANDLE) -> io::Result<OwnedHandle> {
    let mut token: HANDLE = null_mut();
    // SAFETY: the process handle is open past the call; the system writes
    // one handle to `token`.
    let is_open = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } != 0;
    if !is_open {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: OpenProcessToken opened the handle for this call alone.
    Ok(unsafe { OwnedHandle::from_raw_handle(token) })
}

/// The token's TOKEN_USER, in `u64`s so the pointer in it is aligned.
fn token_user(token: &OwnedHandle) -> io::Result<Vec<u64>> {
    let mut size = 0;
    // SAFETY: with no buffer and a length of 0 the call only writes the
    // length it needs to `size`.
    unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut size) };
    let asked = io::Error::last_os_error();
    if asked.raw_os_error() != i32::try_from(ERROR_INSUFFICIENT_BUFFER).ok() {
        return Err(asked);
    }
    let mut buffer = vec![
        0_u64;
        usize::try_from(size)
            .expect("a token's size")
            .div_ceil(size_of::<u64>())
    ];
    // SAFETY: the buffer holds at least `size` bytes and outlives the call,
    // which writes at most that many.
    let is_read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &mut size,
        )
    } != 0;
    if is_read {
        Ok(buffer)
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The text form of a valid SID, such as the process's user or a folder's
/// owner.
pub(super) fn sid_text(sid: PSID) -> io::Result<UserSid> {
    debug_assert!(!sid.is_null(), "a NULL SID");
    let mut text: PWSTR = null_mut();
    // SAFETY: `sid` is a valid SID; the system writes one pointer to `text`.
    let is_converted = unsafe { ConvertSidToStringSidW(sid, &mut text) } != 0;
    if !is_converted {
        return Err(io::Error::last_os_error());
    }
    let _text = Local(text.cast());
    // SAFETY: `text` is the NUL-terminated string the call allocated, freed
    // when `_text` drops, after this read.
    let read = unsafe { wide_text(text) };
    UserSid::parse(&read).ok_or_else(|| io::Error::other(format!("not a SID: {read}")))
}
