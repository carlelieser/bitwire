//! Unix: a file is opened `O_NOFOLLOW | O_NONBLOCK`, so a link is never
//! followed and a pipe never waited on, then read back with `fstat`.

use std::fs::File;
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use crate::unix::owner;
use crate::{FileRefusal, FileStat, is_owner_only_mode};

/// The mode of a file the engine leaves for its clients.
const PRIVATE_FILE: u32 = 0o600;

pub(crate) fn open(path: &Path) -> Result<File, FileRefusal> {
    File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .map_err(|error| match error.raw_os_error() {
            // What `O_NOFOLLOW` meets at a link: `ELOOP`, `EMLINK` on FreeBSD.
            Some(libc::ELOOP | libc::EMLINK) => FileRefusal::NotAFile,
            _ => FileRefusal::Unread(error),
        })
}

pub(crate) fn stat(file: &File) -> io::Result<FileStat> {
    let metadata = file.metadata()?;
    Ok(FileStat {
        is_regular: metadata.file_type().is_file(),
        owner: owner(metadata.uid()),
        is_private: is_owner_only_mode(metadata.mode(), PRIVATE_FILE),
    })
}
