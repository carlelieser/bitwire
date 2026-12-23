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

/// A folder of a layout: its parent, by its index among the layout's
/// folders, and its name there. Folder 0 is the job's folder itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub parent: u32,
    pub name: String,
}

/// Where a file goes: the folder it is in, and its name there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub folder: u32,
    pub name: String,
}

/// The folders of a layout, each named once below its parent, so a deep
/// path costs one folder for each of its components, however many files
/// it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders(Vec<Folder>);

impl Default for Folders {
    fn default() -> Self {
        Self(vec![Folder {
            parent: 0,
            name: String::new(),
        }])
    }
}

impl Folders {
    pub fn as_slice(&self) -> &[Folder] {
        &self.0
    }

    /// The components from the job's folder down to `placed`.
    pub fn path<'a>(&'a self, placed: &'a Placed) -> Vec<&'a str> {
        let mut path = vec![placed.name.as_str()];
        let mut at = placed.folder;
        while let Some(folder) = self.0.get(at as usize).filter(|_| at != 0) {
            path.push(&folder.name);
            at = folder.parent;
        }
        path.reverse();
        path
    }

    fn add(&mut self, parent: u32, name: String) -> u32 {
        let id = u32::try_from(self.0.len()).unwrap_or(u32::MAX);
        self.0.push(Folder { parent, name });
        id
    }
}

/// A name in a folder, as a volume that ignores case and form compares it.
type Key = (u32, String);

/// Gives each path a place no other takes, in order: a later file whose
/// name a file or folder already has, or a folder whose name a file has,
/// is numbered as `ConflictPolicy::Rename` numbers (`name (1).ext`).
/// Folders whose names fold alike become one folder.
#[derive(Default)]
pub struct Layout {
    folders: Folders,
    /// The folder each folder the torrent names became, by its placed
    /// parent and its folded name as given.
    given: HashMap<Key, u32>,
    /// Names given out in each folder: `None` for a file, else the folder.
    taken: HashMap<Key, Option<u32>>,
    /// The last number given to a name, so a thousand files of one name
    /// cost a thousand steps, not half a million.
    numbers: HashMap<Key, u32>,
    /// The folder each folder component, as the torrent sent it, became
    /// below its placed parent, so each is cleaned and folded once.
    listed: HashMap<(u32, Box<[u8]>), u32>,
}

impl Layout {
    /// The place of a file whose cleaned path, from the job's folder, is
    /// `path`, which is not empty.
    pub fn place(&mut self, path: &[String]) -> Placed {
        let Some((name, folders)) = path.split_last() else {
            return Placed {
                folder: 0,
                name: String::new(),
            };
        };
        let folder = folders.iter().fold(0, |parent, given| self.folder(parent, given));
        self.file(folder, name)
    }

    /// The place of a file a torrent lists at `listed` below its folder
    /// `root`, each folder component cleaned once however many files it
    /// holds; `None` when nothing of `listed` is left once cleaned.
    pub fn place_listed(&mut self, root: &str, listed: &[&[u8]]) -> Option<Placed> {
        let (raw_name, raw_folders) = listed.split_last()?;
        let Some(name) = clean_component(raw_name) else {
            return self.place_cleaned(root, listed);
        };
        let top = self.folder(0, root);
        let folder = raw_folders
            .iter()
            .fold(top, |parent, raw| self.listed_folder(parent, raw));
        Some(self.file(folder, &name))
    }

    pub fn folders(&self) -> &Folders {
        &self.folders
    }

    pub fn into_folders(self) -> Folders {
        self.folders
    }

    fn place_cleaned(&mut self, root: &str, listed: &[&[u8]]) -> Option<Placed> {
        let cleaned = listed.iter().filter_map(|raw| clean_component(raw));
        let path: Vec<String> = std::iter::once(root.to_owned()).chain(cleaned).collect();
        (path.len() > 1).then(|| self.place(&path))
    }

    fn file(&mut self, folder: u32, name: &str) -> Placed {
        let name = self.free_name(parent_key(folder, name), name, |_| true);
        self.taken.insert(parent_key(folder, &name), None);
        Placed { folder, name }
    }

    fn listed_folder(&mut self, parent: u32, raw: &[u8]) -> u32 {
        let key = (parent, Box::from(raw));
        if let Some(&folder) = self.listed.get(&key) {
            return folder;
        }
        let folder = clean_component(raw).map_or(parent, |given| self.folder(parent, &given));
        self.listed.insert(key, folder);
        folder
    }

    fn folder(&mut self, parent: u32, given: &str) -> u32 {
        let given_key = parent_key(parent, given);
        if let Some(&placed) = self.given.get(&given_key) {
            return placed;
        }
        let name = self.free_name(given_key.clone(), given, Option::is_none);
        let key = parent_key(parent, &name);
        let placed = match self.taken.get(&key) {
            Some(&Some(folder)) => folder,
            _ => {
                let folder = self.folders.add(parent, name);
                self.taken.insert(key, Some(folder));
                folder
            }
        };
        self.given.insert(given_key, placed);
        placed
    }

    /// `name` in the folder of `base`, numbered until no entry `clashes`
    /// takes it.
    fn free_name(&mut self, base: Key, name: &str, clashes: impl Fn(&Option<u32>) -> bool) -> String {
        let mut number = self.numbers.get(&base).copied().unwrap_or(0);
        loop {
            let candidate = if number == 0 {
                name.to_owned()
            } else {
                numbered(Path::new(name), number).to_string_lossy().into_owned()
            };
            let is_taken = self
                .taken
                .get(&parent_key(base.0, &candidate))
                .is_some_and(&clashes);
            if !is_taken {
                if number > 0 {
                    self.numbers.insert(base, number);
                }
                return candidate;
            }
            number += 1;
        }
    }
}

fn parent_key(parent: u32, name: &str) -> Key {
    (parent, FOLDING.key(name))
}
