//! Windows and freedesktop systems, through the `trash` crate. The crate
//! restores an item to the folder and name the item names, checking that
//! name only on freedesktop systems, so the file comes back into a folder
//! of its own and a no-replace move takes it on (see [`Staging`]).

use std::collections::HashSet;
use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind, Trashed};
use trash::TrashItem;
use trash::os_limited::{list, restore_all};

use crate::noreplace::Mover;
use crate::trash::handle;
use crate::trash::staging::Staging;

/// Trashes `path` and finds the item the Trash made of it: the one with
/// its name that was not there before.
pub fn take(path: &Path) -> Result<Trashed, StorageError> {
    let before = stamp::before(path)?;
    let held = held_as(path, "trash")?;
    trash::TrashContext::new()
        .delete(path)
        .map_err(|error| failure("trash", path, &error))?;
    let items = list().map_err(|error| failure("trash", path, &error))?;
    let name = path.file_name().unwrap_or_default();
    let taken = items
        .into_iter()
        .find(|item| item.name == name && !held.contains(&id(item)));
    Ok(taken.map_or(Trashed::Final, |item| {
        Trashed::Restorable(handle::join(&stamp::of(before, &item), &id(&item)))
    }))
}

/// Brings the item `trashed` names back to `path`, never over a file there.
pub fn give_back(trashed: &str, path: &Path, mover: Mover) -> Result<(), StorageError> {
    let (stamp, held) = handle::split(trashed, path)?;
    let items = list().map_err(|error| failure("restore", path, &error))?;
    let item = items
        .into_iter()
        .find(|item| id(item) == held && stamp::matches(stamp, item))
        .ok_or_else(|| handle::gone(path))?;
    let staging = Staging::beside(path)?;
    let item = TrashItem {
        original_parent: staging.folder().to_owned(),
        name: path.file_name().unwrap_or_default().to_owned(),
        ..item
    };
    restore_all([item]).map_err(|error| failure("restore", path, &error))?;
    staging.settle(path, mover, |staged| take(staged).map(drop))
}

/// The ids of the items the Trash holds under `path`'s file name.
fn held_as(path: &Path, operation: &'static str) -> Result<HashSet<String>, StorageError> {
    let name = path.file_name().unwrap_or_default();
    let items = list().map_err(|error| failure(operation, path, &error))?;
    Ok(items.iter().filter(|item| item.name == name).map(id).collect())
}

fn id(item: &TrashItem) -> String {
    item.id.to_string_lossy().into_owned()
}

fn failure(operation: &'static str, path: &Path, error: &trash::Error) -> StorageError {
    StorageError {
        kind: StorageErrorKind::Other,
        operation,
        path: Some(path.to_owned()),
        message: error.to_string(),
    }
}

/// Tells an item from a later one the Trash gives the same id once it was
/// emptied: by the file's identity on freedesktop systems, whose Trash
/// renames the file within its volume and dates deletions only with a
/// feature this build leaves out.
#[cfg(unix)]
mod stamp {
    use std::path::{Path, PathBuf};

    use bw_core::ports::StorageError;
    use trash::TrashItem;

    use crate::io::storage_error;
    use crate::trash::handle;

    pub fn before(path: &Path) -> Result<String, StorageError> {
        handle::identity(path).map_err(|error| storage_error("trash", path, &error))
    }

    pub fn of(before: String, _item: &TrashItem) -> String {
        before
    }

    pub fn matches(stamp: &str, item: &TrashItem) -> bool {
        handle::identity(&in_trash(item)).is_ok_and(|found| found == stamp)
    }

    /// The freedesktop Trash keeps `files/NAME` beside `info/NAME.trashinfo`,
    /// which is the item's id.
    fn in_trash(item: &TrashItem) -> PathBuf {
        let info = Path::new(&item.id);
        let trash = info.parent().and_then(Path::parent).unwrap_or(info);
        trash.join("files").join(info.file_stem().unwrap_or_default())
    }
}

/// By the deletion time the Recycle Bin records for each item.
#[cfg(windows)]
mod stamp {
    use std::path::Path;

    use bw_core::ports::StorageError;
    use trash::TrashItem;

    pub fn before(_path: &Path) -> Result<String, StorageError> {
        Ok(String::new())
    }

    pub fn of(_before: String, item: &TrashItem) -> String {
        item.time_deleted.to_string()
    }

    pub fn matches(stamp: &str, item: &TrashItem) -> bool {
        item.time_deleted.to_string() == stamp
    }
}
