//! The walk on Windows: each folder below the root is opened itself, never
//! a reparse point's target (`FILE_FLAG_OPEN_REPARSE_POINT`), checked, and
//! held without delete sharing, so none can be renamed or replaced by a
//! link until the file is open; the file is opened the same way.

use std::fs::{File, FileType, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE,
};

use super::Refusal;

pub(super) fn open_below(folder: &Path, names: &[&str]) -> Result<File, Refusal> {
    let (last, parents) = names.split_last().ok_or(Refusal::NotAFile)?;
    let mut path = folder.to_owned();
    let mut held = Vec::with_capacity(parents.len());
    for name in parents {
        path.push(name);
        let below = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)?;
        let kind = below.metadata()?.file_type();
        if kind.is_symlink() {
            return Err(Refusal::Link);
        }
        if !kind.is_dir() {
            return Err(Refusal::NotAFile);
        }
        held.push(below);
    }
    path.push(last);
    check_kind(std::fs::symlink_metadata(&path)?.file_type())?;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&path)?;
    check_kind(file.metadata()?.file_type())?;
    drop(held);
    Ok(file)
}

fn check_kind(kind: FileType) -> Result<(), Refusal> {
    if kind.is_symlink() {
        return Err(Refusal::Link);
    }
    if kind.is_dir() {
        return Err(Refusal::Folder);
    }
    Ok(())
}
