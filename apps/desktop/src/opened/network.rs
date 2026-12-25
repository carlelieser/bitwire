//! Places on another host, which a start's arguments and the lines of a
//! list they name never reach: on Windows, opening one could hand the host
//! the person's credentials. The rule fails closed.

use bw_core::locator::check_local;
use bw_core::ports::{DriveKind, DriveLetter, DrivesPort};
use percent_encoding::percent_decode_str;
use tauri::Url;

/// Whether `text` names a place the engine's own rule (`check_local`)
/// refuses: on another host, or a device or volume path, with `drives`
/// saying where a drive letter's files are.
pub fn is_network_location(text: &str, drives: &dyn DrivesPort) -> bool {
    check_local(text, drives).is_err()
}

/// The last component of a file on another host, as the person gave it:
/// never a folder; the host only for a `file:` link with no path segment.
/// `None` when `text` is no network location, is a device, or names no file
/// (`\\server\share`). A name that doesn't decode cleanly is shown never:
/// the name is then empty, and the window says "A file passed to Bitwire"
/// in its place (P-159).
pub fn network_file_name(text: &str, drives: &dyn DrivesPort) -> Option<String> {
    let name = last_component(text, drives)?;
    Some(if name.contains(char::REPLACEMENT_CHARACTER) {
        String::new()
    } else {
        name
    })
}

fn last_component(text: &str, drives: &dyn DrivesPort) -> Option<String> {
    if !is_network_location(text, drives) {
        return None;
    }
    match Url::parse(text) {
        Ok(url) if url.scheme() == "file" => {
            let last = below_url_root(&url)?.into_iter().last();
            last.or_else(|| other_host(&url))
        }
        _ => below_path_root(text)?.into_iter().last(),
    }
}

/// The host of a `file:` link with no path segment, which names it instead.
fn other_host(url: &Url) -> Option<String> {
    is_other_host(url)
        .then(|| url.host_str().map(str::to_owned))
        .flatten()
}

fn is_other_host(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| !host.is_empty() && !host.eq_ignore_ascii_case("localhost"))
}

/// The components of a `file:` URL below its host, or below its path's own
/// root. A file directly under the host has a name: `file://host/x.torrent`.
fn below_url_root(url: &Url) -> Option<Vec<String>> {
    if is_other_host(url) {
        let segments = url
            .path_segments()?
            .map(|segment| percent_decode_str(segment).decode_utf8_lossy());
        return Some(
            segments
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

/// The system's own drives: a network drive, or one whose type it can't
/// tell (no root, or unknown), is `Unknown`, so the rule fails closed.
pub(super) struct SystemDrives;

impl DrivesPort for SystemDrives {
    fn kind(&self, drive: DriveLetter) -> DriveKind {
        if is_refused_drive(drive.as_char()) {
            DriveKind::Unknown
        } else {
            DriveKind::Local
        }
    }
}

/// A network drive, or one whose type the system can't tell (no root, or
/// unknown): refused, so the rule fails closed.
#[cfg(windows)]
#[allow(unsafe_code, reason = "the system's drive type, read through its C interface")]
fn is_refused_drive(letter: char) -> bool {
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
fn is_refused_drive(_letter: char) -> bool {
    false
}
