//! A client opens each file the engine left through a [`CheckedFolder`]
//! (#489).

use std::io::{self, Read};

use crate::{CheckedFolder, Owner};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStat {
    pub is_regular: bool,
    pub owner: Owner,
    pub is_private: bool,
}

#[derive(Debug)]
pub enum FileRefusal {
    /// Also another user's file, as the checked folder will not open it.
    NotAFile,
    NotUsers,
    NotPrivate,
    /// `NotFound` when it is not there.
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

pub fn read_private(folder: &CheckedFolder, name: &str) -> Result<Vec<u8>, FileRefusal> {
    let mut file = folder.open_file(name).map_err(refused_open)?;
    decide_file(crate::native_file::stat(&file).map_err(FileRefusal::Unread)?)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(FileRefusal::Unread)?;
    Ok(bytes)
}

/// The checked folder refuses a link or another user's file with no system
/// error; any other error is passed on as it is.
fn refused_open(error: io::Error) -> FileRefusal {
    let is_not_own = error.kind() == io::ErrorKind::PermissionDenied && error.raw_os_error().is_none();
    if is_not_own || crate::native_file::is_link_refused(&error) {
        FileRefusal::NotAFile
    } else {
        FileRefusal::Unread(error)
    }
}
