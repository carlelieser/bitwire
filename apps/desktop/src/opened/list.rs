//! Reading a list of links named by a drop or a start: only a regular file
//! on a disk, judged on the open file and never by its name first, which
//! another program could swap.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// A list longer than this is not a list of links.
const LIST_LIMIT: u64 = 1024 * 1024;

/// A file's text; `None` when it can't be read, is not UTF-8, or is not a
/// regular file: a pipe, a device or a folder is refused once it is open.
pub fn read_list(path: &Path) -> Option<String> {
    let file = open_without_waiting(path).ok()?;
    if !is_regular(&file) {
        return None;
    }
    let mut text = String::new();
    file.take(LIST_LIMIT).read_to_string(&mut text).ok()?;
    Some(without_byte_order_mark(text))
}

/// Notepad and PowerShell 5 start a UTF-8 file with a byte-order mark, which
/// is no part of its first line.
fn without_byte_order_mark(text: String) -> String {
    match text.strip_prefix(super::BYTE_ORDER_MARK) {
        Some(rest) => rest.to_owned(),
        None => text,
    }
}

/// A pipe with no writer would hold an ordinary open until one comes, and a
/// terminal opened without `O_NOCTTY` can become the shell's own.
#[cfg(unix)]
fn open_without_waiting(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt as _;

    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
}

/// Windows has no open that refuses a device; the arguments refuse device
/// names and paths before this, and [`is_regular`] checks the open file.
#[cfg(not(unix))]
fn open_without_waiting(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

#[cfg(not(windows))]
fn is_regular(file: &File) -> bool {
    file.metadata().is_ok_and(|metadata| metadata.is_file())
}

/// Windows' `is_file` means only "not a folder or a link", so the open
/// handle must also be a disk file; anything else, or no answer, is refused.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the open file's type, read through the system's C interface"
)]
fn is_regular(file: &File) -> bool {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_DISK, GetFileType};

    // SAFETY: the handle is the open file's own, valid while `file` lives.
    let is_disk = unsafe { GetFileType(file.as_raw_handle()) == FILE_TYPE_DISK };
    is_disk && file.metadata().is_ok_and(|metadata| metadata.is_file())
}
