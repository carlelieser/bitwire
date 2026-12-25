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

/// The last component of a file on another host, as the person gave it:
/// never the host, the share, or a folder. `None` when `text` is no network
/// location, is a device, or names no file (`\\server\share`).
pub fn network_file_name(text: &str, is_refused_drive: &dyn Fn(char) -> bool) -> Option<String> {
    if !is_network_location(text, is_refused_drive) {
        return None;
    }
    let below_root = match Url::parse(text) {
        Ok(url) if url.scheme() == "file" => below_url_root(&url)?,
        _ => below_path_root(text)?,
    };
    below_root.into_iter().last()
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

/// The components of a `file:` URL below its host and share, or below its
/// path's own root.
fn below_url_root(url: &Url) -> Option<Vec<String>> {
    if is_other_host(url) {
        let segments = url
            .path_segments()?
            .map(|segment| percent_decode_str(segment).decode_utf8_lossy());
        return Some(
            segments
                .skip(1)
                .map(String::from)
                .filter(|name| !name.is_empty())
                .collect(),
        );
    }
    let path = percent_decode_str(url.path()).decode_utf8_lossy();
    let on_drive = path.strip_prefix('/').filter(|rest| drive_of(rest).is_some());
    below_path_root(on_drive.unwrap_or(&path))
}

/// The components of a path below `\\server\share`, `\\?\UNC\server\share`
/// or a drive; `None` for a device or volume path, or any other.
fn below_path_root(text: &str) -> Option<Vec<String>> {
    let text = text.replace('/', "\\");
    let (rest, root) = if let Some(rest) = strip_prefix_ignoring_case(&text, "\\\\?\\UNC\\") {
        (rest, 2)
    } else if let Some(rest) = text
        .strip_prefix("\\\\?\\")
        .or_else(|| text.strip_prefix("\\\\.\\"))
    {
        drive_of(rest)?;
        (rest, 1)
    } else if let Some(rest) = text.strip_prefix("\\\\") {
        (rest, 2)
    } else {
        drive_of(&text)?;
        (text.as_str(), 1)
    };
    let components = rest.split('\\').filter(|component| !component.is_empty());
    Some(components.skip(root).map(str::to_owned).collect())
}

fn strip_prefix_ignoring_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| text.get(prefix.len()..))
        .flatten()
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
