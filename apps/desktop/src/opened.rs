//! What the system hands the app to open, as text for the add dialog
//! (F-1.3), from a drop on the Dock icon or a start's arguments: links stay
//! links, a list of links is read, and any other file goes in as its path
//! for the engine to accept or refuse.

use std::io::Read;
use std::path::Path;

use tauri::Url;

/// A list longer than this is not a list of links.
const LIST_LIMIT: u64 = 1024 * 1024;
const LIST_EXTENSIONS: [&str; 4] = ["txt", "text", "list", "urls"];
/// An argument longer than this, in bytes, is neither a link nor a path.
pub const ARGUMENT_LIMIT: usize = 32 * 1024;

/// Before [`END_OF_FLAGS`], the shell's own arguments start with this; none
/// is a link or a path.
const FLAG: &str = "--";
/// Ends the shell's own flags: what follows is a link or a path, if anything.
const END_OF_FLAGS: &str = "--";

/// What a start's arguments, the program first as the system gives them,
/// ask the app to open: an absolute path as its `file:` URL, and anything
/// else with a scheme as it is. The program, the shell's own flags (up to a
/// bare `--`, which goes too), an argument over [`ARGUMENT_LIMIT`], and
/// anything else (a relative path, `~`, a pattern, a variable) are left
/// out: nothing is expanded or run.
pub fn arguments(argv: &[String]) -> Vec<Url> {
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
        .map(String::as_str)
        .filter_map(url_of)
        .collect()
}

fn url_of(argument: &str) -> Option<Url> {
    if argument.len() > ARGUMENT_LIMIT {
        return None;
    }
    let path = Path::new(argument);
    if path.is_absolute() {
        return Url::from_file_path(path).ok();
    }
    Url::parse(argument).ok()
}

/// One entry per line. `read` gives a file's text, or `None` when it is
/// unreadable or is not text.
pub fn text(urls: &[Url], read: impl Fn(&Path) -> Option<String>) -> String {
    let entries: Vec<String> = urls.iter().filter_map(|url| entry(url, &read)).collect();
    entries.join("\n")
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

/// A file's text; `None` when it can't be read or is not UTF-8.
pub fn read_list(path: &Path) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(LIST_LIMIT)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}
