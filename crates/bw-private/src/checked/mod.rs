//! A data folder this process checked itself before writing there (ARCHITECTURE §9.1, #489):
//! it passes the engine's start walk with nothing made or repaired, and
//! everything in it is reached through the held handle, never following a
//! link at a name. On Unix that means `O_NOFOLLOW`, `renameat` and
//! `unlinkat`; on Windows each name is opened with
//! `FILE_FLAG_OPEN_REPARSE_POINT` and a reparse point is refused.

#[cfg(unix)]
mod unix;

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[cfg(windows)]
use crate::windows::checked::Handle;
#[cfg(unix)]
use unix::Handle;

use crate::{Accepted, Maker, Native, Object, Refusal, accept, walk_after};

/// A folder this process checked, held open; see the module.
#[derive(Debug)]
pub struct CheckedFolder {
    handle: Handle,
    /// The engine's start keeps the data folder as it is: only then does a
    /// client write in it, or in a folder in it (#553).
    can_write: bool,
}

impl CheckedFolder {
    /// The data folder at `path`, once it passes the check. A missing folder
    /// is not made, and one others may only read is not repaired: both are
    /// the engine's start's to do, and until then it is only read
    /// ([`Self::can_write`]).
    pub fn open(path: &Path) -> Result<Self, Refusal> {
        let (resolved, accepted) = check_dir_with(&Native, path)?;
        let handle = Handle::open(&resolved).map_err(Refusal::NotPrivate)?;
        Ok(Self {
            handle,
            can_write: accepted == Accepted::Kept,
        })
    }

    pub fn can_write(&self) -> bool {
        self.can_write
    }

    /// The folder `name` in this one, made the owner's alone when it is
    /// missing; refused when it is a link, or not the user's, or others may
    /// write in it.
    pub fn folder(&self, name: &str) -> io::Result<Self> {
        self.refuse_unless_writable()?;
        let handle = self.handle.folder(one(name)?)?;
        Ok(Self {
            handle,
            can_write: self.can_write,
        })
    }

    /// The folder `name` in this one, never made; refused as
    /// [`Self::folder`] refuses.
    pub fn open_folder(&self, name: &str) -> io::Result<Self> {
        let handle = self.handle.open_folder(one(name)?)?;
        Ok(Self {
            handle,
            can_write: self.can_write,
        })
    }

    /// A new file `name`, the owner's alone, open for writing; refused when
    /// anything has the name, a link included.
    pub fn create_new(&self, name: &str) -> io::Result<File> {
        self.refuse_unless_writable()?;
        self.handle.create_new(one(name)?)
    }

    /// The file `name`, open to read and write, made the owner's alone when
    /// missing; refused when it is a link, or not a file of the user's.
    pub fn open_or_create(&self, name: &str) -> io::Result<File> {
        self.refuse_unless_writable()?;
        self.handle.open_or_create(one(name)?)
    }

    /// The file `name`, open to read; refused when it is a link, or not a
    /// file of the user's.
    pub fn open_file(&self, name: &str) -> io::Result<File> {
        self.handle.open_file(one(name)?)
    }

    /// What the file `name` holds, opened as [`Self::open_file`] opens it.
    pub fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.open_file(name)?.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Whether anything has the name `name`; a link there is not followed.
    pub fn exists(&self, name: &str) -> io::Result<bool> {
        self.handle.exists(one(name)?)
    }

    /// Gives `from` the name `to`, in place of what had it.
    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.refuse_unless_writable()?;
        self.handle.rename(one(from)?, one(to)?)
    }

    /// Removes the file `name`; refused, and left, when it is not a file of
    /// the user's: a link, a folder, or another user's.
    pub fn remove_file(&self, name: &str) -> io::Result<()> {
        self.refuse_unless_writable()?;
        self.handle.remove_file(one(name)?)
    }

    /// Removes the empty folder `name`; refused, and left, when it is not a
    /// folder of the user's: a link, a file, or another user's.
    pub fn remove_dir(&self, name: &str) -> io::Result<()> {
        self.refuse_unless_writable()?;
        self.handle.remove_dir(one(name)?)
    }

    /// A client never repairs the data folder, and writes nothing in one the
    /// engine's start would still repair.
    fn refuse_unless_writable(&self) -> io::Result<()> {
        if self.can_write {
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} is not private to this user yet: Bitwire's engine makes it so when it starts",
                self.handle.path().display()
            ),
        ))
    }

    /// Only names that are valid text.
    pub fn names(&self) -> io::Result<Vec<String>> {
        self.handle.names()
    }
}

/// `name` when it names one entry of the folder: not empty, `.` or `..`,
/// and with no separator in it.
fn one(name: &str) -> io::Result<&str> {
    let is_special = matches!(name, "" | "." | "..");
    if is_special || name.contains(['/', '\\', '\0']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{name:?} names no entry of the folder"),
        ));
    }
    Ok(name)
}

/// The engine's start walk with nothing made or repaired.
pub(crate) fn check_dir_with(maker: &impl Maker, path: &Path) -> Result<(PathBuf, Accepted), Refusal> {
    let protection = maker.protection(Object::Folder).map_err(Refusal::NotMade)?;
    let path = std::path::absolute(path).map_err(Refusal::NotMade)?;
    let (path, verdict) = walk_after(maker, &path, &protection)?;
    Ok((path, accept(verdict, false)?))
}

impl From<Refusal> for io::Error {
    fn from(refusal: Refusal) -> Self {
        let reason = match refusal {
            Refusal::NotMade(error) | Refusal::NotPrivate(error) => return error,
            Refusal::ForeignOwner => "it, or the link its path ends in, is another user's".to_owned(),
            Refusal::ForeignLinkAbove { link, .. } => {
                format!("{}, on the way to it, is another user's link", link.display())
            }
            Refusal::NotKept => "its drive cannot keep it private".to_owned(),
            Refusal::OthersCanChange => "other users could change it".to_owned(),
        };
        Self::new(io::ErrorKind::PermissionDenied, reason)
    }
}
