//! Unix: every entry is reached from the folder's own descriptor with the
//! `*at` calls, and no link at a name is followed.

use std::fs::{File, Permissions};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, mkdirat, openat, renameat, statat, unlinkat};
use rustix::io::Errno;

use crate::Native;
use crate::lets_others_write_unix;
use crate::unix::{effective_uid, unix_folder};

const FOLDER: Mode = Mode::RWXU;
const FILE: Mode = Mode::from_raw_mode(0o600);
const OPEN_FOLDER: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
/// Never through a link, and never waiting on a pipe left at the name.
const AS_ITSELF: OFlags = OFlags::NOFOLLOW.union(OFlags::NONBLOCK).union(OFlags::CLOEXEC);

#[derive(Debug)]
pub(super) struct Handle {
    folder: File,
}

impl Handle {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        own_folder(openat(CWD, path, OPEN_FOLDER, Mode::empty())?)
    }

    pub(super) fn folder(&self, name: &str) -> io::Result<Self> {
        let is_made = match mkdirat(&self.folder, name, FOLDER) {
            Ok(()) => true,
            Err(Errno::EXIST) => false,
            Err(error) => return Err(error.into()),
        };
        let handle = own_folder(openat(&self.folder, name, OPEN_FOLDER, Mode::empty())?)?;
        if is_made {
            // What the umask took from the owner.
            handle.folder.set_permissions(Permissions::from_mode(0o700))?;
        }
        Ok(handle)
    }

    pub(super) fn create_new(&self, name: &str) -> io::Result<File> {
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | AS_ITSELF;
        Ok(File::from(openat(&self.folder, name, flags, FILE)?))
    }

    pub(super) fn open_or_create(&self, name: &str) -> io::Result<File> {
        let flags = OFlags::RDWR | OFlags::CREATE | AS_ITSELF;
        own_file(openat(&self.folder, name, flags, FILE)?)
    }

    pub(super) fn open_file(&self, name: &str) -> io::Result<File> {
        own_file(openat(
            &self.folder,
            name,
            OFlags::RDONLY | AS_ITSELF,
            Mode::empty(),
        )?)
    }

    pub(super) fn exists(&self, name: &str) -> io::Result<bool> {
        match statat(&self.folder, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => Ok(true),
            Err(Errno::NOENT) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    pub(super) fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        Ok(renameat(&self.folder, from, &self.folder, to)?)
    }

    pub(super) fn remove_file(&self, name: &str) -> io::Result<()> {
        let stat = statat(&self.folder, name, AtFlags::SYMLINK_NOFOLLOW)?;
        let is_file = FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile;
        if !is_file || stat.st_uid != effective_uid() {
            return Err(not_own(name));
        }
        Ok(unlinkat(&self.folder, name, AtFlags::empty())?)
    }

    pub(super) fn names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in Dir::read_from(&self.folder)? {
            let name = entry?.file_name().to_str().ok().map(str::to_owned);
            names.extend(name.filter(|name| name != "." && name != ".."));
        }
        Ok(names)
    }
}

/// The folder `opened`, when it is the user's and nobody else may write in
/// it.
fn own_folder(opened: OwnedFd) -> io::Result<Handle> {
    let folder = File::from(opened);
    let metadata = folder.metadata()?;
    let is_own = metadata.is_dir() && metadata.uid() == effective_uid();
    if !is_own || lets_others_write_unix(unix_folder(&metadata), effective_uid(), &Native) {
        return Err(not_own("the folder"));
    }
    Ok(Handle { folder })
}

/// The file `opened`, when it is a file of the user's.
fn own_file(opened: OwnedFd) -> io::Result<File> {
    let file = File::from(opened);
    let metadata = file.metadata()?;
    if metadata.is_file() && metadata.uid() == effective_uid() {
        Ok(file)
    } else {
        Err(not_own("the file"))
    }
}

fn not_own(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("{what} is not a file or folder of this user's alone"),
    )
}
