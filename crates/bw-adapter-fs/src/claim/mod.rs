//! Holding a final name with a placeholder file, for volumes with neither a
//! no-replace rename nor hard links (ARCHITECTURE §7.5).
//!
//! A claim is created only where the name is free and records the part file
//! it holds the name for, so an interrupted finalize can be told apart from
//! a file someone else made.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::part::part_path;

const TAG: &[u8] = b"bitwire finalize claim\n";
const MAX_CLAIM_BYTES: u64 = 1024;

/// What holds a name that is taken.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Holder {
    /// A file that is not a claim, or the claim of another part that exists.
    Other,
    /// A claim for this part, left by a finalize that did not finish.
    This,
    /// This part itself, linked at the name by a finalize that stopped
    /// before it unlinked the part.
    Linked,
    /// A claim whose part is gone: the finalize behind it is over.
    Nobody,
}

/// Claims `to` for `part` if `to` is free, then renames `part` over the
/// claim.
pub(crate) fn move_over(part: &Path, to: &Path) -> io::Result<()> {
    write(to, part)?;
    std::fs::rename(part, to)
}

/// Creates the claim on `to` for `part`, failing with `AlreadyExists` when
/// `to` is taken.
pub(crate) fn write(to: &Path, part: &Path) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(to)?;
    file.write_all(&contents(part))?;
    file.sync_data()
}

/// What holds the taken name `path`, from the view of `part`.
pub(crate) fn holder(path: &Path, part: &Path) -> io::Result<Holder> {
    if is_same_file(path, part)? {
        return Ok(Holder::Linked);
    }
    match claimed_for(path)? {
        Some(holder) if holder == part => Ok(Holder::This),
        Some(_) if is_orphaned(path)? => Ok(Holder::Nobody),
        _ => Ok(Holder::Other),
    }
}

/// Whether anything holds `path`, a link that points nowhere included. A
/// claim whose part is gone does not, nor does `path`'s own part, claimed
/// or linked there by a finalize that stopped midway: the job's own bytes.
pub(crate) fn is_held(path: &Path) -> io::Result<bool> {
    if !is_there(path)? {
        return Ok(false);
    }
    let own = part_path(path);
    let is_own = is_same_file(path, &own)? || claimed_for(path)?.as_ref() == Some(&own);
    Ok(!is_own && !is_orphaned(path)?)
}

/// Whether `path` is a folder itself; a link is not followed.
pub(crate) fn is_folder(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether `one` and `other` are one file under two names; links are not
/// followed.
fn is_same_file(one: &Path, other: &Path) -> io::Result<bool> {
    let (Some(one), Some(other)) = (identity(one)?, identity(other)?) else {
        return Ok(false);
    };
    Ok(one == other)
}

/// The file `path` names, as its volume tells files apart.
#[cfg(unix)]
fn identity(path: &Path) -> io::Result<Option<(u64, u64)>> {
    use std::os::unix::fs::MetadataExt;
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(Some((metadata.dev(), metadata.ino()))),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Windows tells files apart by volume and file index, which the standard
/// library does not expose yet; there no file counts as another's link.
#[cfg(not(unix))]
fn identity(_path: &Path) -> io::Result<Option<(u64, u64)>> {
    Ok(None)
}

/// Whether `path` names anything, without following a link.
fn is_there(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether `path` is a claim whose part is gone. The claim is read again
/// after the check, so a part renamed over it meanwhile is not mistaken for
/// a missing one.
fn is_orphaned(path: &Path) -> io::Result<bool> {
    let Some(part) = claimed_for(path)? else {
        return Ok(false);
    };
    if part.try_exists()? {
        return Ok(false);
    }
    Ok(claimed_for(path)?.as_ref() == Some(&part))
}

/// The part that `path` is a claim for, or `None` when it is no claim.
fn claimed_for(path: &Path) -> io::Result<Option<PathBuf>> {
    let metadata = match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        metadata => metadata?,
    };
    if !metadata.is_file() || metadata.len() > MAX_CLAIM_BYTES {
        return Ok(None);
    }
    let bytes = match std::fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        bytes => bytes?,
    };
    Ok(part_named(path, &bytes))
}

fn part_named(path: &Path, bytes: &[u8]) -> Option<PathBuf> {
    let name = std::str::from_utf8(bytes.strip_prefix(TAG)?).ok()?;
    let is_bare_name = Path::new(name).file_name().is_some_and(|bare| bare == name);
    is_bare_name.then(|| path.with_file_name(name))
}

fn contents(part: &Path) -> Vec<u8> {
    let name = part.file_name().unwrap_or_default().to_string_lossy();
    [TAG, name.as_bytes()].concat()
}

#[cfg(test)]
mod tests;
