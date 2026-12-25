//! What a start's arguments ask the app to open (F-1.3). A network location
//! is refused, so no argument makes the shell reach another host: on
//! Windows, reading a list there could hand the host the person's
//! credentials.

use std::path::Path;

use percent_encoding::percent_decode_str;
use tauri::Url;

/// An argument longer than this, in bytes, is neither a link nor a path.
pub const ARGUMENT_LIMIT: usize = 32 * 1024;

/// Before [`END_OF_FLAGS`], the shell's own arguments start with this; none
/// is a link or a path.
const FLAG: &str = "--";
/// Ends the shell's own flags: what follows is a link or a path, if anything.
const END_OF_FLAGS: &str = "--";

/// What a start's arguments, the program first as the system gives them,
/// ask the app to open, with the system saying which drives are remote.
pub fn arguments(argv: &[String]) -> Vec<Url> {
    arguments_on(argv, &is_remote_drive)
}

/// What a start's arguments ask the app to open, with `is_remote_drive`
/// saying whether a drive letter is a network drive: an absolute path as
/// its `file:` URL, and anything else with a scheme of more than one letter
/// as it is. Left out: the program; the shell's own flags, up to a bare
/// `--`, which goes too; an argument over [`ARGUMENT_LIMIT`], or whose name
/// was not Unicode; a network location; and anything else (a relative
/// path, `C:foo`, `~`, a pattern, a variable). Nothing is expanded or run.
pub fn arguments_on(argv: &[String], is_remote_drive: &dyn Fn(char) -> bool) -> Vec<Url> {
    let given = argv.get(1..).unwrap_or_default();
    let end = given
        .iter()
        .position(|argument| argument == END_OF_FLAGS)
        .unwrap_or(given.len());
    let (before, rest) = given.split_at(end);
    let after = rest.get(1..).unwrap_or_default();
    before
        .iter()
        .filter(|argument| !argument.starts_with(FLAG))
        .chain(after)
        .filter_map(|argument| url_of(argument, is_remote_drive))
        .collect()
}

/// The system replaces what is not Unicode with U+FFFD, so a name holding
/// it is not the file's.
fn url_of(argument: &str, is_remote_drive: &dyn Fn(char) -> bool) -> Option<Url> {
    let is_unusable = argument.len() > ARGUMENT_LIMIT || argument.contains(char::REPLACEMENT_CHARACTER);
    if is_unusable || is_network_location(argument, is_remote_drive) {
        return None;
    }
    let path = Path::new(argument);
    if path.is_absolute() {
        return Url::from_file_path(path).ok();
    }
    let url = Url::parse(argument).ok()?;
    let is_drive_relative = url.scheme().len() == 1;
    (!is_drive_relative).then_some(url)
}

/// Whether `argument` names a place on another host, as a path or a `file:`
/// URL, with `is_remote_drive` saying whether a drive letter is a network
/// drive. Anything that may be one is: the rule fails closed.
pub fn is_network_location(argument: &str, is_remote_drive: &dyn Fn(char) -> bool) -> bool {
    is_network_path(argument, is_remote_drive)
        || Url::parse(argument).is_ok_and(|url| is_network_url(&url, is_remote_drive))
}

/// `\\server\share`, `\\?\UNC\server\share`, a device or volume path, and a
/// path on a drive the system says is remote; either slash counts.
fn is_network_path(text: &str, is_remote_drive: &dyn Fn(char) -> bool) -> bool {
    let text = text.replace('/', "\\");
    let Some(rest) = text.strip_prefix("\\\\") else {
        return drive_of(&text).is_some_and(is_remote_drive);
    };
    match rest.strip_prefix("?\\").or_else(|| rest.strip_prefix(".\\")) {
        Some(verbatim) => drive_of(verbatim).is_none_or(is_remote_drive),
        None => true,
    }
}

/// A `file:` URL naming a host other than this one, or a network path.
fn is_network_url(url: &Url, is_remote_drive: &dyn Fn(char) -> bool) -> bool {
    if url.scheme() != "file" {
        return false;
    }
    let is_other_host = url
        .host_str()
        .is_some_and(|host| !host.is_empty() && !host.eq_ignore_ascii_case("localhost"));
    let path = percent_decode_str(url.path()).decode_utf8_lossy();
    let on_drive = path.strip_prefix('/').unwrap_or(&path);
    is_other_host || is_network_path(&path, is_remote_drive) || is_network_path(on_drive, is_remote_drive)
}

/// The drive letter a path starts with, as `C:`.
fn drive_of(text: &str) -> Option<char> {
    let mut characters = text.chars();
    let letter = characters.next().filter(char::is_ascii_alphabetic)?;
    (characters.next() == Some(':')).then_some(letter)
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "the system's drive type, read through its C interface")]
fn is_remote_drive(letter: char) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows_sys::Win32::System::WindowsProgramming::DRIVE_REMOTE;

    let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
    // SAFETY: `root` is a NUL-terminated wide string that outlives the call.
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
}

/// Only Windows has drive letters.
#[cfg(not(windows))]
fn is_remote_drive(_letter: char) -> bool {
    false
}
