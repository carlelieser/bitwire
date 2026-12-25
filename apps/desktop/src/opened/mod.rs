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
    ARGUMENT_LIMIT, NOT_UNICODE, against_folder, argument_text, arguments, arguments_on, is_device_name,
    is_windows_refused_name, refused_names, refused_names_on, unreadable_count,
};
pub use list::read_list;
pub use network::{is_network_location, network_file_name};

/// The most text one start's arguments give, in bytes.
pub const START_LIMIT: usize = 1024 * 1024;
const LIST_EXTENSIONS: [&str; 4] = ["txt", "text", "list", "urls"];
const BYTE_ORDER_MARK: char = '\u{feff}';
/// A list's line that starts with it is a comment, as in `text/uri-list`.
const COMMENT: char = '#';

/// One entry per line. `read` gives a file's text, or `None` when it is
/// unreadable or is not text.
pub fn text(urls: &[Url], read: impl Fn(&Path) -> Option<String>) -> String {
    dropped(urls, read).text
}

/// Names of the lists read whose every link is on another host, as found.
type Elsewhere = Vec<String>;

/// What a drop on the Dock icon gives the dialog.
#[derive(Debug, PartialEq, Eq)]
pub struct Dropped {
    /// One entry per line, as [`text`].
    pub text: String,
    /// The names of the lists read that hold no link, each left out of
    /// `text`: the person is told about each, never given an empty dialog.
    pub empty_lists: Vec<String>,
    /// The names of the lists read whose every link is on another host,
    /// each left out of `text` (P-149).
    pub elsewhere_lists: Elsewhere,
    /// How many lines of the lists read were on another host.
    pub network_lines: usize,
    /// How many files dropped have a path that isn't valid text: none is in
    /// `text`, and nothing of their paths goes on (#617).
    pub not_unicode: usize,
}

/// [`text`], with the names of the lists that held nothing to add.
pub fn dropped(urls: &[Url], read: impl Fn(&Path) -> Option<String>) -> Dropped {
    let network_lines = Cell::new(0);
    let drives = Remembered::new(&network::SystemDrives);
    let local = |text: &str| local_lines(text, &drives, &network_lines);
    let mut entries = Vec::new();
    let mut dropped = Dropped {
        text: String::new(),
        empty_lists: Vec::new(),
        elsewhere_lists: Vec::new(),
        network_lines: 0,
        not_unicode: 0,
    };
    for entry in urls.iter().filter_map(|url| entry(url, &read, &local)) {
        match entry {
            Entry::Text(text) => entries.push(text),
            Entry::EmptyList(name) => dropped.empty_lists.push(name),
            Entry::ElsewhereList(name) => dropped.elsewhere_lists.push(name),
            Entry::NotUnicode => dropped.not_unicode += 1,
        }
    }
    dropped.text = entries.join("\n");
    dropped.network_lines = network_lines.get();
    dropped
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
    /// The names of the lists read that hold no link, none of them in
    /// `text`.
    pub empty_lists: Vec<String>,
    /// The names of the lists read whose every link is on another host,
    /// none of them in `text` (P-149).
    pub elsewhere_lists: Elsewhere,
    /// How many `file:` links name a path that isn't valid text, as
    /// [`Dropped`]'s.
    pub not_unicode: usize,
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
    let local = |text: &str| local_lines(text, &drives, &network_lines);
    let mut gathered = Gathered::default();
    for url in urls {
        if gathered.ignored > 0 {
            gathered.ignored += 1;
            continue;
        }
        match entry(url, &read, &local) {
            None => {}
            Some(Entry::EmptyList(name)) => gathered.empty_lists.push(name),
            Some(Entry::ElsewhereList(name)) => gathered.elsewhere_lists.push(name),
            Some(Entry::Text(entry)) => gathered.push(entry),
            Some(Entry::NotUnicode) => gathered.not_unicode += 1,
        }
    }
    gathered.start_text(network_lines.get())
}

/// A start's entries as they are read, up to [`START_LIMIT`].
#[derive(Default)]
struct Gathered {
    entries: Vec<String>,
    size: usize,
    ignored: usize,
    empty_lists: Vec<String>,
    elsewhere_lists: Elsewhere,
    not_unicode: usize,
}

impl Gathered {
    /// Keeps `entry`, unless it would pass the limit: then it is ignored, as
    /// is every one after it.
    fn push(&mut self, entry: String) {
        let grown = self.size + entry.len() + usize::from(!self.entries.is_empty());
        if grown > START_LIMIT {
            self.ignored = 1;
            return;
        }
        self.size = grown;
        self.entries.push(entry);
    }

    fn start_text(self, network_lines: usize) -> StartText {
        StartText {
            text: self.entries.join("\n"),
            ignored: self.ignored,
            network_lines,
            empty_lists: self.empty_lists,
            elsewhere_lists: self.elsewhere_lists,
            not_unicode: self.not_unicode,
        }
    }
}

/// `text`'s lines, without comments and those on another host, counted in
/// `dropped`: the lines the rule judges are the rows the dialog gets.
fn local_lines(text: &str, drives: &dyn DrivesPort, dropped: &Cell<usize>) -> String {
    let links = list_lines(text).filter(|line| !line.starts_with(COMMENT));
    let (network, local): (Vec<&str>, Vec<&str>) = links.partition(|line| is_network_location(line, drives));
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

/// What one URL gives the dialog.
enum Entry {
    Text(String),
    /// A list with no link in it, by its file's name.
    EmptyList(String),
    /// A list whose every link is on another host, by its file's name.
    ElsewhereList(String),
    /// A `file:` link whose path isn't valid text: counted, never shown.
    NotUnicode,
}

/// A list's own text goes through `refine` once it is known to hold a link.
fn entry(
    url: &Url,
    read: &impl Fn(&Path) -> Option<String>,
    refine: &dyn Fn(&str) -> String,
) -> Option<Entry> {
    match url.scheme() {
        "file" => {
            let path = url.to_file_path().ok()?;
            let Some(shown) = path.to_str() else {
                return Some(Entry::NotUnicode);
            };
            let list = is_list(&path).then(|| read(&path)).flatten();
            Some(match list {
                Some(text) if !has_link(&text) => Entry::EmptyList(file_name(&path)),
                Some(text) => match refine(&text) {
                    kept if kept.is_empty() => Entry::ElsewhereList(file_name(&path)),
                    kept => Entry::Text(kept),
                },
                None => Entry::Text(shown.to_owned()),
            })
        }
        // The app's own address, for the deep links.
        "bitwire" => None,
        _ => Some(Entry::Text(url.as_str().to_owned())),
    }
}

/// Whether a list has a line that is not blank and not a `#` comment.
fn has_link(text: &str) -> bool {
    list_lines(text).any(|line| !line.starts_with(COMMENT))
}

/// Asked only of a path that is valid text, whose name is too.
fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned()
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
