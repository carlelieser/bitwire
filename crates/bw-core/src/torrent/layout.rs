//! Where a torrent's files go inside the job's folder (FEATURES F-2.10,
//! "Untrusted metadata"). A torrent's paths come from whoever made it, so
//! each component is cleaned the way a server's file name is (NFR-S5),
//! and the layout is made portable: no name is one another volume would
//! read as a separator, a parent folder, a device, or a stream, and no
//! two files share a name on a volume that ignores case or Unicode form.

use std::collections::HashMap;
use std::path::Path;

use crate::filename::sanitize;
use crate::path::{NameFolding, numbered};

/// Characters a Windows volume refuses or reads as something else, such as
/// `:` naming an NTFS stream; each becomes `_` in every layout.
const RESERVED: [char; 9] = ['/', '\\', '<', '>', ':', '"', '|', '?', '*'];

/// How names are compared: as the most forgiving volume compares them, so
/// a layout that is unique there is unique everywhere.
const FOLDING: NameFolding = NameFolding {
    is_case_insensitive: true,
    is_normalization_insensitive: true,
};

/// One path component as the torrent sent it, made safe; `None` when it
/// names no folder or file (empty, `.`, or `..`), so it is left out.
pub fn clean_component(raw: &[u8]) -> Option<String> {
    let text: String = String::from_utf8_lossy(raw)
        .chars()
        .map(|character| {
            if RESERVED.contains(&character) {
                '_'
            } else {
                character
            }
        })
        .collect();
    let trimmed = text.trim();
    let names_nothing = matches!(trimmed, "" | "." | "..");
    (!names_nothing).then(|| sanitize(trimmed))
}

/// Gives each path a place no other takes, in order: a later file whose
/// name a file or folder already has, or a folder whose name a file has,
/// is numbered as `ConflictPolicy::Rename` numbers (`name (1).ext`).
/// Folders whose names fold alike become one folder.
#[derive(Default)]
pub struct Layout {
    /// Folders by the folded path the torrent gave them, to the path they got.
    folders: HashMap<String, Vec<String>>,
    /// Folded paths given out, and whether each is a file.
    taken: HashMap<String, bool>,
    /// The last number given to each folded path, so a thousand files of
    /// one name cost a thousand steps, not half a million.
    numbers: HashMap<String, u32>,
}

impl Layout {
    /// The place of a file whose cleaned path is `path`, which is not empty.
    pub fn place(&mut self, path: &[String]) -> Vec<String> {
        let Some((name, folders)) = path.split_last() else {
            return Vec::new();
        };
        let mut placed = Vec::with_capacity(path.len());
        for depth in 0..folders.len() {
            placed = self.folder(&folders[..=depth], placed);
        }
        let file = self.free_name(&placed, name, |_| true);
        self.taken.insert(folded(&file), true);
        file
    }

    fn folder(&mut self, given: &[String], parent: Vec<String>) -> Vec<String> {
        let given_key = folded(given);
        if let Some(placed) = self.folders.get(&given_key) {
            return placed.clone();
        }
        let name = given.last().map_or("", String::as_str);
        let placed = self.free_name(&parent, name, |is_file| is_file);
        self.taken.insert(folded(&placed), false);
        self.folders.insert(given_key, placed.clone());
        placed
    }

    /// `parent` joined with `name`, numbered until no entry `clashes` takes it.
    fn free_name(&mut self, parent: &[String], name: &str, clashes: impl Fn(bool) -> bool) -> Vec<String> {
        let mut path = parent.to_vec();
        path.push(name.to_owned());
        let base = folded(&path);
        let mut number = self.numbers.get(&base).copied().unwrap_or(0);
        loop {
            if number > 0 {
                let candidate = numbered(Path::new(name), number);
                path[parent.len()] = candidate.to_string_lossy().into_owned();
            }
            let is_taken = self
                .taken
                .get(&folded(&path))
                .is_some_and(|&is_file| clashes(is_file));
            if !is_taken {
                self.numbers.insert(base, number);
                return path;
            }
            number += 1;
        }
    }
}

fn folded(path: &[String]) -> String {
    path.iter()
        .map(|component| FOLDING.key(component))
        .collect::<Vec<_>>()
        .join("/")
}
