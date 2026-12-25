//! What a start's arguments ask the app to open (F-1.3). A network location
//! is refused, so no argument makes the shell reach another host, and on
//! Windows so is a name it reads as a device or a stream (`COM1.txt`,
//! `NUL:.txt`), before anything opens it.

use std::ffi::OsString;
use std::path::Path;

use bw_core::ports::DrivesPort;
use percent_encoding::percent_decode_str;
use tauri::Url;

use super::network::{SystemDrives, is_network_location, network_file_name};

/// An argument longer than this, in bytes, is neither a link nor a path.
pub const ARGUMENT_LIMIT: usize = 32 * 1024;

/// Stands in a start's arguments for one that isn't valid text, whose own
/// text is never made. It holds U+FFFD, as each argument the single-instance
/// plugin rewrote does, so one rule drops and counts both (#617).
pub const NOT_UNICODE: &str = "\u{FFFD}";

/// A start's argument, or its working folder, as text; [`NOT_UNICODE`] when
/// it isn't valid text.
pub fn argument_text(argument: OsString) -> String {
    argument.into_string().unwrap_or_else(|_| NOT_UNICODE.to_owned())
}

/// How many of a start's arguments, the program first, name a file whose
/// name, or a folder's above it, isn't valid text: each holding U+FFFD.
/// None of them is opened, and nothing of what they hold is shown.
pub fn unreadable_count(argv: &[String]) -> usize {
    given(argv).filter(|argument| is_unreadable(argument)).count()
}

/// A second start's arguments as they stand against its working folder
/// `cwd`: when that folder's name isn't valid text, each relative argument
/// would name a file below it, so it stands as [`NOT_UNICODE`]. The
/// program, the shell's own flags and every other argument stay.
pub fn against_folder(mut argv: Vec<String>, cwd: &str) -> Vec<String> {
    if !is_unreadable(cwd) {
        return argv;
    }
    let mut is_before_end = true;
    for argument in argv.iter_mut().skip(1) {
        let is_flag = is_before_end && argument.starts_with(FLAG);
        if is_flag && argument == END_OF_FLAGS {
            is_before_end = false;
        } else if !is_flag && is_relative(argument) {
            NOT_UNICODE.clone_into(argument);
        }
    }
    argv
}

/// The system, and the single-instance plugin, replace what is not valid
/// text with U+FFFD, so a name holding it is not the file's.
fn is_unreadable(text: &str) -> bool {
    text.contains(char::REPLACEMENT_CHARACTER)
}

/// Neither an absolute path nor a link: a path below the working folder.
fn is_relative(argument: &str) -> bool {
    !Path::new(argument).is_absolute() && Url::parse(argument).is_err()
}

/// Before [`END_OF_FLAGS`], the shell's own arguments start with this; none
/// is a link or a path.
const FLAG: &str = "--";
/// Ends the shell's own flags: what follows is a link or a path, if anything.
const END_OF_FLAGS: &str = "--";

/// The names Windows gives its devices in any folder, whatever follows
/// them; `COM0`, `LPT0`, the superscript digits and the console's two are
/// refused too, as some Windows versions read them so.
const DEVICE_NAMES: [&str; 32] = [
    "CON",
    "PRN",
    "AUX",
    "NUL",
    "COM0",
    "COM1",
    "COM2",
    "COM3",
    "COM4",
    "COM5",
    "COM6",
    "COM7",
    "COM8",
    "COM9",
    "COM\u{b9}",
    "COM\u{b2}",
    "COM\u{b3}",
    "LPT0",
    "LPT1",
    "LPT2",
    "LPT3",
    "LPT4",
    "LPT5",
    "LPT6",
    "LPT7",
    "LPT8",
    "LPT9",
    "LPT\u{b9}",
    "LPT\u{b2}",
    "LPT\u{b3}",
    "CONIN$",
    "CONOUT$",
];

/// What a start's arguments, the program first as the system gives them,
/// ask the app to open, with the system saying which drives are refused.
pub fn arguments(argv: &[String]) -> Vec<Url> {
    arguments_on(argv, &SystemDrives)
}

/// What a start's arguments ask the app to open, with `drives` saying
/// where a drive letter's files are, a network drive or one the system can't
/// tell being refused: an absolute path as its `file:` URL, and anything else with a
/// scheme of more than one letter as it is. Left out: the program; the
/// shell's own flags, up to a bare `--`, which goes too; an argument over
/// [`ARGUMENT_LIMIT`], or whose name was not Unicode; a network location; on
/// Windows, a device's name or a name with a colon; and anything else (a
/// relative path, `C:foo`, `~`, a pattern, a variable). Nothing is expanded
/// or run.
pub fn arguments_on(argv: &[String], drives: &dyn DrivesPort) -> Vec<Url> {
    given(argv)
        .filter_map(|argument| url_of(argument, drives))
        .collect()
}

/// The names of the files on another host a start's arguments gave, one per
/// file, for the person to be told why each didn't open.
pub fn refused_names(argv: &[String]) -> Vec<String> {
    refused_names_on(argv, &SystemDrives)
}

/// [`refused_names`], with `drives` as for [`arguments_on`].
pub fn refused_names_on(argv: &[String], drives: &dyn DrivesPort) -> Vec<String> {
    given(argv)
        .filter(|argument| argument.len() <= ARGUMENT_LIMIT && !is_unreadable(argument))
        .filter_map(|argument| network_file_name(argument, drives))
        .collect()
}

/// The arguments after the program that are not the shell's own flags.
fn given(argv: &[String]) -> impl Iterator<Item = &String> {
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
}

fn url_of(argument: &str, drives: &dyn DrivesPort) -> Option<Url> {
    let is_unusable = argument.len() > ARGUMENT_LIMIT || is_unreadable(argument);
    if is_unusable || is_network_location(argument, drives) {
        return None;
    }
    let path = Path::new(argument);
    let url = if path.is_absolute() {
        Url::from_file_path(path).ok()?
    } else {
        Url::parse(argument).ok()?
    };
    let is_drive_relative = url.scheme().len() == 1;
    (!is_drive_relative && !is_refused_name(&url)).then_some(url)
}

/// On Windows, a `file:` link whose name Windows reads as a device or a
/// stream; elsewhere those are ordinary names (`aux.torrent`).
fn is_refused_name(url: &Url) -> bool {
    let path = percent_decode_str(url.path()).decode_utf8_lossy();
    cfg!(windows) && url.scheme() == "file" && is_windows_refused_name(&path)
}

/// Whether Windows would read the last component of `path` as something
/// other than a file of that name: a device's name, or a name holding a
/// colon anywhere, which names a stream or a device (`NUL:.txt`).
pub fn is_windows_refused_name(path: &str) -> bool {
    let last = last_component(path);
    last.contains(':') || is_device_name(last)
}

/// Whether the last component of `path` is a name Windows reads as a
/// device: in any case, with any extension, and with trailing dots and
/// spaces, which Windows drops.
pub fn is_device_name(path: &str) -> bool {
    let last = last_component(path);
    let stem = last.split('.').next().unwrap_or(last).trim_end_matches(' ');
    let upper = stem.to_uppercase();
    DEVICE_NAMES.contains(&upper.as_str())
}

fn last_component(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}
