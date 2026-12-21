//! The Windows clipboard: its sequence number, and its Unicode text.
#![allow(
    unsafe_code,
    reason = "the clipboard of Win32 has no safe wrapper in windows-sys"
)]

use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

use super::{Access, Read};

pub fn change_count() -> Result<i64, String> {
    // SAFETY: takes no arguments and touches no memory of ours.
    Ok(i64::from(unsafe { GetClipboardSequenceNumber() }))
}

pub fn access() -> Access {
    Access::Allowed
}

/// Keeps the clipboard open for as short as one read, and closes it however that ends.
struct Open;

impl Open {
    fn new() -> Result<Self, String> {
        // SAFETY: a null window asks for the clipboard for the calling task.
        if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
            return Err("Another program is using the clipboard.".to_owned());
        }
        Ok(Self)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: the clipboard was opened by this task.
        unsafe { CloseClipboard() };
    }
}

#[allow(clippy::unused_async)]
pub async fn read() -> Result<Read, String> {
    // SAFETY: only asks about a format.
    if unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT)) } == 0 {
        return Ok(Read::None);
    }
    let _open = Open::new()?;
    // SAFETY: the clipboard is open; the handle is the system's and the lock keeps it valid until unlocked.
    unsafe {
        let handle = GetClipboardData(u32::from(CF_UNICODETEXT));
        if handle.is_null() {
            return Ok(Read::None);
        }
        let start = GlobalLock(handle).cast::<u16>().cast_const();
        if start.is_null() {
            return Err("The clipboard text can't be locked.".to_owned());
        }
        let mut length = 0;
        while *start.add(length) != 0 {
            length += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(start, length));
        GlobalUnlock(handle);
        Ok(Read::Text { text })
    }
}
