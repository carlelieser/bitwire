//! Reads the names in a zip's central directory. The zip library indexes
//! entries by name and keeps one of each, so a second entry with a taken
//! name would pass unseen; this walk sees every record.

use super::error::{PackageError, PackageErrorKind};

const END_SIGNATURE: &[u8; 4] = b"PK\x05\x06";
const ENTRY_SIGNATURE: &[u8; 4] = b"PK\x01\x02";
const END_RECORD_BYTES: usize = 22;
const ENTRY_RECORD_BYTES: usize = 46;
/// The longest archive comment, which follows the end record.
const MAX_COMMENT_BYTES: usize = u16::MAX as usize;

/// Every name the central directory lists, in order.
pub(crate) fn names(archive: &[u8]) -> Result<Vec<&[u8]>, PackageError> {
    let end = end_record(archive).ok_or_else(|| malformed("no end of central directory"))?;
    let count = usize::from(u16_at(end, 10).ok_or_else(|| malformed("short end record"))?);
    if count > super::MAX_FILES {
        let reason = format!("holds more than {} files", super::MAX_FILES);
        return Err(PackageError::new(PackageErrorKind::UnexpectedFile, reason));
    }
    let offset = u32_at(end, 16).ok_or_else(|| malformed("short end record"))?;
    if offset == u32::MAX {
        return Err(malformed("zip64 archives are not packages"));
    }
    let mut at = usize::try_from(offset).map_err(|_| malformed("offset out of range"))?;
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        let record = archive.get(at..).ok_or_else(|| malformed("entry out of range"))?;
        let (name, length) = entry(record).ok_or_else(|| malformed("malformed entry"))?;
        names.push(name);
        at = at
            .checked_add(length)
            .ok_or_else(|| malformed("entry out of range"))?;
    }
    Ok(names)
}

/// The last end record, searched from the end past any comment.
fn end_record(archive: &[u8]) -> Option<&[u8]> {
    let lowest = archive.len().checked_sub(END_RECORD_BYTES)?;
    let floor = lowest.saturating_sub(MAX_COMMENT_BYTES);
    (floor..=lowest)
        .rev()
        .find(|at| archive[*at..].starts_with(END_SIGNATURE))
        .map(|at| &archive[at..])
}

/// The entry's name and the length of its whole record.
fn entry(record: &[u8]) -> Option<(&[u8], usize)> {
    if !record.starts_with(ENTRY_SIGNATURE) {
        return None;
    }
    let name_length = usize::from(u16_at(record, 28)?);
    let extra_length = usize::from(u16_at(record, 30)?);
    let comment_length = usize::from(u16_at(record, 32)?);
    let name = record.get(ENTRY_RECORD_BYTES..ENTRY_RECORD_BYTES + name_length)?;
    Some((
        name,
        ENTRY_RECORD_BYTES + name_length + extra_length + comment_length,
    ))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn malformed(reason: &str) -> PackageError {
    PackageError::new(PackageErrorKind::NotZip, format!("central directory: {reason}"))
}

/// Refuses a name the central directory lists twice.
pub(crate) fn check_unique(archive: &[u8]) -> Result<(), PackageError> {
    let names = names(archive)?;
    for (index, name) in names.iter().enumerate() {
        if names[..index].contains(name) {
            let reason = format!("{} appears twice", String::from_utf8_lossy(name));
            return Err(PackageError::new(PackageErrorKind::DuplicateFile, reason));
        }
    }
    Ok(())
}
