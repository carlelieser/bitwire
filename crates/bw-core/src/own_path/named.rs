use std::path::Path;

pub const DATA_FOLDER: &str = "the data folder";
pub const CONFIG_FOLDER: &str = "the config folder";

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

fn next_role<'a>(text: &str, data: &'a Path, config: &'a Path) -> Option<(usize, &'static str, &'a Path)> {
    [(DATA_FOLDER, data), (CONFIG_FOLDER, config)]
        .into_iter()
        .filter_map(|(role, folder)| text.find(role).map(|at| (at, role, folder)))
        .min_by_key(|(at, ..)| *at)
}
