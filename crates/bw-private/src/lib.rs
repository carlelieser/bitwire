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
    /// Whether what is at `path`, read without a link followed, is a folder
    /// of the user's: what a folder just made must still be.
    fn is_own_made(&self, path: &Path) -> io::Result<bool>;
    fn make_file(&self, path: &Path, protection: &Self::Protection) -> io::Result<File>;
    /// The folder at `path`, a path with no link in it.
    fn folder(&self, path: &Path, protection: &Self::Protection) -> io::Result<Found>;
    /// The owner of the link at `path` itself; none when it is no link.
    fn link_owner(&self, path: &Path) -> io::Result<Option<Owner>>;
    /// Whether what is at `path`, above the data folder, keeps it from
    /// others: no link, nothing at all, or a link the user or the system
    /// owns ([`is_trusted_owner`], [`is_trusted_link_owner`]).
    fn is_trusted_link(&self, path: &Path) -> io::Result<bool>;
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
    walk_before(maker, &path)?;
    let is_new = make_new_dir(maker, &path, &protection)?;
    let (path, verdict) = walk_after(maker, &path, &protection)?;
    let folder = match (verdict, is_new) {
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

/// The shared walk's first half, before anything is made or used (A-160):
/// no link of another user's above `path`, and the folders already above
/// it closed to others, so nothing is made under one others could change.
pub(crate) fn walk_before(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    refuse_foreign_links_above(maker, path)?;
    if let Some(above) = path.ancestors().skip(1).find(|above| above.is_dir()) {
        is_safe_from(maker, above)?;
    }
    Ok(())
}

/// The shared walk's second half, once the folder is there: the links above
/// again (one may have been planted at a folder made meanwhile), the link
/// `path` ends in, then the resolved folder, the folder above it, and what
/// the folder reads as. Its resolved path, and the verdict on it.
pub(crate) fn walk_after<M: Maker>(
    maker: &M,
    path: &Path,
    protection: &M::Protection,
) -> Result<(PathBuf, Verdict), Refusal> {
    refuse_foreign_links_above(maker, path)?;
    refuse_foreign_link(maker, path)?;
    let path = std::fs::canonicalize(path).map_err(Refusal::NotPrivate)?;
    if let Some(above) = path.parent() {
        is_safe_from(maker, above)?;
    }
    let found = maker.folder(&path, protection).map_err(Refusal::NotPrivate)?;
    Ok((path, decide(found)))
}

/// Refused, naming the link, when a link on `path`, above its last part,
/// is neither the user's nor the system's: its owner could re-point it.
fn refuse_foreign_links_above(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    for (depth, above) in path.ancestors().enumerate().skip(1) {
        if !maker.is_trusted_link(above).map_err(Refusal::NotPrivate)? {
            let link = above.to_path_buf();
            return Err(Refusal::ForeignLinkAbove { link, depth });
        }
    }
    Ok(())
}

/// Refused when `path` ends in a link of another user's, or in one with no
/// owner; any other link, or none, passes.
fn refuse_foreign_link(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    match maker.link_owner(path).map_err(Refusal::NotPrivate)? {
        None | Some(Owner::User) => Ok(()),
        Some(Owner::Other) => Err(Refusal::ForeignOwner),
        Some(Owner::Missing) => Err(Refusal::NotKept),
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
