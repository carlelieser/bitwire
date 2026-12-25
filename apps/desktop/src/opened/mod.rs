//! Turns what the system hands the app (a Dock drop or a start's arguments)
//! into text for the add dialog: links stay links, lists are read, and other
//! files go in as paths for the engine to judge.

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

pub const START_LIMIT: usize = 1024 * 1024;
const LIST_EXTENSIONS: [&str; 4] = ["txt", "text", "list", "urls"];
const BYTE_ORDER_MARK: char = '\u{feff}';
/// Comment marker, as in `text/uri-list`.
const COMMENT: char = '#';

pub fn text(urls: &[Url], read: impl Fn(&Path) -> Option<String>) -> String {
    dropped(urls, read).text
}

type Elsewhere = Vec<String>;

#[derive(Debug, PartialEq, Eq)]
pub struct Dropped {
    pub text: String,
    pub empty_lists: Vec<String>,
    pub elsewhere_lists: Elsewhere,
    pub network_lines: usize,
    /// #617
    pub not_unicode: usize,
}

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

#[derive(Debug, PartialEq, Eq)]
pub struct StartText {
    pub text: String,
    pub ignored: usize,
    pub network_lines: usize,
    pub empty_lists: Vec<String>,
    pub elsewhere_lists: Elsewhere,
    pub not_unicode: usize,
}

pub fn start_text(urls: &[Url], read: impl Fn(&Path) -> Option<String>) -> StartText {
    start_text_on(urls, read, &network::SystemDrives)
}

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

fn local_lines(text: &str, drives: &dyn DrivesPort, dropped: &Cell<usize>) -> String {
    let links = list_lines(text).filter(|line| !line.starts_with(COMMENT));
    let (network, local): (Vec<&str>, Vec<&str>) = links.partition(|line| is_network_location(line, drives));
    dropped.set(dropped.get() + network.len());
    local.join("\n")
}

fn list_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(|line| line.trim_matches(is_trimmed))
        .filter(|line| !line.is_empty())
}

/// Matches the dialog's JavaScript `trim`, which removes U+FEFF and Rust's does not.
fn is_trimmed(character: char) -> bool {
    character.is_whitespace() || character == BYTE_ORDER_MARK
}

/// Asks `drives` once per drive letter, as each answer is a system call on Windows.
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

enum Entry {
    Text(String),
    EmptyList(String),
    ElsewhereList(String),
    NotUnicode,
}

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
        "bitwire" => None,
        _ => Some(Entry::Text(url.as_str().to_owned())),
    }
}

fn has_link(text: &str) -> bool {
    list_lines(text).any(|line| !line.starts_with(COMMENT))
}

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
