//! The folders a line with no path names by their role, and the client's
//! way to name them in full again.

use std::path::Path;

/// The data folder, on a line with no path.
pub const DATA_FOLDER: &str = "the data folder";
/// The folder `config.toml` is read from, when it is not the data folder,
/// on a line with no path.
pub const CONFIG_FOLDER: &str = "the config folder";

/// `text`, a line with no path ([`super::Form::Unnamed`]), with each folder
/// it names by its role written in full: `data` and `config` are the
/// folders the client asked the engine for. `engine.db in the data folder`
/// becomes the path of `engine.db` in `data`.
pub fn in_full(text: &str, data: &Path, config: &Path) -> String {
    let mut written = String::new();
    let mut rest = text;
    while let Some((at, role, folder)) = next_role(rest, data, config) {
        let before = &rest[..at];
        let (lead, path) = match before.strip_suffix(" in ") {
            Some(lead) => {
                let start = lead.rfind(' ').map_or(0, |space| space + 1);
                (&lead[..start], folder.join(&lead[start..]))
            }
            None => (before, folder.to_path_buf()),
        };
        written.push_str(lead);
        written.push_str(&path.display().to_string());
        rest = &rest[at + role.len()..];
    }
    written.push_str(rest);
    written
}

/// The first role `text` names: where, its words, and its folder.
fn next_role<'a>(text: &str, data: &'a Path, config: &'a Path) -> Option<(usize, &'static str, &'a Path)> {
    [(DATA_FOLDER, data), (CONFIG_FOLDER, config)]
        .into_iter()
        .filter_map(|(role, folder)| text.find(role).map(|at| (at, role, folder)))
        .min_by_key(|(at, ..)| *at)
}
