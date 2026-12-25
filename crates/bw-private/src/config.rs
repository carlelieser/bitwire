//! `config.toml` kept private to the user (A-167): the file is made
//! owner-only where it lies, and so is Bitwire's own folder for it. A
//! folder shared with other programs, such as `~/.config`, is never
//! changed. One others could change is refused, as starting without what
//! it sets, such as a proxy, could send traffic another way.

use std::io;
use std::path::Path;

use crate::{Maker, Native, Object, Verdict, decide, repair_with};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigState {
    /// There is none: nothing is read, so nothing is checked.
    Absent,
    /// Private, as found or once repaired.
    Private,
    /// Others may read it, or its own folder, and it could not be made
    /// private. It is read all the same: what it holds is no secret, as
    /// passwords are kept in the credential store.
    NotPrivate,
}

/// Checks `file`, and its folder when that is [`ConfigFolder::Own`]: one
/// others could change, or another user's, is refused by which it is; one
/// others may only read is made owner-only.
pub fn ensure_config_private(file: &Path, folder: ConfigFolder) -> Result<ConfigState, ConfigPart> {
    ensure_config_with(&Native, file, folder)
}

pub(crate) fn ensure_config_with(
    maker: &impl Maker,
    file: &Path,
    folder: ConfigFolder,
) -> Result<ConfigState, ConfigPart> {
    match std::fs::metadata(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(ConfigState::Absent),
        _ => {}
    }
    let is_folder_private = match (folder, file.parent()) {
        (ConfigFolder::Own, Some(parent)) => is_kept(maker, parent, ConfigPart::Folder)?,
        _ => true,
    };
    let is_file_private = is_kept(maker, file, ConfigPart::File)?;
    Ok(if is_folder_private && is_file_private {
        ConfigState::Private
    } else {
        ConfigState::NotPrivate
    })
}

/// Whether the thing at `path` is private, once repaired if it was the
/// user's and only readable by others; refused as `part` when others could
/// change it. One that cannot be read is not private, and its read says
/// why after.
fn is_kept(maker: &impl Maker, path: &Path, part: ConfigPart) -> Result<bool, ConfigPart> {
    let object = match part {
        ConfigPart::File => Object::File,
        ConfigPart::Folder => Object::Folder,
    };
    let Ok(protection) = maker.protection(object) else {
        return Ok(false);
    };
    let Ok(found) = maker.folder(path, &protection) else {
        return Ok(false);
    };
    match decide(found) {
        Verdict::Refuse | Verdict::Changeable => Err(part),
        Verdict::Leave => Ok(true),
        Verdict::Unkept => Ok(false),
        Verdict::Repair => Ok(repair_with(maker, path, &protection).is_ok()),
    }
}
