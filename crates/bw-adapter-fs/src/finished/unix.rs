//! The walk on Unix: each folder below the root is opened relative to the
//! one above with `O_NOFOLLOW` (openat(2)), the file is looked at before it
//! is opened and opened without blocking, so a FIFO is never waited on.

use std::fs::File;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use bw_core::ports::FileIdentity;

use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat, fcntl_setfl, fstat, open, openat, statat};
use rustix::io::Errno;

use super::{Refusal, packed};

const FOLDER: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);
const BELOW: OFlags = FOLDER.union(OFlags::NOFOLLOW);
const FILE: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);

impl From<Errno> for Refusal {
    fn from(errno: Errno) -> Self {
        match errno {
            // What `O_NOFOLLOW` meets at a link: `ELOOP`, `EMLINK` on FreeBSD.
            Errno::LOOP | Errno::MLINK => Self::Link,
            Errno::NOTDIR => Self::NotAFile,
            other => Self::Failed(other.into()),
        }
    }
}

pub(super) fn open_below(folder: &Path, names: &[&str]) -> Result<File, Refusal> {
    let (last, parents) = names.split_last().ok_or(Refusal::NotAFile)?;
    let mut below = open(folder, FOLDER, Mode::empty())?;
    for name in parents {
        below = openat(&below, *name, BELOW, Mode::empty())?;
    }
    let seen = statat(&below, *last, AtFlags::SYMLINK_NOFOLLOW)?;
    check_kind(&seen)?;
    let file = openat(&below, *last, FILE, Mode::empty())?;
    let opened = fstat(&file)?;
    check_kind(&opened)?;
    if (seen.st_dev, seen.st_ino) != (opened.st_dev, opened.st_ino) {
        return Err(Refusal::Changed);
    }
    fcntl_setfl(&file, OFlags::empty())?;
    Ok(File::from(file))
}

fn check_kind(stat: &Stat) -> Result<(), Refusal> {
    match FileType::from_raw_mode(stat.st_mode) {
        FileType::RegularFile => Ok(()),
        FileType::Directory => Err(Refusal::Folder),
        FileType::Symlink => Err(Refusal::Link),
        _ => Err(Refusal::NotAFile),
    }
}

/// The device, inode, and change time of `file`.
pub(super) fn identity(file: &File) -> io::Result<FileIdentity> {
    let metadata = file.metadata()?;
    Ok(packed([
        metadata.dev(),
        metadata.ino(),
        metadata.ctime().cast_unsigned(),
        metadata.ctime_nsec().cast_unsigned(),
    ]))
}
