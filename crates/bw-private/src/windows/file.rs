//! Windows: a file is opened as a reparse point, so a link is never
//! followed, then its attributes, owner and access list are read from the
//! open handle.

use std::fs::File;
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT};

use super::{SecurityAttributes, read};
use crate::{FileRefusal, FileStat, Object, is_owner_only_list};

pub(crate) fn open(path: &Path) -> Result<File, FileRefusal> {
    File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(FileRefusal::Unread)
}

/// A handle opened for reading holds READ_CONTROL, which the owner and
/// the access list are read with.
pub(crate) fn stat(file: &File) -> io::Result<FileStat> {
    let metadata = file.metadata()?;
    let is_link = metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let protection = SecurityAttributes::owner_only(Object::File)?;
    let (owner, list) = read::file(file)?;
    Ok(FileStat {
        is_regular: metadata.is_file() && !is_link,
        owner: protection.owner(owner.as_ref()),
        is_private: is_owner_only_list(&list, &protection.expected),
    })
}
