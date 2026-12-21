//! A volume's label, else its drive, on Windows.

use std::path::Path;
use std::ptr;

use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};

use super::drives;

/// Room for a volume root or label; `MAX_PATH` plus the terminator.
const BUFFER_LEN: usize = 261;

/// The label of the volume the folder is on; else the root that volume is
/// mounted at, such as `D:`; else the folder's own drive or share.
pub(super) fn volume_name(folder: &Path) -> String {
    let path = drives::plain(&folder.to_string_lossy());
    let root = volume_root(&path)
        .or_else(|| drives::root_of(&path))
        .unwrap_or_else(|| path.clone());
    let label = label_of(&root).unwrap_or_default();
    drives::name(&root, &label)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// The root of the volume that holds `path`, which is a folder when a
/// volume is mounted in one.
#[allow(unsafe_code, reason = "GetVolumePathNameW has no safe wrapper")]
fn volume_root(path: &str) -> Option<String> {
    let mut buffer = [0u16; BUFFER_LEN];
    // SAFETY: the path is NUL-terminated and the buffer length is passed.
    let succeeded =
        unsafe { GetVolumePathNameW(wide(path).as_ptr(), buffer.as_mut_ptr(), BUFFER_LEN as u32) };
    (succeeded != 0).then(|| from_wide(&buffer))
}

/// The volume's label; `None` when the volume has none to read.
#[allow(unsafe_code, reason = "GetVolumeInformationW has no safe wrapper")]
fn label_of(root: &str) -> Option<String> {
    let mut label = [0u16; BUFFER_LEN];
    // SAFETY: the root is NUL-terminated, the label buffer length is passed,
    // and every other output is null, which the function allows.
    let succeeded = unsafe {
        GetVolumeInformationW(
            wide(root).as_ptr(),
            label.as_mut_ptr(),
            BUFFER_LEN as u32,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        )
    };
    (succeeded != 0).then(|| from_wide(&label))
}
