//! The walk on Windows: each folder below the root is opened itself, never
//! a reparse point's target (`FILE_FLAG_OPEN_REPARSE_POINT`), checked, and
//! held without delete sharing, so none can be renamed or replaced by a
//! link until the file is open; the file is opened the same way.

use std::fs::{File, FileType, OpenOptions};
use std::io;
use std::mem::size_of;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use bw_core::ports::FileIdentity;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO,
    FILE_INFO_BY_HANDLE_CLASS, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, FileBasicInfo,
    FileIdInfo, GetFileInformationByHandleEx,
};

use super::{Refusal, packed};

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

/// The volume serial number, the file id, and `ChangeTime` of `file`.
pub(super) fn identity(file: &File) -> io::Result<FileIdentity> {
    let mut id = FILE_ID_INFO::default();
    information(file, FileIdInfo, &mut id)?;
    let mut basic = FILE_BASIC_INFO::default();
    information(file, FileBasicInfo, &mut basic)?;
    let (low, high) = id.FileId.Identifier.split_at(8);
    let half = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().expect("eight bytes"));
    Ok(packed([
        id.VolumeSerialNumber,
        half(low),
        half(high),
        basic.ChangeTime.cast_unsigned(),
    ]))
}

#[allow(unsafe_code, reason = "GetFileInformationByHandleEx has no safe wrapper")]
fn information<T>(file: &File, class: FILE_INFO_BY_HANDLE_CLASS, out: &mut T) -> io::Result<()> {
    let length = u32::try_from(size_of::<T>()).expect("an information struct is small");
    // SAFETY: the handle is open for the life of `file`, and `out` is a
    // writable struct of the type `class` names, of the length passed.
    let succeeded =
        unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), class, (out as *mut T).cast(), length) };
    if succeeded == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
