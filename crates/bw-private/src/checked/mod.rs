//! Everything in the folder is reached through the held handle, never by
//! following a link at a name (ARCHITECTURE §9.1, #489).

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

#[derive(Debug)]
pub struct CheckedFolder {
    handle: Handle,
    /// A client writes only in a folder the engine's start keeps as it is
    /// (#553).
    can_write: bool,
}

impl CheckedFolder {
    /// A missing folder is not made, nor one others may read repaired: both
    /// are the engine's start's to do.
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

    pub fn folder(&self, name: &str) -> io::Result<Self> {
        self.refuse_unless_writable()?;
        let handle = self.handle.folder(one(name)?)?;
        Ok(Self {
            handle,
            can_write: self.can_write,
        })
    }

    pub fn open_folder(&self, name: &str) -> io::Result<Self> {
        let handle = self.handle.open_folder(one(name)?)?;
        Ok(Self {
            handle,
            can_write: self.can_write,
        })
    }

    pub fn create_new(&self, name: &str) -> io::Result<File> {
        self.refuse_unless_writable()?;
        self.handle.create_new(one(name)?)
    }

    pub fn open_or_create(&self, name: &str) -> io::Result<File> {
        self.refuse_unless_writable()?;
        self.handle.open_or_create(one(name)?)
    }

    pub fn open_file(&self, name: &str) -> io::Result<File> {
        self.handle.open_file(one(name)?)
    }

    pub fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.open_file(name)?.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    pub fn exists(&self, name: &str) -> io::Result<bool> {
        self.handle.exists(one(name)?)
    }

    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.refuse_unless_writable()?;
        self.handle.rename(one(from)?, one(to)?)
    }

    pub fn remove_file(&self, name: &str) -> io::Result<()> {
        self.refuse_unless_writable()?;
        self.handle.remove_file(one(name)?)
    }

    pub fn remove_dir(&self, name: &str) -> io::Result<()> {
        self.refuse_unless_writable()?;
        self.handle.remove_dir(one(name)?)
    }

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
