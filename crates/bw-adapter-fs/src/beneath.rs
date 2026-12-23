//! Opening a part beneath a folder, as a torrent's parts open: `cap-std`
//! resolves every component inside the folder, and `cap-fs-ext` keeps the
//! part's own name from following a link.

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_core::path::PART_EXTENSION;
use bw_core::ports::{Beneath, Preallocate, StorageError, StorageErrorKind, placed_names};
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};

use crate::allocate;
use crate::io::storage_error;
use crate::part::part_path;
use crate::parts::OpenPart;
use crate::writer::Queue;

const OPERATION: &str = "prepare_beneath";

/// Where `file` is beneath its folder, as `prepare` would name it.
pub(crate) fn target_of(file: &Beneath) -> PathBuf {
    file.placed
        .split('/')
        .fold(file.folder.clone(), |path, name| path.join(name))
}

/// Opens or creates the part of `file` without truncating it.
pub(crate) fn open_part_beneath(
    file: &Beneath,
    size: Option<u64>,
    preallocate: Preallocate,
) -> Result<OpenPart, StorageError> {
    let target = target_of(file);
    let path = part_path(&target);
    let names = placed_names(&file.placed).ok_or_else(|| StorageError {
        kind: StorageErrorKind::NotFound,
        operation: OPERATION,
        path: Some(target.clone()),
        message: "not a path beneath the folder".to_owned(),
    })?;
    let failed = |error: io::Error| storage_error(OPERATION, &path, &error);
    let opened = open_names(&file.folder, &names).map_err(failed)?;
    if let Some(size) = size {
        allocate::reserve(&opened, size, preallocate).map_err(failed)?;
    }
    Ok(OpenPart {
        target,
        queue: Arc::new(Queue::new(path, opened)),
        is_finished: false,
    })
}

fn open_names(folder: &Path, names: &[&str]) -> io::Result<File> {
    let (last, parents) = names.split_last().ok_or(io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(folder)?;
    let mut parent = Dir::open_ambient_dir(folder, ambient_authority())?;
    if !parents.is_empty() {
        let below: PathBuf = parents.iter().collect();
        parent.create_dir_all(&below)?;
        parent = parent.open_dir(&below)?;
    }
    let mut name = OsString::from(last);
    name.push(".");
    name.push(PART_EXTENSION);
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    options.follow(FollowSymlinks::No);
    Ok(parent.open_with(name, &options)?.into_std())
}
