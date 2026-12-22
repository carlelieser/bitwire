//! How a volume compares file names (ARCHITECTURE §7.5).
//!
//! Case is learned from the volume: the deepest existing folder on the path
//! whose name has letters is looked up with their case swapped, and the
//! volume ignores case when that finds the same folder. Normalization
//! follows the platform: Apple's file systems hold the composed and
//! decomposed forms of a name as one; others compare the bytes.

use std::fs::Metadata;
use std::io;
use std::path::Path;

use bw_core::path::NameFolding;

/// How the volume holding `folder`, or its nearest existing folder above,
/// compares names.
pub(crate) fn of(folder: &Path) -> io::Result<NameFolding> {
    let is_normalization_insensitive = cfg!(target_vendor = "apple");
    for candidate in folder.ancestors() {
        let Some(swapped) = swapped_case(candidate) else {
            continue;
        };
        let original = match std::fs::symlink_metadata(candidate) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            metadata => metadata?,
        };
        let is_case_insensitive = match std::fs::symlink_metadata(candidate.with_file_name(swapped)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            other => is_same_entry(&original, &other?),
        };
        return Ok(NameFolding {
            is_case_insensitive,
            is_normalization_insensitive,
        });
    }
    Ok(NameFolding {
        is_case_insensitive: cfg!(any(windows, target_vendor = "apple")),
        is_normalization_insensitive,
    })
}

/// `path`'s last name with each letter's case swapped, when that changes it.
fn swapped_case(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let swapped: String = name
        .chars()
        .map(|character| {
            if character.is_uppercase() {
                character.to_lowercase().collect::<String>()
            } else {
                character.to_uppercase().collect()
            }
        })
        .collect();
    (swapped != name).then_some(swapped)
}

#[cfg(unix)]
fn is_same_entry(one: &Metadata, other: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (one.dev(), one.ino()) == (other.dev(), other.ino())
}

/// Windows has no stable file index in `std`; a folder found under the
/// swapped name is taken as the same one, as two folders whose names differ
/// only in case are rare there.
#[cfg(not(unix))]
fn is_same_entry(_one: &Metadata, other: &Metadata) -> bool {
    other.is_dir()
}
