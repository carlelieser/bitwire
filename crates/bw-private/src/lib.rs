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

#[cfg(unix)]
mod above;
mod accept;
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
mod checked;
mod client;
mod config;
mod entries;
mod long_path;
mod maker;
#[cfg(unix)]
#[path = "file_unix.rs"]
mod native_file;
#[cfg(unix)]
mod reported;
#[cfg(unix)]
mod unix;
mod walk;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::file as native_file;

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

pub use accept::{Accepted, accept};
pub use acl::{
    AccessList, AclEntry, Principal, acl_lets_others_change, is_decided_by_access_list, is_extended_posix,
    list_lets_others_write, parse_acl_text, posix_base_mode,
};
pub use check::{
    Account, Accounts, Found, Group, Owner, ROOT, UnixFolder, Verdict, decide, is_owner_only_list,
    is_owner_only_mode, is_private_group, is_safe_above, is_trusted_link_owner, is_trusted_owner,
    lets_others_write_list, lets_others_write_own, lets_others_write_unix, trusted_sids,
};
pub use checked::CheckedFolder;
pub use client::{FileRefusal, FileStat, decide_file, read_private};
pub use config::{ConfigFolder, ConfigPart, ConfigState, ensure_config_private};
pub use entries::{Access, Entry, Object, OwnerOnly, Trustee, UserSid, owner_only_entries};
pub use long_path::{NotAbsolute, verbatim};
use maker::Maker;
#[cfg(all(unix, feature = "test-support"))]
pub use reported::test_support;
#[cfg(unix)]
use unix::Native;
use walk::{is_safe_from, walk_after, walk_before};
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
    /// The link `link`, on the way to it and above it, belongs to another
    /// user, who could re-point it (P-134). `depth` counts the parts of the
    /// folder's absolute path, as given and before any link is resolved,
    /// from the folder up to the link: `link` is its `depth`th ancestor.
    ForeignLinkAbove { link: PathBuf, depth: usize },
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
/// once made or repaired is refused, and left where it is. A path with a
/// link of another user's on it is refused (above the folder, a link is
/// another's unless the user's or the system's); any other link is resolved
/// once, and the folder it names is the one checked and returned. On Unix
/// every folder above it must be the user's or root's and closed to
/// others' writes, unless sticky, so nobody else can replace it later; the
/// folders already above are checked before anything is made, so nothing
/// is made under one others could change. A folder missing above it is
/// made `0755` and the folder itself `0700`, whatever the umask, and each
/// is read back: one that reads back open is refused as on a volume that
/// keeps nothing ([`Refusal::NotKept`]). A group that may write counts as
/// others unless it is the user's own private group ([`is_private_group`]);
/// on the folder itself a list never makes it others', as it is removed
/// ([`lets_others_write_own`]), and any repair goes to `0700` with no list.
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

fn ensure_dir_with(maker: &impl Maker, path: &Path) -> Result<Ensured, Refusal> {
    let protection = maker.protection(Object::Folder).map_err(Refusal::NotMade)?;
    let path = std::path::absolute(path).map_err(Refusal::NotMade)?;
    walk_before(maker, &path)?;
    let is_new = make_new_dir(maker, &path, &protection)?;
    let (path, verdict) = walk_after(maker, &path, &protection)?;
    let folder = match accept(verdict, is_new)? {
        Accepted::Made => Folder::Made,
        Accepted::Kept => Folder::Kept,
        Accepted::ToRepair => repair_with(maker, &path, &protection)?,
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
        is_still_own(maker, above)?;
    }
    if !is_made(maker.make_dir(path, protection), path).map_err(Refusal::NotMade)? {
        return Ok(false);
    }
    is_still_own(maker, path)?;
    maker.set_made(path, protection).map_err(Refusal::NotMade)?;
    // What it took from the folder above.
    maker.strip_extended(path).map_err(|_| Refusal::NotKept)?;
    Ok(true)
}

/// Refused as another user's unless the folder just made at `path` is
/// still a folder of the user's, no link swapped in for it, and the folder
/// above it still passes; checked before anything is written (A-160 Q5).
fn is_still_own(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    if !maker.is_own_made(path).map_err(Refusal::NotPrivate)? {
        return Err(Refusal::ForeignOwner);
    }
    match path.parent() {
        Some(above) => is_safe_from(maker, above),
        None => Ok(()),
    }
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
