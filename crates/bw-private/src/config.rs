//! `config.toml` kept private to the user (A-167): the file is made
//! owner-only where it lies, and so is Bitwire's own folder for it. A
//! folder shared with other programs, such as `~/.config`, is never
//! changed. One others could change is refused, as starting without what
//! it sets, such as a proxy, could send traffic another way.

use std::io;
use std::path::Path;

use crate::{Maker, Native, Object, Refusal, Verdict, decide, repair_with};

/// What a thing's access list says of others' writes, read for
/// `config.toml` only: a list that lets someone not trusted change it is
/// refused, never removed, as what it holds may be theirs (A-167, #648).
/// The data folder's lists are always removed instead.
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
    /// private. It is read all the same: what it holds is no secret, as
    /// passwords are kept in the credential store. `reason` is the
    /// system's, when it gave one (P-139).
    NotPrivate { reason: Option<String> },
}

/// Why a thing was left open to others' reads: the system's reason, when
/// it gave one.
struct Unkept(Option<String>);

impl Unkept {
    fn by(error: &io::Error) -> Self {
        Self(Some(error.to_string()))
    }
}

/// Checks `file`, and its folder when that is [`ConfigFolder::Own`]: one
/// others could change, or another user's, is refused by which it is; one
/// others may only read is made owner-only.
pub fn ensure_config_private(file: &Path, folder: ConfigFolder) -> Result<ConfigState, ConfigPart> {
    ensure_config_with(&Native, file, folder)
}

pub(crate) fn ensure_config_with(
    maker: &(impl Maker + ListedWriters),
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

/// Whether the thing at `path` is private, once repaired if it was the
/// user's and only readable by others, and why not; refused as `part` when
/// others could change it, by its mode or its list. One that cannot be
/// read is not private, and its read says why after.
fn is_kept(
    maker: &(impl Maker + ListedWriters),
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
        Verdict::Refuse | Verdict::Changeable => Err(part),
        Verdict::Leave => Ok(Ok(())),
        Verdict::Unkept => Ok(Err(Unkept(None))),
        Verdict::Repair => Ok(repair_with(maker, path, &protection)
            .map(drop)
            .map_err(unkept_by)),
    }
}

/// A repair that failed: the system's error, when it gave one; none when
/// what it read back was still open, as on a drive that keeps nothing.
fn unkept_by(refusal: Refusal) -> Unkept {
    match refusal {
        Refusal::NotMade(error) | Refusal::NotPrivate(error) => Unkept::by(&error),
        _ => Unkept(None),
    }
}
