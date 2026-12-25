//! Unix: every entry is reached from the folder's own descriptor with the
//! `*at` calls, and no link at a name is followed.

use std::fs::{File, Metadata, Permissions};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, mkdirat, openat, renameat, statat, unlinkat};
use rustix::io::Errno;

use crate::unix::{base_folder, effective_uid, unix_folder};
use crate::{Native, lets_others_write_own, lets_others_write_unix, reported};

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
    /// The path it was checked by, which errors name in full (P-73).
    path: PathBuf,
    scope: Scope,
}

/// What a handle's folder is checked as.
#[derive(Clone, Copy, Debug)]
enum Scope {
    /// The data folder itself, by the rule of the engine's start, which
    /// removes its lists (A-167, #594).
    DataFolder,
    /// A folder in it, by its mode as the system shows it: with a list, its
    /// group never passes as the user's private group.
    Inside,
}

impl Handle {
    /// The path it was checked by.
    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn open(path: &Path) -> io::Result<Self> {
        let opened = openat(CWD, path, OPEN_FOLDER, Mode::empty())?;
        own_folder(opened, path.to_owned(), Scope::DataFolder)
    }

    pub(super) fn folder(&self, name: &str) -> io::Result<Self> {
        let is_made = match mkdirat(&self.folder, name, FOLDER) {
            Ok(()) => true,
            Err(Errno::EXIST) => false,
            Err(error) => return Err(error.into()),
        };
        self.adopt(name, is_made)
    }

    pub(super) fn open_folder(&self, name: &str) -> io::Result<Self> {
        self.adopt(name, false)
    }

    /// The folder `name`, once it reads, without a link followed, as a
    /// folder of the user's, and this folder still passes; given back what
    /// the umask took from its owner when this call made it (A-160 Q5).
    fn adopt(&self, name: &str, is_made: bool) -> io::Result<Self> {
        self.refuse_unless(name, FileType::Directory)?;
        is_own_folder(&self.folder, &self.path, self.scope)?;
        let opened = openat(&self.folder, name, OPEN_FOLDER, Mode::empty())?;
        let handle = own_folder(opened, self.path.join(name), Scope::Inside)?;
        if is_made {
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
        own_file(openat(&self.folder, name, flags, FILE)?, &self.path.join(name))
    }

    pub(super) fn open_file(&self, name: &str) -> io::Result<File> {
        let flags = OFlags::RDONLY | AS_ITSELF;
        let path = self.path.join(name);
        // One name, opened `O_NOFOLLOW`: a loop can only be a link there.
        let opened = match openat(&self.folder, name, flags, Mode::empty()) {
            Err(Errno::LOOP) => return Err(not_own(&path)),
            opened => opened?,
        };
        own_file(opened, &path)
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
        self.refuse_unless(name, FileType::RegularFile)?;
        Ok(unlinkat(&self.folder, name, AtFlags::empty())?)
    }

    pub(super) fn remove_dir(&self, name: &str) -> io::Result<()> {
        self.refuse_unless(name, FileType::Directory)?;
        Ok(unlinkat(&self.folder, name, AtFlags::REMOVEDIR)?)
    }

    /// Refused unless `name`, read without a link followed, is a `kind` of
    /// the user's.
    fn refuse_unless(&self, name: &str, kind: FileType) -> io::Result<()> {
        let stat = statat(&self.folder, name, AtFlags::SYMLINK_NOFOLLOW)?;
        let is_kind = FileType::from_raw_mode(stat.st_mode) == kind;
        let path = self.path.join(name);
        if is_users(is_kind, reported::uid(&path, stat.st_uid), effective_uid()) {
            Ok(())
        } else {
            Err(not_own(&path))
        }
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

/// The folder `opened`, at `path`, when it passes [`is_own_folder`] as
/// `scope`.
fn own_folder(opened: OwnedFd, path: PathBuf, scope: Scope) -> io::Result<Handle> {
    let folder = File::from(opened);
    is_own_folder(&folder, &path, scope)?;
    Ok(Handle { folder, path, scope })
}

/// Refused unless `folder` is a folder of the user's that nobody else may
/// write in, as `scope` reads it.
fn is_own_folder(folder: &File, path: &Path, scope: Scope) -> io::Result<()> {
    let metadata = folder.metadata()?;
    let is_own = metadata.is_dir() && reported::uid(path, metadata.uid()) == effective_uid();
    if !is_own || lets_others_write(path, &metadata, scope)? {
        return Err(not_own(path));
    }
    Ok(())
}

fn lets_others_write(path: &Path, metadata: &Metadata, scope: Scope) -> io::Result<bool> {
    let user = effective_uid();
    Ok(match scope {
        Scope::DataFolder => lets_others_write_own(base_folder(path, metadata)?, user, &Native),
        Scope::Inside => lets_others_write_unix(unix_folder(path, metadata)?, user, &Native),
    })
}

/// The file `opened`, when it is a file of the user's.
fn own_file(opened: OwnedFd, path: &Path) -> io::Result<File> {
    let file = File::from(opened);
    let metadata = file.metadata()?;
    if is_users(
        metadata.is_file(),
        reported::uid(path, metadata.uid()),
        effective_uid(),
    ) {
        Ok(file)
    } else {
        Err(not_own(path))
    }
}

/// Whether a thing of the kind asked for (`is_kind`), owned by `owner`, is
/// `user`'s: a pipe, a device, a link or another user's file is not.
fn is_users(is_kind: bool, owner: u32, user: u32) -> bool {
    is_kind && owner == user
}

fn not_own(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("{} is not a file or folder of this user's alone", path.display()),
    )
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    /// Another user's file can be had only as root; the rule is the same
    /// for every kind of thing asked for (K1).
    #[test]
    fn only_the_users_own_thing_of_the_kind_asked_for_is_theirs() {
        assert!(is_users(true, 501, 501));
        assert!(!is_users(true, 0, 501), "another user's file");
        assert!(!is_users(false, 501, 501), "a pipe, a device or a link");
    }

    /// The step between the walk and the first write, reached after a
    /// link was swapped in for the folder `mkdirat` just made (A-160 Q5).
    #[test]
    fn a_link_swapped_in_for_a_folder_just_made_is_refused_before_any_write() {
        let data = tempfile::tempdir().expect("data folder");
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let before = std::fs::metadata(elsewhere.path()).expect("elsewhere").mode();
        let handle = Handle::open(data.path()).expect("an owner-only folder");
        mkdirat(&handle.folder, "crashes", FOLDER).expect("made");
        std::fs::remove_dir(data.path().join("crashes")).expect("taken away");
        symlink(elsewhere.path(), data.path().join("crashes")).expect("a link swapped in");

        let adopted = handle.adopt("crashes", true);

        let error = adopted.expect_err("a link is refused");
        assert!(
            error
                .to_string()
                .contains(&data.path().join("crashes").display().to_string()),
            "{error}"
        );
        let after = std::fs::metadata(elsewhere.path()).expect("elsewhere").mode();
        assert_eq!(after, before, "changed through the link");
    }
}
