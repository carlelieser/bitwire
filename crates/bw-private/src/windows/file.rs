//! Windows: a file a checked folder opened as itself, a reparse point
//! never followed, read back from the open handle: its attributes, owner
//! and access list.

use std::fs::File;
use std::io;
use std::os::windows::fs::MetadataExt;

use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

use super::{SecurityAttributes, read};
use crate::{FileStat, Object, is_owner_only_list};

/// A reparse point is refused by the checked folder itself, with no
/// system error, so no system error here is one.
pub(crate) fn is_link_refused(_: &io::Error) -> bool {
    false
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
