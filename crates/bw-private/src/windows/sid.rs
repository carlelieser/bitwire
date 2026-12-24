//! The SID of the user this process runs as, read from its token.
#![allow(unsafe_code, reason = "a process token has no safe wrapper")]

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, HANDLE};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::core::PWSTR;

use super::Local;
use crate::UserSid;

pub fn current_user_sid() -> io::Result<UserSid> {
    let token = process_token()?;
    let user = token_user(&token)?;
    // SAFETY: `user` holds the TOKEN_USER GetTokenInformation wrote, at the
    // start of a buffer aligned for it; the SID it points at is in the same
    // buffer, which lives until the end of this function.
    let sid = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    sid_text(sid)
}

fn process_token() -> io::Result<OwnedHandle> {
    let mut token: HANDLE = null_mut();
    // SAFETY: GetCurrentProcess gives a pseudo-handle that needs no
    // closing; the system writes one handle to `token`.
    let is_open = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } != 0;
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

fn sid_text(sid: PSID) -> io::Result<UserSid> {
    let mut text: PWSTR = null_mut();
    // SAFETY: `sid` is a valid SID; the system writes one pointer to `text`.
    let is_converted = unsafe { ConvertSidToStringSidW(sid, &mut text) } != 0;
    if !is_converted {
        return Err(io::Error::last_os_error());
    }
    let _text = Local(text.cast());
    // SAFETY: `text` is the NUL-terminated string the call allocated; it is
    // read up to its NUL, and freed when `_text` drops, after this read.
    let units = unsafe {
        let mut length = 0;
        while *text.add(length) != 0 {
            length += 1;
        }
        std::slice::from_raw_parts(text, length)
    };
    let read = String::from_utf16_lossy(units);
    UserSid::parse(&read)
        .ok_or_else(|| io::Error::other(format!("the process's user SID is not a SID: {read}")))
}
