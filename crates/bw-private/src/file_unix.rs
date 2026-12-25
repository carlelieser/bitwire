//! Unix: a file a checked folder opened `O_NOFOLLOW | O_NONBLOCK`, read
//! back with `fstat`.

use std::fs::File;
use std::io;
use std::os::unix::fs::MetadataExt;

use crate::unix::owner;
use crate::{FileStat, is_owner_only_mode};

/// The mode of a file the engine leaves for its clients.
const PRIVATE_FILE: u32 = 0o600;

/// What `O_NOFOLLOW` meets at a link: `ELOOP`, `EMLINK` on FreeBSD.
pub(crate) fn is_link_refused(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(libc::ELOOP | libc::EMLINK))
}

pub(crate) fn stat(file: &File) -> io::Result<FileStat> {
    let metadata = file.metadata()?;
    Ok(FileStat {
        is_regular: metadata.file_type().is_file(),
        owner: owner(metadata.uid()),
        is_private: is_owner_only_mode(metadata.mode(), PRIVATE_FILE),
    })
}
