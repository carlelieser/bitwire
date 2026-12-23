//! Links, and resolving a part's place beneath a folder through them as
//! the fs adapter does: a link that stays beneath the folder is followed,
//! one that leads out of it (an absolute one included) is refused, and
//! one at the part's own name is never followed.

use std::path::{Component, Path, PathBuf};

use bw_core::path::TargetPath;
use bw_core::ports::{Beneath, StorageError, StorageErrorKind, placed_names};

use super::{MemoryStorage, State, error};

const OPERATION: &str = "prepare_beneath";

/// More links in a row than any real volume follows.
const MAX_HOPS: usize = 40;

impl MemoryStorage {
    /// Puts a link at `at` that points to `points_to`, as `ln -s` would:
    /// a relative `points_to` is read from the link's folder.
    pub fn put_link(&self, at: impl Into<PathBuf>, points_to: impl Into<PathBuf>) {
        self.lock().links.insert(at.into(), points_to.into());
    }
}

impl State {
    /// Where the part of `file` goes, every link above it followed.
    pub(super) fn resolve_beneath(&self, file: &Beneath) -> Result<TargetPath, StorageError> {
        let names = placed_names(&file.placed);
        let names = names.ok_or_else(|| error(StorageErrorKind::NotFound, OPERATION, None))?;
        let (last, parents) = names.split_last().expect("a placed path has a name");
        let mut at = file.folder.clone();
        for name in parents {
            at = self.follow(&file.folder, at.join(name))?;
        }
        let target = TargetPath::new(at.join(last))
            .map_err(|_| error(StorageErrorKind::NotFound, OPERATION, Some(&at)))?;
        if self.links.contains_key(&target.part_path()) {
            let part = target.part_path();
            return Err(error(StorageErrorKind::Other, OPERATION, Some(&part)));
        }
        Ok(target)
    }

    /// `path` with the links at it followed, while they stay beneath `root`.
    fn follow(&self, root: &Path, mut path: PathBuf) -> Result<PathBuf, StorageError> {
        for _ in 0..MAX_HOPS {
            let Some(points_to) = self.links.get(&path) else {
                return Ok(path);
            };
            let folder = path.parent().unwrap_or(root);
            let resolved = lexical(&folder.join(points_to));
            if points_to.is_absolute() || !resolved.starts_with(root) {
                return Err(error(StorageErrorKind::PermissionDenied, OPERATION, Some(&path)));
            }
            path = resolved;
        }
        Err(error(StorageErrorKind::Other, OPERATION, Some(&path)))
    }
}

/// `path` with `.` and `..` worked out by name alone.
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
