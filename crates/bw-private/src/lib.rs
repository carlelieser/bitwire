//! Owner-only folders, files and pipes (ARCHITECTURE §3).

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    Made,
    Kept,
    Repaired,
}

/// Use `path` from then on, so a link re-pointed after the check is not
/// followed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ensured {
    pub folder: Folder,
    pub path: PathBuf,
}

#[derive(Debug)]
pub enum Refusal {
    NotMade(io::Error),
    ForeignOwner,
    /// Its owner could re-point the link.
    ForeignLinkAbove { link: PathBuf, depth: usize },
    NotPrivate(io::Error),
    /// Its volume keeps no owners, modes or access lists.
    NotKept,
    /// What it holds may be others', or a folder above lets them replace it.
    OthersCanChange,
}

/// A folder others could write in is refused, not repaired: what it holds
/// may be theirs.
pub fn ensure_dir_private(path: &Path) -> Result<Ensured, Refusal> {
    ensure_dir_with(&Native, path)
}

/// An existing file is refused and left alone: its access is not this
/// crate's to vouch for.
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

fn repair_with<M: Maker>(maker: &M, path: &Path, protection: &M::Protection) -> Result<Folder, Refusal> {
    maker.strip_extended(path).map_err(|_| Refusal::NotKept)?;
    maker.repair(path, protection).map_err(Refusal::NotPrivate)?;
    let found = maker.folder(path, protection).map_err(Refusal::NotPrivate)?;
    match decide(found) {
        Verdict::Leave => Ok(Folder::Repaired),
        Verdict::Repair | Verdict::Refuse | Verdict::Unkept | Verdict::Changeable => Err(Refusal::NotKept),
    }
}

fn make_new_dir<M: Maker>(maker: &M, path: &Path, protection: &M::Protection) -> Result<bool, Refusal> {
    let missing: Vec<&Path> = path
        .ancestors()
        .skip(1)
        .take_while(|above| !above.as_os_str().is_empty() && !above.exists())
        .collect();
    for above in missing.into_iter().rev() {
        // Made meanwhile by someone else: checked with the rest later.
        let is_kept = maker
            .make_above(above)
            .or_else(|error| is_made(Err(error), above).map(|_| true));
        if !is_kept.map_err(Refusal::NotMade)? {
            // Its volume keeps no modes.
            return Err(Refusal::NotKept);
        }
        is_still_own(maker, above)?;
    }
    if !is_made(maker.make_dir(path, protection), path).map_err(Refusal::NotMade)? {
        return Ok(false);
    }
    is_still_own(maker, path)?;
    maker.set_made(path, protection).map_err(Refusal::NotMade)?;
    // It may have inherited a list from the folder above.
    maker.strip_extended(path).map_err(|_| Refusal::NotKept)?;
    Ok(true)
}

/// Guards against a link swapped in for the folder just made, or the folder
/// above changing, before anything is written.
fn is_still_own(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    if !maker.is_own_made(path).map_err(Refusal::NotPrivate)? {
        return Err(Refusal::ForeignOwner);
    }
    match path.parent() {
        Some(above) => is_safe_from(maker, above),
        None => Ok(()),
    }
}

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
