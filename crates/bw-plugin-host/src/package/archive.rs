//! Unpacks a `.bwx` zip into memory, refusing anything outside the package
//! layout (PLUGINS §3). Each entry's metadata is checked before it is
//! inflated, and sizes are checked on the bytes actually inflated, never on
//! what the archive claims.

use std::io::{Cursor, Read};

use zip::ZipArchive;
use zip::read::ZipFile;
use zip::result::ZipError;

use super::central;
use super::error::{PackageError, PackageErrorKind};
use super::{MAX_ICON_BYTES, MAX_UNPACKED_BYTES};
use crate::manifest::MAX_MANIFEST_BYTES;

/// Files a package may hold besides `locales/<lang>.ftl`.
const FIXED_FILES: [&str; 6] = [
    super::MANIFEST,
    super::COMPONENT,
    super::ICON,
    "README.md",
    "LICENSE",
    super::SIGNATURE,
];
/// The longest locale tag, as BCP 47 bounds a language tag.
const MAX_LOCALE_BYTES: usize = 35;
/// Files with a limit of their own, inflated no further than it.
const FILE_LIMITS: [(&str, usize); 2] = [
    (super::MANIFEST, MAX_MANIFEST_BYTES),
    (super::ICON, MAX_ICON_BYTES),
];

type Zip<'a> = ZipArchive<Cursor<&'a [u8]>>;

/// One file of the package, by its path in the archive.
pub(crate) struct Entry {
    pub path: String,
    pub bytes: Vec<u8>,
}

pub(crate) fn unpack(archive: &[u8]) -> Result<Vec<Entry>, PackageError> {
    let mut zip = ZipArchive::new(Cursor::new(archive)).map_err(not_zip)?;
    central::check(archive, &zip)?;
    let mut entries: Vec<Entry> = Vec::new();
    let mut budget = MAX_UNPACKED_BYTES;
    for index in 0..zip.len() {
        let Some(path) = checked_path(&mut zip, index)? else {
            continue;
        };
        let file = zip.by_index(index).map_err(not_zip)?;
        let bytes = inflate(file, &path, budget)?;
        budget -= bytes.len();
        entries.push(Entry { path, bytes });
    }
    Ok(entries)
}

fn not_zip(error: ZipError) -> PackageError {
    PackageError::new(PackageErrorKind::NotZip, error.to_string())
}

/// The entry's path when it is a file of the layout; `None` for the
/// `locales/` folder entry.
fn checked_path(zip: &mut Zip<'_>, index: usize) -> Result<Option<String>, PackageError> {
    let file = zip.by_index_raw(index).map_err(not_zip)?;
    let name = file.name().map_err(not_zip)?.into_owned();
    if file.encrypted() {
        return Err(PackageError::new(
            PackageErrorKind::Encrypted,
            format!("{name:?} is encrypted"),
        ));
    }
    let is_plain = is_plain_path(&name) && file.enclosed_name().is_some() && !file.is_symlink();
    if !is_plain {
        return Err(PackageError::new(
            PackageErrorKind::UnsafePath,
            format!("{name:?} is not a plain path"),
        ));
    }
    if file.is_dir() && name == "locales/" {
        return Ok(None);
    }
    let is_layout = FIXED_FILES.contains(&name.as_str()) || is_locale(&name);
    if file.is_dir() || !is_layout {
        return Err(PackageError::new(
            PackageErrorKind::UnexpectedFile,
            format!("{name:?} is not a file of the package layout"),
        ));
    }
    Ok(Some(name))
}

/// Relative, with `/` separators and no empty, `.`, or `..` component.
fn is_plain_path(name: &str) -> bool {
    let is_separated = !name.contains('\\') && !name.starts_with('/');
    let components = name.trim_end_matches('/').split('/');
    is_separated
        && components
            .into_iter()
            .all(|part| !matches!(part, "" | "." | ".."))
}

fn is_locale(path: &str) -> bool {
    let Some(tag) = path
        .strip_prefix("locales/")
        .and_then(|rest| rest.strip_suffix(".ftl"))
    else {
        return false;
    };
    let is_charset = tag
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    is_charset && (1..=MAX_LOCALE_BYTES).contains(&tag.len())
}

/// Reads at most the file's own limit, or `budget` when that is less, and
/// one byte more to tell an overrun.
fn inflate(file: ZipFile<'_, Cursor<&[u8]>>, path: &str, budget: usize) -> Result<Vec<u8>, PackageError> {
    let own = FILE_LIMITS
        .iter()
        .find(|(name, _)| *name == path)
        .map(|(_, limit)| *limit);
    let limit = own.map_or(budget, |own| own.min(budget));
    let mut bytes = Vec::new();
    file.take(u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| PackageError::new(PackageErrorKind::NotZip, format!("{path}: {error}")))?;
    if bytes.len() <= limit {
        return Ok(bytes);
    }
    let reason = match own {
        Some(own) if own <= budget => format!("{path} unpacks to more than {own} bytes"),
        _ => format!("its files unpack to more than {MAX_UNPACKED_BYTES} bytes"),
    };
    Err(PackageError::new(PackageErrorKind::FileTooLarge, reason))
}
