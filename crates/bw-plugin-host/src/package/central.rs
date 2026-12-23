//! Reads the names in a zip's central directory. The zip library indexes
//! entries by name and keeps one of each, so a second entry with a taken
//! name would pass unseen; this walk sees every record. The library also
//! tries end records in turn and tolerates data before and after the
//! archive, so a package is read only when both see one directory: the end
//! record is the archive's last 22 bytes, with no comment, and the
//! directory runs from the offset it names up to it (PLUGINS §3).

use std::io::Cursor;

use zip::ZipArchive;

use super::error::{PackageError, PackageErrorKind};

const END_SIGNATURE: &[u8; 4] = b"PK\x05\x06";
const ENTRY_SIGNATURE: &[u8; 4] = b"PK\x01\x02";
const END_RECORD_BYTES: usize = 22;
const ENTRY_RECORD_BYTES: usize = 46;
/// What a zip64 archive writes in a 16-bit count or a 32-bit offset.
const ZIP64_COUNT: u16 = u16::MAX;
const ZIP64_OFFSET: u32 = u32::MAX;

/// The central directory the end record describes.
struct Directory<'a> {
    names: Vec<&'a [u8]>,
    start: u64,
}

/// Refuses an archive whose directory the zip library could read otherwise
/// than this walk, or that lists a name twice.
pub(crate) fn check(archive: &[u8], zip: &ZipArchive<Cursor<&[u8]>>) -> Result<(), PackageError> {
    let directory = directory(archive)?;
    let is_same_start = zip.offset() == 0 && zip.central_directory_start() == directory.start;
    if !is_same_start || !zip.comment().is_empty() {
        return Err(malformed("the zip reader found another central directory"));
    }
    check_unique(&directory.names)?;
    if directory.names.len() != zip.len() {
        return Err(malformed("the zip reader lists other entries"));
    }
    Ok(())
}

fn directory(archive: &[u8]) -> Result<Directory<'_>, PackageError> {
    let end_at = archive
        .len()
        .checked_sub(END_RECORD_BYTES)
        .filter(|at| archive[*at..].starts_with(END_SIGNATURE))
        .ok_or_else(|| malformed("the archive does not end with its end record"))?;
    let end = &archive[end_at..];
    if u16_at(end, 20) != Some(0) {
        return Err(malformed("an archive comment is not allowed"));
    }
    let count = u16_at(end, 10).ok_or_else(|| malformed("short end record"))?;
    let size = u32_at(end, 12).ok_or_else(|| malformed("short end record"))?;
    let offset = u32_at(end, 16).ok_or_else(|| malformed("short end record"))?;
    if count == ZIP64_COUNT || offset == ZIP64_OFFSET {
        return Err(malformed("zip64 archives are not packages"));
    }
    if usize::from(count) > super::MAX_FILES {
        let reason = format!("holds more than {} files", super::MAX_FILES);
        return Err(PackageError::new(PackageErrorKind::UnexpectedFile, reason));
    }
    let start = usize::try_from(offset).map_err(|_| malformed("offset out of range"))?;
    let length = usize::try_from(size).map_err(|_| malformed("size out of range"))?;
    if start.checked_add(length) != Some(end_at) {
        return Err(malformed("the directory does not end at the end record"));
    }
    let names = walk(&archive[start..end_at], usize::from(count))?;
    Ok(Directory {
        names,
        start: u64::from(offset),
    })
}

/// The names of `count` records that fill `records` exactly.
fn walk(records: &[u8], count: usize) -> Result<Vec<&[u8]>, PackageError> {
    let mut names = Vec::with_capacity(count);
    let mut at = 0_usize;
    for _ in 0..count {
        let record = records.get(at..).ok_or_else(|| malformed("entry out of range"))?;
        let (name, length) = entry(record).ok_or_else(|| malformed("malformed entry"))?;
        names.push(name);
        at = at
            .checked_add(length)
            .ok_or_else(|| malformed("entry out of range"))?;
    }
    if at != records.len() {
        return Err(malformed("the directory holds more than its entries"));
    }
    Ok(names)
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
fn check_unique(names: &[&[u8]]) -> Result<(), PackageError> {
    for (index, name) in names.iter().enumerate() {
        if names[..index].contains(name) {
            let reason = format!("{} appears twice", String::from_utf8_lossy(name));
            return Err(PackageError::new(PackageErrorKind::DuplicateFile, reason));
        }
    }
    Ok(())
}
