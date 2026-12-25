//! What a client checks before it reads what the engine left for it in
//! the data folder (A-167): the folder, by the engine's own walk with
//! nothing made or repaired, and each file, opened without following a
//! link and read back from the open file.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use crate::{Maker, Native, Object, Owner, Refusal, Verdict, decide, is_safe_from};

/// Checks the data folder at `path` as the engine's start does
/// ([`crate::ensure_dir_private`]), making and repairing nothing: none
/// when it is not there, for the engine to make; else its path with every
/// link resolved. One others may only read passes, as the engine that
/// owns it repairs it; every refusal is the engine's.
pub fn check_dir_private(path: &Path) -> Result<Option<PathBuf>, Refusal> {
    check_dir_with(&Native, path)
}

pub(crate) fn check_dir_with(maker: &impl Maker, path: &Path) -> Result<Option<PathBuf>, Refusal> {
    let protection = maker.protection(Object::Folder).map_err(Refusal::NotPrivate)?;
    let path = std::path::absolute(path).map_err(Refusal::NotPrivate)?;
    if let Some(above) = path.ancestors().skip(1).find(|above| above.is_dir()) {
        is_safe_from(maker, above)?;
    }
    match maker.link_owner(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Refusal::NotPrivate(error)),
        Ok(None | Some(Owner::User)) => {}
        Ok(Some(Owner::Other)) => return Err(Refusal::ForeignOwner),
        Ok(Some(Owner::Missing)) => return Err(Refusal::NotKept),
    }
    let path = match std::fs::canonicalize(path) {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Refusal::NotPrivate(error)),
    };
    if let Some(above) = path.parent() {
        is_safe_from(maker, above)?;
    }
    match decide(maker.folder(&path, &protection).map_err(Refusal::NotPrivate)?) {
        Verdict::Refuse => Err(Refusal::ForeignOwner),
        Verdict::Changeable => Err(Refusal::OthersCanChange),
        Verdict::Unkept => Err(Refusal::NotKept),
        Verdict::Leave | Verdict::Repair => Ok(Some(path)),
    }
}

/// What the system says of a file opened without following a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStat {
    /// A regular file: no link, folder, pipe or device.
    pub is_regular: bool,
    pub owner: Owner,
    /// Its mode is `0600` or less, or its access list is owner-only.
    pub is_private: bool,
}

/// Why [`open_private_file`] refused a file.
#[derive(Debug)]
pub enum FileRefusal {
    /// A link, a pipe, a folder or a device.
    NotAFile,
    /// Another user's, or of no owner.
    NotUsers,
    /// Open to others.
    NotPrivate,
    /// It could not be opened or read back; `NotFound` when it is not there.
    Unread(io::Error),
}

impl std::fmt::Display for FileRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAFile => formatter.write_str("it is not a regular file"),
            Self::NotUsers => formatter.write_str("it belongs to another user of this computer"),
            Self::NotPrivate => formatter.write_str("other users of this computer can open it"),
            Self::Unread(error) => write!(formatter, "{error}"),
        }
    }
}

/// A file a client may read: a regular file, the user's, owner-only.
pub fn decide_file(stat: FileStat) -> Result<(), FileRefusal> {
    if !stat.is_regular {
        return Err(FileRefusal::NotAFile);
    }
    if stat.owner != Owner::User {
        return Err(FileRefusal::NotUsers);
    }
    if !stat.is_private {
        return Err(FileRefusal::NotPrivate);
    }
    Ok(())
}

/// Opens the file at `path` for reading, never through a link and never
/// waiting on a pipe, and refuses it unless what was opened passes
/// [`decide_file`].
pub fn open_private_file(path: &Path) -> Result<File, FileRefusal> {
    let file = crate::native_file::open(path)?;
    decide_file(crate::native_file::stat(&file).map_err(FileRefusal::Unread)?)?;
    Ok(file)
}
