//! What a start's arguments ask the app to open (F-1.3).

use std::path::Path;

use tauri::Url;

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
