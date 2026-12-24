//! Owner-only folders, files and pipes, the Platform layer (ARCHITECTURE
//! §3): private to the user Bitwire runs as from the moment they exist.
//! On Unix a folder is made with mode `0700` and a file with `0600`; on
//! Windows each is made with a protected access list giving the user and
//! SYSTEM full access ([`owner_only_entries`]). Nothing this crate makes is
//! made private afterwards. A folder that was already there is repaired
//! when it is the user's and refused when it is another user's; nothing is
//! ever loosened; and what is made or repaired is read back and refused
//! when the system did not keep it private.

mod check;
mod entries;
mod long_path;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::fs::File;
use std::io;
use std::path::Path;

pub use check::{Found, Verdict, decide, is_owner_only_list, is_owner_only_mode};
pub use entries::{Access, Entry, Object, OwnerOnly, Trustee, UserSid, owner_only_entries};
pub use long_path::{NotAbsolute, verbatim};
#[cfg(unix)]
use unix::Native;
#[cfg(windows)]
use windows::Native;
#[cfg(windows)]
pub use windows::{SecurityAttributes, current_user_sid, pipe_security};

/// What [`ensure_dir_private`] found and did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    Made,
    /// Already there and owner-only: left as it is.
    Kept,
    /// Already there, the user's, and open to others: now owner-only.
    Repaired,
}

/// Why [`ensure_dir_private`] refused the folder.
#[derive(Debug)]
pub enum Refusal {
    /// It could not be made, or its protection could not be had.
    NotMade(io::Error),
    /// It belongs to another user: never used, never changed.
    ForeignOwner,
    /// It could not be read, or repaired.
    NotPrivate(io::Error),
    /// Read back after it was made or repaired, it is still open to others:
    /// its volume keeps no modes or access lists.
    NotKept,
}

/// Makes the folder `path` owner-only, and any folder missing above it as
/// the system makes folders. A folder already at `path` is left as it is:
/// [`ensure_dir_private`] is the check before one is used.
pub fn create_dir_private(path: &Path) -> io::Result<()> {
    create_dir_with(&Native, path)
}

/// Makes the folder `path` owner-only, or checks the one already there:
/// one open to others is made owner-only when it is the user's and refused
/// when it is not, and one that reads back open to others once made or
/// repaired is refused.
pub fn ensure_dir_private(path: &Path) -> Result<Folder, Refusal> {
    ensure_dir_with(&Native, path)
}

/// Makes the file `path` owner-only and opens it for writing. A file
/// already there is refused (`AlreadyExists`) and left as it is: its access
/// is not this crate's to vouch for. One that reads back open to others is
/// removed and refused.
pub fn create_file_private(path: &Path) -> io::Result<File> {
    create_file_with(&Native, path)
}

/// How one system makes a thing owner-only: the protection first, then the
/// thing, made with it; and what a thing reads back as.
trait Maker {
    type Protection;

    fn protection(&self, object: Object) -> io::Result<Self::Protection>;
    fn make_dir(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    fn make_file(&self, path: &Path, protection: &Self::Protection) -> io::Result<File>;
    /// The folder at `path`: a link is followed to the folder it names,
    /// which is the one used.
    fn folder(&self, path: &Path, protection: &Self::Protection) -> io::Result<Found>;
    fn is_private_file(&self, file: &File, protection: &Self::Protection) -> io::Result<bool>;
    /// Makes the user's folder owner-only, keeping its owner and taking
    /// nothing from the user.
    fn repair(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
}

fn create_dir_with(maker: &impl Maker, path: &Path) -> io::Result<()> {
    let protection = maker.protection(Object::Folder)?;
    make_new_dir(maker, path, &protection).map(|_| ())
}

fn ensure_dir_with(maker: &impl Maker, path: &Path) -> Result<Folder, Refusal> {
    let protection = maker.protection(Object::Folder).map_err(Refusal::NotMade)?;
    let is_new = make_new_dir(maker, path, &protection).map_err(Refusal::NotMade)?;
    let found = maker.folder(path, &protection).map_err(Refusal::NotPrivate)?;
    match (decide(found), is_new) {
        (Verdict::Refuse, _) => Err(Refusal::ForeignOwner),
        (Verdict::Leave, true) => Ok(Folder::Made),
        (Verdict::Leave, false) => Ok(Folder::Kept),
        (Verdict::Repair, true) => Err(Refusal::NotKept),
        (Verdict::Repair, false) => repair_with(maker, path, &protection),
    }
}

fn repair_with<M: Maker>(maker: &M, path: &Path, protection: &M::Protection) -> Result<Folder, Refusal> {
    maker.repair(path, protection).map_err(Refusal::NotPrivate)?;
    let found = maker.folder(path, protection).map_err(Refusal::NotPrivate)?;
    match decide(found) {
        Verdict::Leave => Ok(Folder::Repaired),
        Verdict::Repair | Verdict::Refuse => Err(Refusal::NotKept),
    }
}

/// Makes the folder; false when one was already there.
fn make_new_dir<M: Maker>(maker: &M, path: &Path, protection: &M::Protection) -> io::Result<bool> {
    if let Some(above) = path.parent() {
        std::fs::create_dir_all(above)?;
    }
    match maker.make_dir(path, protection) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => Ok(false),
        Err(error) => Err(error),
    }
}

fn create_file_with(maker: &impl Maker, path: &Path) -> io::Result<File> {
    let protection = maker.protection(Object::File)?;
    let file = maker.make_file(path, &protection)?;
    if maker.is_private_file(&file, &protection)? {
        return Ok(file);
    }
    drop(file);
    std::fs::remove_file(path)?;
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        "it reads back open to other users: its volume keeps no access settings",
    ))
}

#[cfg(test)]
mod tests;
