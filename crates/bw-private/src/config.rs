//! `config.toml` kept private to the user: the file and Bitwire's own folder
//! for it are made owner-only; a shared folder such as `~/.config` is never
//! changed. One others could change is refused, as starting without what it
//! sets, such as a proxy, could send traffic another way.

use std::io;
use std::path::Path;

use crate::{Found, Maker, Native, Object, Refusal, Verdict, decide, repair_with};

/// For `config.toml` only: a list letting someone untrusted change it is
/// refused, never removed, as what it holds may be theirs (#648). The data
/// folder's lists are always removed instead.
pub(crate) trait ListedWriters {
    fn lets_others_write_by_list(&self, path: &Path) -> bool;
}

#[cfg(unix)]
impl ListedWriters for Native {
    fn lets_others_write_by_list(&self, path: &Path) -> bool {
        let list = crate::acl_native::access_list(path);
        crate::list_lets_others_write(&list, crate::unix::effective_uid(), self)
    }
}

/// Windows's list is the protection itself, read with the thing.
#[cfg(windows)]
impl ListedWriters for Native {
    fn lets_others_write_by_list(&self, _: &Path) -> bool {
        false
    }
}

/// Root, or SYSTEM or Administrators on Windows, may own `config.toml` (#591).
pub(crate) trait SystemOwners {
    fn is_system_owned(&self, path: &Path) -> io::Result<bool>;
}

#[cfg(unix)]
impl SystemOwners for Native {
    fn is_system_owned(&self, path: &Path) -> io::Result<bool> {
        use std::os::unix::fs::MetadataExt;
        let uid = crate::reported::uid(path, std::fs::metadata(path)?.uid());
        Ok(crate::is_trusted_owner(uid, crate::unix::effective_uid()))
    }
}

/// What the folder `config.toml` is read from is to Bitwire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigFolder {
    /// Bitwire's own, `<config dir>/bitwire`: checked and repaired as the
    /// file is.
    Own,
    /// Shared with other programs, such as one a flag names, or the data
    /// folder, which is checked already: never changed.
    Shared,
}

/// Which of the two others could change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigPart {
    File,
    Folder,
}

/// What became of `config.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigState {
    /// There is none: nothing is read, so nothing is checked.
    Absent,
    /// Private, as found or once repaired.
    Private,
    /// Others may read it, or its own folder, and it could not be made
    /// private. It is read all the same: passwords are kept in the
    /// credential store, so it holds no secret. `reason` is the system's.
    NotPrivate { reason: Option<String> },
}

struct Unkept(Option<String>);

impl Unkept {
    fn by(error: &io::Error) -> Self {
        Self(Some(error.to_string()))
    }
}

/// Checks `file`, and its folder when that is [`ConfigFolder::Own`]. One
/// others could change, or another user's, is refused; one others may only
/// read is made owner-only. The system's is read as it is, with a warning
/// when others may read it (#591).
pub fn ensure_config_private(file: &Path, folder: ConfigFolder) -> Result<ConfigState, ConfigPart> {
    ensure_config_with(&Native, file, folder)
}

pub(crate) fn ensure_config_with(
    maker: &(impl Maker + ListedWriters + SystemOwners),
    file: &Path,
    folder: ConfigFolder,
) -> Result<ConfigState, ConfigPart> {
    match std::fs::metadata(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(ConfigState::Absent),
        _ => {}
    }
    let folder_kept = match (folder, file.parent()) {
        (ConfigFolder::Own, Some(parent)) => is_kept(maker, parent, ConfigPart::Folder)?,
        _ => Ok(()),
    };
    let file_kept = is_kept(maker, file, ConfigPart::File)?;
    Ok(match folder_kept.and(file_kept) {
        Ok(()) => ConfigState::Private,
        Err(Unkept(reason)) => ConfigState::NotPrivate { reason },
    })
}

/// Refused as `part` when others could change it, by mode or list. One that
/// cannot be read is not private.
fn is_kept(
    maker: &(impl Maker + ListedWriters + SystemOwners),
    path: &Path,
    part: ConfigPart,
) -> Result<Result<(), Unkept>, ConfigPart> {
    let object = match part {
        ConfigPart::File => Object::File,
        ConfigPart::Folder => Object::Folder,
    };
    let protection = match maker.protection(object) {
        Ok(protection) => protection,
        Err(error) => return Ok(Err(Unkept::by(&error))),
    };
    let found = match maker.folder(path, &protection) {
        Ok(found) => found,
        Err(error) => return Ok(Err(Unkept::by(&error))),
    };
    if maker.lets_others_write_by_list(path) {
        return Err(part);
    }
    match decide(found) {
        Verdict::Refuse => kept_by_system(maker, path, found, part),
        Verdict::Changeable => Err(part),
        Verdict::Leave => Ok(Ok(())),
        Verdict::Unkept => Ok(Err(Unkept(None))),
        Verdict::Repair => Ok(repair_with(maker, path, &protection).map(drop).map_err(unkept_by)),
    }
}

/// Another account's thing is refused unless the system owns it (#591): then
/// it is read as it is, never repaired, and still refused when others could
/// change it. An owner that cannot be read back is not trusted.
fn kept_by_system(
    maker: &impl SystemOwners,
    path: &Path,
    found: Found,
    part: ConfigPart,
) -> Result<Result<(), Unkept>, ConfigPart> {
    let is_system_owned = maker.is_system_owned(path).map_err(|_| part)?;
    if !is_system_owned || found.others_can_write {
        return Err(part);
    }
    Ok(if found.is_private {
        Ok(())
    } else {
        Err(Unkept(None))
    })
}

/// No error when what it read back was still open, as on a drive that keeps nothing.
fn unkept_by(refusal: Refusal) -> Unkept {
    match refusal {
        Refusal::NotMade(error) | Refusal::NotPrivate(error) => Unkept::by(&error),
        _ => Unkept(None),
    }
}
