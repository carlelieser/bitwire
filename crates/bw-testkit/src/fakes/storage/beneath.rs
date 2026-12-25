//! Resolves a part's place as the fs adapter does: the folder itself may
//! be a link, but beneath it no link is followed.

use std::path::{Component, Path, PathBuf};

use bw_core::path::TargetPath;
use bw_core::ports::{Beneath, StorageError, StorageErrorKind, placed_names};

use super::{MemoryStorage, State, error};

impl MemoryStorage {
    /// A relative `points_to` is read from the link's folder, as `ln -s` does.
    pub fn put_link(&self, at: impl Into<PathBuf>, points_to: impl Into<PathBuf>) {
        self.lock().links.insert(at.into(), points_to.into());
    }

    pub fn has_link(&self, at: &std::path::Path) -> bool {
        self.lock().links.contains_key(at)
    }
}

impl State {
    pub(super) fn resolve_beneath(
        &self,
        file: &Beneath,
        operation: &'static str,
    ) -> Result<TargetPath, StorageError> {
        let names = placed_names(&file.placed);
        let names = names.ok_or_else(|| error(StorageErrorKind::NotFound, operation, None))?;
        let (last, parents) = names.split_last().expect("a placed path has a name");
        let mut at = self.followed(&file.folder);
        for name in parents {
            at.push(name);
            if self.links.contains_key(&at) {
                return Err(error(StorageErrorKind::PermissionDenied, operation, Some(&at)));
            }
        }
        let target = TargetPath::new(at.join(last));
        let target = target.map_err(|_| error(StorageErrorKind::NotFound, operation, None))?;
        let part = target.part_path();
        if self.links.contains_key(&part) {
            return Err(error(StorageErrorKind::PermissionDenied, operation, Some(&part)));
        }
        Ok(target)
    }
}

impl State {
    fn followed(&self, folder: &Path) -> PathBuf {
        let mut at = folder.to_path_buf();
        // More links in a row than any real volume follows.
        for _ in 0..40 {
            let Some(points_to) = self.links.get(&at) else {
                break;
            };
            at = lexical(&at.parent().unwrap_or(&at).join(points_to));
        }
        at
    }
}

fn lexical(path: &Path) -> PathBuf {
    let mut resolved = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            other => resolved.push(other),
        }
    }
    resolved
}
