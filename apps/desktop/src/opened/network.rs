//! Places on another host, which a start's arguments and the lines of a
//! list they name never reach: on Windows, opening one could hand the host
//! the person's credentials. The rule fails closed.

use percent_encoding::percent_decode_str;
use tauri::Url;

/// Whether `text` names a place on another host, as a path or a `file:`
/// URL, with `is_refused_drive` saying whether a drive letter is a network
/// drive or one the system can't tell. A device or volume path counts.
pub fn is_network_location(text: &str, is_refused_drive: &dyn Fn(char) -> bool) -> bool {
    is_network_path(text, is_refused_drive)
        || Url::parse(text).is_ok_and(|url| is_network_url(&url, is_refused_drive))
}

/// `\\server\share`, `\\?\UNC\server\share`, a device or volume path, and a
/// path on a refused drive; either slash counts.
fn is_network_path(text: &str, is_refused_drive: &dyn Fn(char) -> bool) -> bool {
    let text = text.replace('/', "\\");
    let Some(rest) = text.strip_prefix("\\\\") else {
        return drive_of(&text).is_some_and(is_refused_drive);
    };
    match rest.strip_prefix("?\\").or_else(|| rest.strip_prefix(".\\")) {
        Some(verbatim) => drive_of(verbatim).is_none_or(is_refused_drive),
        None => true,
    }
}

/// A `file:` URL naming a host other than this one, or a network path.
fn is_network_url(url: &Url, is_refused_drive: &dyn Fn(char) -> bool) -> bool {
    if url.scheme() != "file" {
        return false;
    }
    let path = percent_decode_str(url.path()).decode_utf8_lossy();
    let on_drive = path.strip_prefix('/').unwrap_or(&path);
    is_other_host(url)
        || is_network_path(&path, is_refused_drive)
        || is_network_path(on_drive, is_refused_drive)
}

fn is_other_host(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| !host.is_empty() && !host.eq_ignore_ascii_case("localhost"))
}

/// The drive letter a path starts with, as `C:`.
pub(super) fn drive_of(text: &str) -> Option<char> {
    let mut characters = text.chars();
    let letter = characters.next().filter(char::is_ascii_alphabetic)?;
    (characters.next() == Some(':')).then_some(letter)
}

/// A network drive, or one whose type the system can't tell (no root, or
/// unknown): refused, so the rule fails closed.
#[cfg(windows)]
#[allow(unsafe_code, reason = "the system's drive type, read through its C interface")]
pub(super) fn is_refused_drive(letter: char) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows_sys::Win32::System::WindowsProgramming::{
        DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE,
    };

    let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
    // SAFETY: `root` is a NUL-terminated wide string that outlives the call.
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    ![DRIVE_FIXED, DRIVE_REMOVABLE, DRIVE_CDROM, DRIVE_RAMDISK].contains(&kind)
}

/// Only Windows has drive letters.
#[cfg(not(windows))]
pub(super) fn is_refused_drive(_letter: char) -> bool {
    false
}
