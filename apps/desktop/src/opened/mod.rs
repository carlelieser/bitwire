//! What the system hands the app to open, as text for the add dialog
//! (F-1.3), from a drop on the Dock icon or a start's arguments: links stay
//! links, a list of links is read, and any other file goes in as its path
//! for the engine to accept or refuse.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use bw_core::ports::{DriveKind, DriveLetter, DrivesPort};
use tauri::Url;

mod arguments;
mod list;
mod network;

pub use arguments::{
    ARGUMENT_LIMIT, arguments, arguments_on, is_device_name, is_windows_refused_name, refused_names,
    refused_names_on,
};
pub use list::read_list;
pub use network::{is_network_location, network_file_name};

/// The most text one start's arguments give, in bytes.
pub const START_LIMIT: usize = 1024 * 1024;
const LIST_EXTENSIONS: [&str; 4] = ["txt", "text", "list", "urls"];
const BYTE_ORDER_MARK: char = '\u{feff}';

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
    /// How many arguments were left out once that was reached; the first is
    /// read and dropped, and none after it is read.
    pub ignored: usize,
    /// How many lines of the lists read named a place on another host.
    pub network_lines: usize,
}

/// The text a start's arguments give, as [`text`] reads it, up to
/// [`START_LIMIT`] in all: the entry that would pass it, and every one
/// after, is ignored. A list's lines on another host are dropped, by the
/// rule its arguments are held to.
pub fn start_text(urls: &[Url], read: impl Fn(&Path) -> Option<String>) -> StartText {
    start_text_on(urls, read, &network::SystemDrives)
}

/// [`start_text`], with `drives` as for [`arguments_on`], asked once per
/// drive letter.
pub fn start_text_on(
    urls: &[Url],
    read: impl Fn(&Path) -> Option<String>,
    drives: &dyn DrivesPort,
) -> StartText {
    let network_lines = Cell::new(0);
    let drives = Remembered::new(drives);
    let read_local = |path: &Path| read(path).map(|text| local_lines(&text, &drives, &network_lines));
    let mut entries: Vec<String> = Vec::new();
    let (mut size, mut ignored) = (0, 0);
    for url in urls {
        if ignored > 0 {
            ignored += 1;
            continue;
        }
        let Some(entry) = entry(url, &read_local) else {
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
        network_lines: network_lines.get(),
    }
}

/// `text`'s lines, without those on another host, counted in `dropped`:
/// the lines the rule judges are the rows the dialog gets.
fn local_lines(text: &str, drives: &dyn DrivesPort, dropped: &Cell<usize>) -> String {
    let (network, local): (Vec<&str>, Vec<&str>) =
        list_lines(text).partition(|line| is_network_location(line, drives));
    dropped.set(dropped.get() + network.len());
    local.join("\n")
}

/// A list's lines as the add dialog reads them: each trimmed of what the
/// dialog trims, a byte-order mark included, and blank ones left out.
fn list_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(|line| line.trim_matches(is_trimmed))
        .filter(|line| !line.is_empty())
}

/// JavaScript's `trim` removes U+FEFF, which Rust's does not; U+0085,
/// which only Rust's removes, may go too, as the dialog trims nothing
/// after this.
fn is_trimmed(character: char) -> bool {
    character.is_whitespace() || character == BYTE_ORDER_MARK
}

/// `drives`, asked once per drive letter however many lines name it: on
/// Windows each answer is a call to the system.
struct Remembered<'a> {
    drives: &'a dyn DrivesPort,
    known: Mutex<HashMap<DriveLetter, DriveKind>>,
}

impl<'a> Remembered<'a> {
    fn new(drives: &'a dyn DrivesPort) -> Self {
        Self {
            drives,
            known: Mutex::default(),
        }
    }
}

impl DrivesPort for Remembered<'_> {
    fn kind(&self, drive: DriveLetter) -> DriveKind {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        *known.entry(drive).or_insert_with(|| self.drives.kind(drive))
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
