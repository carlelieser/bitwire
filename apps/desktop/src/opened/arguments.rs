//! What a start's arguments ask the app to open. Network locations, and on
//! Windows device or stream names (`COM1.txt`, `NUL:.txt`), are refused first.

use std::ffi::OsString;
use std::path::Path;

use bw_core::ports::DrivesPort;
use percent_encoding::percent_decode_str;
use tauri::Url;

use super::network::{SystemDrives, is_network_location, network_file_name};

pub const ARGUMENT_LIMIT: usize = 32 * 1024;

/// Stands in for an argument that isn't valid text. It holds U+FFFD, like the
/// arguments the single-instance plugin rewrote, so one rule drops both (#617).
pub const NOT_UNICODE: &str = "\u{FFFD}";

pub fn argument_text(argument: OsString) -> String {
    argument.into_string().unwrap_or_else(|_| NOT_UNICODE.to_owned())
}

pub fn unreadable_count(argv: &[String]) -> usize {
    given(argv).filter(|argument| is_unreadable(argument)).count()
}

/// A relative argument under an unreadable `cwd` would name a file below it.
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

/// The system and the single-instance plugin replace invalid text with U+FFFD.
fn is_unreadable(text: &str) -> bool {
    text.contains(char::REPLACEMENT_CHARACTER)
}

fn is_relative(argument: &str) -> bool {
    !Path::new(argument).is_absolute() && Url::parse(argument).is_err()
}

const FLAG: &str = "--";
const END_OF_FLAGS: &str = "--";

/// Includes `COM0`, `LPT0`, superscript digits and the console names, which some Windows versions treat as devices.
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

pub fn arguments(argv: &[String]) -> Vec<Url> {
    arguments_on(argv, &SystemDrives)
}

/// Relative paths, `C:foo`, `~`, patterns and variables are dropped; nothing is expanded or run.
pub fn arguments_on(argv: &[String], drives: &dyn DrivesPort) -> Vec<Url> {
    given(argv)
        .filter_map(|argument| url_of(argument, drives))
        .collect()
}

pub fn refused_names(argv: &[String]) -> Vec<String> {
    refused_names_on(argv, &SystemDrives)
}

pub fn refused_names_on(argv: &[String], drives: &dyn DrivesPort) -> Vec<String> {
    given(argv)
        .filter(|argument| argument.len() <= ARGUMENT_LIMIT && !is_unreadable(argument))
        .filter_map(|argument| network_file_name(argument, drives))
        .collect()
}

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

/// Windows-only: elsewhere these are ordinary names (`aux.torrent`).
fn is_refused_name(url: &Url) -> bool {
    let path = percent_decode_str(url.path()).decode_utf8_lossy();
    cfg!(windows) && url.scheme() == "file" && is_windows_refused_name(&path)
}

/// A colon anywhere names a stream or device (`NUL:.txt`).
pub fn is_windows_refused_name(path: &str) -> bool {
    let last = last_component(path);
    last.contains(':') || is_device_name(last)
}

/// Windows ignores case, any extension, and trailing dots and spaces.
pub fn is_device_name(path: &str) -> bool {
    let last = last_component(path);
    let stem = last.split('.').next().unwrap_or(last).trim_end_matches(' ');
    let upper = stem.to_uppercase();
    DEVICE_NAMES.contains(&upper.as_str())
}

fn last_component(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}
