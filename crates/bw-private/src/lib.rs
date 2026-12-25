//! Owner-only folders, files and pipes, the Platform layer (ARCHITECTURE
//! §3): private to the user Bitwire runs as from the moment they exist.
//! On Unix a folder is made with mode `0700` and a file with `0600`; on
//! Windows each is made with a protected access list giving the user and
//! SYSTEM full access ([`owner_only_entries`]). Nothing this crate makes is
//! made private afterwards; a Unix folder is only given back afterwards
//! what the umask took from its owner. A folder that was already there is
//! repaired when it is the user's and refused when it is another user's;
//! nothing is ever loosened; and what is made or repaired is read back and
//! refused when the system did not keep it private.

mod acl;
#[cfg(target_os = "linux")]
#[path = "acl_linux.rs"]
mod acl_native;
#[cfg(target_os = "macos")]
#[path = "acl_macos.rs"]
mod acl_native;
#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
#[path = "acl_none.rs"]
mod acl_native;
mod check;
mod client;
mod config;
mod entries;
mod long_path;
#[cfg(unix)]
#[path = "file_unix.rs"]
mod native_file;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::file as native_file;

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

pub use acl::{AclEntry, Principal, acl_lets_others_change, is_extended_posix, parse_acl_text, posix_base_mode};
pub use client::{FileRefusal, FileStat, check_dir_private, decide_file, open_private_file};
pub use config::{ConfigFolder, ConfigPart, ConfigState, ensure_config_private};
pub use check::{
    Account, Accounts, Found, Group, Owner, ROOT, UnixFolder, Verdict, decide, is_owner_only_list,
    is_owner_only_mode, is_private_group, is_safe_above, lets_others_write_list, lets_others_write_unix,
    trusted_sids,
};
pub use entries::{Access, Entry, Object, OwnerOnly, Trustee, UserSid, owner_only_entries};
pub use long_path::{NotAbsolute, verbatim};
#[cfg(unix)]
use unix::Native;
#[cfg(windows)]
use windows::Native;
#[cfg(windows)]
pub use windows::{SecurityAttributes, current_user_sid, pipe_security, process_user_sid};

/// What [`ensure_dir_private`] found and did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    Made,
    /// Already there and owner-only: left as it is.
    Kept,
    /// Already there, the user's, and open to others: now owner-only.
    Repaired,
}

/// The folder [`ensure_dir_private`] checked: what it found and did, and
/// its path with every link resolved, the one to use from then on, so a
/// link re-pointed after the check is not followed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ensured {
    pub folder: Folder,
    pub path: PathBuf,
}

/// Why [`ensure_dir_private`] refused the folder.
#[derive(Debug)]
pub enum Refusal {
    /// It could not be made, or its protection could not be had.
    NotMade(io::Error),
    /// It, or the link its path ends in, belongs to another user: never
    /// used, never changed.
    ForeignOwner,
    /// It could not be read, or repaired.
    NotPrivate(io::Error),
    /// It, or the link its path ends in, has no owner, or read back after
    /// it was made or repaired it is still open to others: its volume keeps
    /// no owners, modes or access lists.
    NotKept,
    /// Others could change it: it was found open to their writes, so what
    /// it holds may be theirs, or a folder above it lets them replace it.
    OthersCanChange,
}

/// Makes the folder `path` owner-only, or checks the one already there.
/// Another user's is refused; the user's that others could write in is
/// refused, as what it holds may be theirs; the user's that others could
/// only read is made owner-only; and one that reads back open to others
/// once made or repaired is refused, and left where it is. A path that
/// ends in a link of another user's is refused; any other link is resolved
/// once, and the folder it names is the one checked and returned. On Unix
/// every folder above it must be the user's or root's and closed to
/// others' writes, unless sticky, so nobody else can replace it later; the
/// folders already above are checked before anything is made, so nothing
/// is made under one others could change. A folder missing above it is
/// made `0755` and the folder itself `0700`, whatever the umask, and each
/// is read back: one that reads back open is refused as on a volume that
/// keeps nothing ([`Refusal::NotKept`]). A group that may write counts as
/// others unless it is the user's own private group ([`is_private_group`]).
/// On Windows the folders above are not checked, and those missing are
/// made as the system makes folders. Only the engine calls this: it is the
/// one that makes the data folder.
pub fn ensure_dir_private(path: &Path) -> Result<Ensured, Refusal> {
    ensure_dir_with(&Native, path)
}

/// Makes the file `path` owner-only and opens it for writing. A file
/// already there is refused (`AlreadyExists`) and left as it is: its access
/// is not this crate's to vouch for. One that reads back open to others, or
/// another's, or cannot be read back, is removed and refused.
pub fn create_file_private(path: &Path) -> io::Result<File> {
    create_file_with(&Native, path)
}

/// How one system makes a thing owner-only: the protection first, then the
/// thing, made with it; and what a thing reads back as.
trait Maker {
    type Protection;

    fn protection(&self, object: Object) -> io::Result<Self::Protection>;
    fn make_dir(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    /// Gives the folder just made at `path` its full protection, which the
    /// system may have narrowed as it made it (the umask).
    fn set_made(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    /// Makes one folder missing above the data folder; false when it reads
    /// back open to others' writes.
    fn make_above(&self, path: &Path) -> io::Result<bool>;
    fn make_file(&self, path: &Path, protection: &Self::Protection) -> io::Result<File>;
    /// The folder at `path`, a path with no link in it.
    fn folder(&self, path: &Path, protection: &Self::Protection) -> io::Result<Found>;
    /// The owner of the link at `path` itself; none when it is no link.
    fn link_owner(&self, path: &Path) -> io::Result<Option<Owner>>;
    /// Neither the folder `path`, a path with no link in it, nor any folder
    /// above it lets another user replace what it holds.
    fn is_safe_from(&self, path: &Path) -> io::Result<bool>;
    fn is_private_file(&self, file: &File, protection: &Self::Protection) -> io::Result<bool>;
    /// Makes the user's folder owner-only, keeping its owner and taking
    /// nothing from the user.
    fn repair(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    /// Removes the whole extended access list of the user's thing at
    /// `path`, kept beside its mode on macOS and Linux (A-167); nothing
    /// where the protection itself is the access list.
    fn strip_extended(&self, path: &Path) -> io::Result<()>;
}

fn ensure_dir_with(maker: &impl Maker, path: &Path) -> Result<Ensured, Refusal> {
    let protection = maker.protection(Object::Folder).map_err(Refusal::NotMade)?;
    let path = std::path::absolute(path).map_err(Refusal::NotMade)?;
    if let Some(above) = path.ancestors().skip(1).find(|above| above.is_dir()) {
        is_safe_from(maker, above)?;
    }
    let is_new = make_new_dir(maker, &path, &protection)?;
    match maker.link_owner(&path).map_err(Refusal::NotPrivate)? {
        None | Some(Owner::User) => {}
        Some(Owner::Other) => return Err(Refusal::ForeignOwner),
        Some(Owner::Missing) => return Err(Refusal::NotKept),
    }
    let path = std::fs::canonicalize(path).map_err(Refusal::NotPrivate)?;
    if let Some(above) = path.parent() {
        is_safe_from(maker, above)?;
    }
    let found = maker.folder(&path, &protection).map_err(Refusal::NotPrivate)?;
    let folder = match (decide(found), is_new) {
        (Verdict::Refuse, _) => return Err(Refusal::ForeignOwner),
        (Verdict::Changeable, false) => return Err(Refusal::OthersCanChange),
        (Verdict::Unkept | Verdict::Repair | Verdict::Changeable, true) | (Verdict::Unkept, false) => {
            return Err(Refusal::NotKept);
        }
        (Verdict::Leave, true) => Folder::Made,
        (Verdict::Leave, false) => Folder::Kept,
        (Verdict::Repair, false) => repair_with(maker, &path, &protection)?,
    };
    Ok(Ensured { folder, path })
}

/// An extended access list that cannot be removed is refused as one its
/// volume does not let go of ([`Refusal::NotKept`], A-167).
fn repair_with<M: Maker>(maker: &M, path: &Path, protection: &M::Protection) -> Result<Folder, Refusal> {
    maker.strip_extended(path).map_err(|_| Refusal::NotKept)?;
    maker.repair(path, protection).map_err(Refusal::NotPrivate)?;
    let found = maker.folder(path, protection).map_err(Refusal::NotPrivate)?;
    match decide(found) {
        Verdict::Leave => Ok(Folder::Repaired),
        Verdict::Repair | Verdict::Refuse | Verdict::Unkept | Verdict::Changeable => Err(Refusal::NotKept),
    }
}

/// Refused when `folder`, or a folder above it, lets others replace what
/// it holds; `folder` is resolved first, as the folder is.
fn is_safe_from(maker: &impl Maker, folder: &Path) -> Result<(), Refusal> {
    let folder = std::fs::canonicalize(folder).map_err(Refusal::NotPrivate)?;
    if maker.is_safe_from(&folder).map_err(Refusal::NotPrivate)? {
        Ok(())
    } else {
        Err(Refusal::OthersCanChange)
    }
}

/// Makes the folder, and the folders missing above it; false when one was
/// already there.
fn make_new_dir<M: Maker>(maker: &M, path: &Path, protection: &M::Protection) -> Result<bool, Refusal> {
    let missing: Vec<&Path> = path
        .ancestors()
        .skip(1)
        .take_while(|above| !above.as_os_str().is_empty() && !above.exists())
        .collect();
    for above in missing.into_iter().rev() {
        // One made meanwhile, not by this call, is checked with the rest
        // once the folder is made.
        let is_kept = maker
            .make_above(above)
            .or_else(|error| is_made(Err(error), above).map(|_| true));
        if !is_kept.map_err(Refusal::NotMade)? {
            // Made, and read back open: its volume keeps no modes.
            return Err(Refusal::NotKept);
        }
    }
    if !is_made(maker.make_dir(path, protection), path).map_err(Refusal::NotMade)? {
        return Ok(false);
    }
    maker.set_made(path, protection).map_err(Refusal::NotMade)?;
    // What it took from the folder above.
    maker.strip_extended(path).map_err(|_| Refusal::NotKept)?;
    Ok(true)
}

/// Whether a call made the folder at `path`; false when one was there.
fn is_made(made: io::Result<()>, path: &Path) -> io::Result<bool> {
    match made {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => Ok(false),
        Err(error) => Err(error),
    }
}

fn create_file_with(maker: &impl Maker, path: &Path) -> io::Result<File> {
    let protection = maker.protection(Object::File)?;
    let file = maker.make_file(path, &protection)?;
    let is_private = maker.is_private_file(&file, &protection);
    if matches!(is_private, Ok(true)) {
        return Ok(file);
    }
    drop(file);
    std::fs::remove_file(path)?;
    is_private?;
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        "it reads back open to other users: its volume keeps no access settings",
    ))
}

#[cfg(test)]
mod tests;
