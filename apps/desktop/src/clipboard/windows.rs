//! The Windows clipboard: its sequence number, and its Unicode text.
#![allow(
    unsafe_code,
    reason = "the clipboard of Win32 has no safe wrapper in windows-sys"
)]

use std::sync::Arc;

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW,
};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

use super::board::{Access, Board};
use super::busy::{self, Busy};
use super::guard::{self, Copied, Skip};

/// The formats apps register to keep what they copy from clipboard monitors
/// and the clipboard history.
const EXCLUDE: &str = "ExcludeClipboardContentFromMonitorProcessing";
const HISTORY: &str = "CanIncludeInClipboardHistory";

pub struct Clipboard {
    clock: Arc<dyn ClockPort>,
}

impl Clipboard {
    pub fn new(clock: Arc<dyn ClockPort>) -> Self {
        Self { clock }
    }
}

#[async_trait]
impl Board for Clipboard {
    async fn access(&self) -> Result<Access, String> {
        Ok(Access::Allowed)
    }

    async fn change_count(&self) -> Result<u64, String> {
        // SAFETY: takes no arguments and touches no memory of ours.
        Ok(u64::from(unsafe { GetClipboardSequenceNumber() }))
    }

    async fn read(&self) -> Result<Copied, String> {
        // SAFETY: only asks about a format.
        if unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT)) } == 0 {
            return Ok(Copied::Skipped(Skip::NoText));
        }
        busy::retry(self.clock.as_ref(), read_open).await
    }
}

/// Reads with the clipboard open, all in one go on this thread.
fn read_open() -> Result<Copied, Busy> {
    let _open = Open::new()?;
    if is_private() {
        return Ok(Copied::Skipped(Skip::Private));
    }
    Ok(unicode_text())
}

/// Keeps the clipboard open for as short as one read, and closes it however that ends.
struct Open;

impl Open {
    fn new() -> Result<Self, Busy> {
        // SAFETY: a null window asks for the clipboard for the calling task.
        if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
            return Err(Busy);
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

fn format(name: &str) -> u32 {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` ends in NUL and outlives the call.
    unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
}

/// Whether the copying app asked monitors and the history to leave it alone.
fn is_private() -> bool {
    // SAFETY: only asks about a format.
    let is_excluded = unsafe { IsClipboardFormatAvailable(format(EXCLUDE)) } != 0;
    is_excluded || guard::is_kept_from_history(history_value())
}

/// The `DWORD` in `CanIncludeInClipboardHistory`, if the copying app set one.
fn history_value() -> Option<u32> {
    let mut value = None;
    with_data(format(HISTORY), |bytes| {
        value = bytes
            .get(..4)
            .map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]]));
    });
    value
}

fn unicode_text() -> Copied {
    let mut copied = Copied::Skipped(Skip::NoText);
    with_data(u32::from(CF_UNICODETEXT), |bytes| {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .take(guard::MAX_BYTES + 1)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        copied = guard::admit_utf16(&units);
    });
    copied
}

/// Lends the bytes of the clipboard's data in `format`, bounded by the size
/// of its memory, while it is locked. The clipboard must be open.
fn with_data(format: u32, lend: impl FnOnce(&[u8])) {
    // SAFETY: the clipboard is open; the handle is the system's, and the lock
    // keeps it valid and its `GlobalSize` bytes readable until unlocked.
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return;
        }
        let start = GlobalLock(handle).cast::<u8>().cast_const();
        if start.is_null() {
            return;
        }
        lend(std::slice::from_raw_parts(start, GlobalSize(handle)));
        GlobalUnlock(handle);
    }
}
