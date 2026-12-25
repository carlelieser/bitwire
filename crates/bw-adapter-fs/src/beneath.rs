//! Opening a part beneath a folder, as a torrent's parts open. The folder
//! itself is opened by its path once, following links, as the person's own
//! choice (A-70); beneath it, every folder on the way is made and opened
//! one name at a time with no link followed, each beneath the last, and
//! the part's own name never follows a link either (A-67). A part is made
//! only where its name is free, so it is never an existing hard link; one
//! reopened with more than one name is refused, never written (A-70).

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_core::path::PART_EXTENSION;
use bw_core::ports::{Beneath, Preallocate, StorageError, StorageErrorKind, placed_names};
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};

use crate::allocate;
use crate::io::storage_error;
use crate::part::part_path;
use crate::parts::OpenPart;
use crate::writer::Queue;

mod links;

/// Why a part beneath a folder did not open.
enum Refusal {
    /// A link at a folder on the way or at the part's own name.
    Link,
    /// The part has another name too, so writing it would write that file.
    Linked,
    Failed(io::Error),
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

impl Refusal {
    fn error(self, operation: &'static str, path: &Path) -> StorageError {
        let (kind, message) = match self {
            Self::Link => (StorageErrorKind::PermissionDenied, "a link is not followed"),
            Self::Linked => (StorageErrorKind::PartLinked, "the part has another name too"),
            Self::Failed(error) => return storage_error(operation, path, &error),
        };
        StorageError {
            kind,
            operation,
            path: Some(path.to_owned()),
            message: message.to_owned(),
        }
    }
}

/// Where `file` is beneath its folder, as `prepare` would name it.
pub(crate) fn target_of(file: &Beneath) -> PathBuf {
    file.placed
        .split('/')
        .fold(file.folder.clone(), |path, name| path.join(name))
}

/// Opens the part of `file`, making it when there is none, without
/// truncating it.
pub(crate) fn open_part_beneath(
    file: &Beneath,
    size: Option<u64>,
    preallocate: Preallocate,
) -> Result<OpenPart, StorageError> {
    const OPERATION: &str = "prepare_beneath";
    let target = target_of(file);
    let path = part_path(&target);
    let (parent, name) = part_parent(file, OPERATION)?;
    let opened = open_or_make(&parent, &name).map_err(|refusal| refusal.error(OPERATION, &path))?;
    if let Some(size) = size {
        allocate::reserve(&opened, size, preallocate)
            .map_err(|error| storage_error(OPERATION, &path, &error))?;
    }
    Ok(OpenPart {
        target,
        queue: Arc::new(Queue::new(path, opened)),
        is_finished: false,
    })
}

/// Makes the part of `file` only where its name is free, writes `head` at
/// its start, and makes the part, then its name, durable.
pub(crate) fn create_part_beneath(file: &Beneath, head: &[u8]) -> Result<OpenPart, StorageError> {
    const OPERATION: &str = "create_part";
    let target = target_of(file);
    let path = part_path(&target);
    let (parent, name) = part_parent(file, OPERATION)?;
    let opened = match make(&parent, &name) {
        Err(Refusal::Failed(error)) if error.kind() == io::ErrorKind::AlreadyExists => {
            Err(links::refusal(&parent, name.as_ref(), error))
        }
        made => made,
    };
    let mut opened = opened.map_err(|refusal| refusal.error(OPERATION, &path))?;
    let written = std::io::Write::write_all(&mut opened, head).and_then(|()| opened.sync_data());
    written
        .and_then(|()| sync_folder(&parent))
        .map_err(|error| storage_error(OPERATION, &path, &error))?;
    Ok(OpenPart {
        target,
        queue: Arc::new(Queue::new(path, opened)),
        is_finished: false,
    })
}

/// The folder the part of `file` goes in, opened beneath its folder with
/// no link followed, and the part's name there.
fn part_parent(file: &Beneath, operation: &'static str) -> Result<(Dir, OsString), StorageError> {
    let target = target_of(file);
    let names = placed_names(&file.placed).ok_or_else(|| StorageError {
        kind: StorageErrorKind::NotFound,
        operation,
        path: Some(target.clone()),
        message: "not a path beneath the folder".to_owned(),
    })?;
    let (last, parents) = names.split_last().ok_or_else(|| StorageError {
        kind: StorageErrorKind::NotFound,
        operation,
        path: Some(target.clone()),
        message: "no name".to_owned(),
    })?;
    let parent = open_parents(&file.folder, parents).map_err(|refusal| refusal.error(operation, &target))?;
    let mut name = OsString::from(last);
    name.push(".");
    name.push(PART_EXTENSION);
    Ok((parent, name))
}

/// Opens `folder` by its path, then each of `names` beneath the last,
/// making the ones missing.
fn open_parents(folder: &Path, names: &[&str]) -> Result<Dir, Refusal> {
    std::fs::create_dir_all(folder)?;
    let mut parent = Dir::open_ambient_dir(folder, ambient_authority())?;
    for name in names {
        parent = open_folder(&parent, name)?;
    }
    Ok(parent)
}

/// The folder `name` in `parent`, made when missing; a link there is
/// refused, wherever it points.
fn open_folder(parent: &Dir, name: &str) -> Result<Dir, Refusal> {
    match parent.create_dir(name) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(Refusal::Failed(error)),
    }
    parent
        .open_dir_nofollow(name)
        .map_err(|error| links::refusal(parent, name.as_ref(), error))
}

/// The part `name` in `parent`: a new one where the name is free, or the
/// one there, which must have no other name.
fn open_or_make(parent: &Dir, name: &OsString) -> Result<File, Refusal> {
    match make(parent, name) {
        Err(Refusal::Failed(error)) if error.kind() == io::ErrorKind::AlreadyExists => {}
        made => return made,
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    options.follow(FollowSymlinks::No);
    let opened = parent
        .open_with(name, &options)
        .map_err(|error| links::refusal(parent, name.as_ref(), error))?
        .into_std();
    if links::count(&opened)? > 1 {
        return Err(Refusal::Linked);
    }
    Ok(opened)
}

/// A new part `name` in `parent`; a name already there, a link included,
/// is `AlreadyExists`.
fn make(parent: &Dir, name: &OsString) -> Result<File, Refusal> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    options.follow(FollowSymlinks::No);
    Ok(parent.open_with(name, &options)?.into_std())
}

/// Makes the names in `folder` durable. Windows keeps them with the file's
/// own flush and cannot open a folder to flush it.
fn sync_folder(folder: &Dir) -> io::Result<()> {
    if cfg!(windows) {
        return Ok(());
    }
    folder.try_clone()?.into_std_file().sync_all()
}
