use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bw_core::ports::Trashed;

/// Trashed files by the name the Trash gave them, with the path they had.
#[derive(Debug, Default)]
pub(super) struct TrashBin {
    held: HashMap<u64, (PathBuf, Vec<u8>)>,
    next: u64,
    /// Whether nothing taken can come back.
    pub is_final: bool,
}

const PREFIX: &str = "trashed-";

impl TrashBin {
    pub fn take(&mut self, path: &Path, data: Vec<u8>) -> Trashed {
        self.next += 1;
        self.held.insert(self.next, (path.to_owned(), data));
        if self.is_final {
            return Trashed::Final;
        }
        Trashed::Restorable(format!("{PREFIX}{}", self.next))
    }

    pub fn give_back(&mut self, name: &str) -> Option<Vec<u8>> {
        let number = name.strip_prefix(PREFIX)?.parse().ok()?;
        self.held.remove(&number).map(|(_, data)| data)
    }

    /// The contents of the file taken last from `path`.
    pub fn newest(&self, path: &Path) -> Option<Vec<u8>> {
        let from_path = self.held.iter().filter(|(_, (from, _))| from == path);
        let newest = from_path.max_by_key(|(number, _)| **number);
        newest.map(|(_, (_, data))| data.clone())
    }
}
