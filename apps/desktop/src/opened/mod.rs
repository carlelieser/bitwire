//! What the system hands the app to open, as text for the add dialog
//! (F-1.3), from a drop on the Dock icon or a start's arguments: links stay
//! links, a list of links is read, and any other file goes in as its path
//! for the engine to accept or refuse.

use std::fs::File;
#[cfg(unix)]
use std::fs::OpenOptions;
use std::io::Read;
use std::path::Path;

use tauri::Url;

mod arguments;

pub use arguments::{ARGUMENT_LIMIT, arguments, arguments_on, is_network_location};

/// A list longer than this is not a list of links.
const LIST_LIMIT: u64 = 1024 * 1024;
/// The most text one start's arguments give, in bytes.
pub const START_LIMIT: usize = 1024 * 1024;
const LIST_EXTENSIONS: [&str; 4] = ["txt", "text", "list", "urls"];

/// One entry per line. `read` gives a file's text, or `None` when it is
/// unreadable or is not text.
pub fn text(urls: &[Url], read: impl Fn(&Path) -> Option<String>) -> String {
    let entries: Vec<String> = urls.iter().filter_map(|url| entry(url, &read)).collect();
    entries.join("\n")
}

/// What a start's arguments give the dialog.
#[derive(Debug, PartialEq, Eq)]
pub struct StartText {
    /// One entry per line, [`START_LIMIT`] bytes at most.
    pub text: String,
    /// How many arguments were left out once that was reached; none of them
    /// is read.
    pub ignored: usize,
}

/// The text a start's arguments give, as [`text`] reads it, up to
/// [`START_LIMIT`] in all: the entry that would pass it, and every one
/// after, is ignored.
pub fn start_text(urls: &[Url], read: impl Fn(&Path) -> Option<String>) -> StartText {
    let mut entries: Vec<String> = Vec::new();
    let (mut size, mut ignored) = (0, 0);
    for url in urls {
        if ignored > 0 {
            ignored += 1;
            continue;
        }
        let Some(entry) = entry(url, &read) else {
            continue;
        };
        let grown = size + entry.len() + usize::from(!entries.is_empty());
        if grown > START_LIMIT {
            ignored = 1;
            continue;
        }
        size = grown;
        entries.push(entry);
    }
    StartText {
        text: entries.join("\n"),
        ignored,
    }
}

fn entry(url: &Url, read: &impl Fn(&Path) -> Option<String>) -> Option<String> {
    match url.scheme() {
        "file" => {
            let path = url.to_file_path().ok()?;
            Some(
                is_list(&path)
                    .then(|| read(&path))
                    .flatten()
                    .unwrap_or_else(|| path.display().to_string()),
            )
        }
        // The app's own address, for the deep links.
        "bitwire" => None,
        _ => Some(url.as_str().to_owned()),
    }
}

fn is_list(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            LIST_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
}

/// A file's text; `None` when it can't be read, is not UTF-8, or is not a
/// regular file. A pipe, a device or a folder is refused as it is opened,
/// never checked by name first, which another program could swap.
pub fn read_list(path: &Path) -> Option<String> {
    let file = open_without_waiting(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(LIST_LIMIT).read_to_string(&mut text).ok()?;
    Some(text)
}

/// A pipe with no writer would hold an ordinary open until one comes.
#[cfg(unix)]
fn open_without_waiting(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt as _;

    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
}

/// Opening a file here does not wait; a pipe is a device path, which the
/// arguments refuse.
#[cfg(not(unix))]
fn open_without_waiting(path: &Path) -> std::io::Result<File> {
    File::open(path)
}
