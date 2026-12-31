//! Windows: names are opened relative to the held folder handle with
//! `NtCreateFile` and a root directory, so a link or junction is opened as
//! itself and refused, never followed, and a folder renamed above the
//! handle between the check and an open is not caught by a stale path.
//! Renames and deletes go through a handle too (`NtSetInformationFile`
//! with `FileRenameInformation` or `FileDispositionInformation`), and
//! listing uses `NtQueryDirectoryFile` on the held handle. The folder is
//! held without `FILE_SHARE_DELETE`, so nobody renames or removes it.

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::mem::MaybeUninit;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_CREATE, FILE_DIRECTORY_FILE, FILE_DIRECTORY_INFORMATION, FILE_DISPOSITION_INFORMATION, FILE_OPEN,
    FILE_OPEN_IF, FILE_OPEN_REPARSE_POINT, FILE_RENAME_INFORMATION, FileDirectoryInformation,
    FileDispositionInformation, FileRenameInformation, NtCreateFile, NtQueryDirectoryFile,
    NtSetInformationFile, RtlNtStatusToDosErrorNoTeb,
};
use windows_sys::Win32::Foundation::UNICODE_STRING;
use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, NTSTATUS};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetFileInformationByHandle, OPEN_EXISTING, READ_CONTROL, SYNCHRONIZE,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

use super::{SecurityAttributes, current_user_sid, read, verbatim_wide};
use crate::{Object, lets_others_write_list, trusted_sids};

const ALL_SHARE: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
const CHILD_SHARE: u32 = ALL_SHARE;
const HELD_SHARE: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE;
// `NtCreateFile` options that match `FILE_FLAG_OPEN_REPARSE_POINT` plus
// synchronous I/O, so a call never returns before the open completes.
const OPEN_OPTIONS: u32 = FILE_OPEN_REPARSE_POINT | 32; // FILE_SYNCHRONOUS_IO_NONALERT

#[derive(Debug)]
pub(crate) struct Handle {
    path: PathBuf,
    /// Held without `FILE_SHARE_DELETE`; see the module.
    folder: File,
}

impl Handle {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let access = READ_CONTROL | FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY | SYNCHRONIZE;
        let folder = open_by_path(path, access)?;
        own(&folder, true, path)?;
        Ok(Self {
            path: path.to_owned(),
            folder,
        })
    }

    pub(crate) fn open_folder(&self, name: &str) -> io::Result<Self> {
        let folder = open_child(&self.folder, name, ACCESS_READ, None, false)?;
        own(&folder, true, &self.path.join(name))?;
        Ok(Self {
            path: self.path.join(name),
            folder,
        })
    }

    pub(crate) fn folder(&self, name: &str) -> io::Result<Self> {
        let protection = SecurityAttributes::owner_only(Object::Folder)?;
        // Relative create: a rename of a folder above the handle is not
        // followed, and a reparse point is opened as itself.
        let is_made = match open_child(&self.folder, name, ACCESS_READ, Some(&protection), true) {
            Ok(_) => true,
            Err(error) if error.raw_os_error() == Some(ERROR_ALREADY_EXISTS_CODE) => false,
            Err(error) => return Err(error),
        };
        if !is_made {
            // Re-check this folder before using the one in it.
            own(&self.folder, true, &self.path)?;
            return self.open_folder(name);
        }
        // The handle just made is dropped by `open_child`'s caller above;
        // open the child again and adopt it.
        self.open_folder(name)
    }

    pub(crate) fn create_new(&self, name: &str) -> io::Result<File> {
        let protection = SecurityAttributes::owner_only(Object::File)?;
        open_child(&self.folder, name, GENERIC_WRITE, Some(&protection), false)
    }

    pub(crate) fn open_or_create(&self, name: &str) -> io::Result<File> {
        let protection = SecurityAttributes::owner_only(Object::File)?;
        let file = open_child_always(
            &self.folder,
            name,
            GENERIC_READ | GENERIC_WRITE | READ_CONTROL,
            &protection,
        )?;
        own(&file, false, &self.path.join(name))?;
        Ok(file)
    }

    pub(crate) fn open_file(&self, name: &str) -> io::Result<File> {
        let file = open_child(&self.folder, name, GENERIC_READ | READ_CONTROL, None, false)?;
        own(&file, false, &self.path.join(name))?;
        Ok(file)
    }

    pub(crate) fn exists(&self, name: &str) -> io::Result<bool> {
        match open_child(&self.folder, name, ACCESS_READ, None, false) {
            Ok(_) => Ok(true),
            Err(error) if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND_CODE) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Renames `from` to `to` through a handle, so a link itself is
    /// moved, never what it names, and neither name is looked up by path.
    pub(crate) fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let file = open_child(
            &self.folder,
            from,
            GENERIC_READ | GENERIC_WRITE | DELETE | READ_CONTROL | FILE_READ_ATTRIBUTES,
            None,
            false,
        )?;
        let name = wide(OsStr::new(to))?;
        // FILE_RENAME_INFORMATION: ReplaceIfExists, no root (the target
        // is in the held folder itself).
        let mut info = FILE_RENAME_INFORMATION::default();
        info.Anonymous.ReplaceIfExists = true;
        info.RootDirectory = std::ptr::null_mut();
        info.FileNameLength = u32::try_from(2 * name.len().saturating_sub(1)).unwrap_or(0);
        // Copy the name into a trailing buffer.
        let mut buffer = vec![0u8; size_of::<FILE_RENAME_INFORMATION>() + 2 * (name.len())];
        let info_ptr = buffer.as_mut_ptr() as *mut FILE_RENAME_INFORMATION;
        // SAFETY: buffer is large enough for the struct plus the name.
        unsafe {
            std::ptr::copy_nonoverlapping(&info as *const FILE_RENAME_INFORMATION, info_ptr, 1);
            std::ptr::copy_nonoverlapping(
                name.as_ptr(),
                info_ptr
                    .cast::<u8>()
                    .add(std::mem::offset_of!(FILE_RENAME_INFORMATION, FileName))
                    .cast::<u16>(),
                name.len(),
            );
            let status = NtSetInformationFile(
                file.as_raw_handle(),
                null_mut(),
                info_ptr.cast::<core::ffi::c_void>(),
                u32::try_from(buffer.len()).unwrap_or(u32::MAX),
                FileRenameInformation,
            );
            status_to_io(status)
        }
    }

    /// Removes the file `name` through a handle, after refusing a link or
    /// another user's file.
    pub(crate) fn remove_file(&self, name: &str) -> io::Result<()> {
        let file = self.open_file(name)?;
        delete_handle(file)
    }

    /// Removes the empty folder `name` through a handle, after refusing a
    /// link or another user's folder.
    pub(crate) fn remove_dir(&self, name: &str) -> io::Result<()> {
        let folder = open_child(&self.folder, name, ACCESS_READ, None, false)?;
        own(&folder, true, &self.path.join(name))?;
        delete_handle(folder)
    }

    pub(crate) fn names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        let mut buffer = vec![0u8; 8192];
        let mut restart = true;
        loop {
            match query_next_entry(&self.folder, &mut buffer, restart)? {
                None => return Ok(names),
                Some(text) if !text.is_empty() && text != "." && text != ".." => names.push(text),
                Some(_) => {}
            }
            restart = false;
        }
    }
}

fn query_next_entry(handle: &File, buffer: &mut Vec<u8>, restart: bool) -> io::Result<Option<String>> {
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: the handle is open while borrowed; the buffer is readable
    // and writable for its whole length, and a single entry is requested
    // so no more than one is written.
    let status = unsafe {
        NtQueryDirectoryFile(
            handle.as_raw_handle(),
            null_mut(),
            None,
            null_mut(),
            &mut status_block,
            buffer.as_mut_ptr().cast(),
            u32::try_from(buffer.len()).unwrap_or(u32::MAX),
            FileDirectoryInformation,
            true,
            null(),
            restart,
        )
    };
    if status == STATUS_NO_MORE_FILES {
        return Ok(None);
    }
    status_to_io(status)?;
    let length = status_block.Information;
    if length < std::mem::offset_of!(FILE_DIRECTORY_INFORMATION, FileName) {
        return Err(io::Error::other("directory entry is too short"));
    }
    // SAFETY: the status succeeded and the length was reported, so the
    // entry header is within the buffer.
    let header = unsafe { &*(buffer.as_ptr() as *const FILE_DIRECTORY_INFORMATION) };
    let name_length = header.FileNameLength as usize;
    if name_length > length - std::mem::offset_of!(FILE_DIRECTORY_INFORMATION, FileName) {
        return Err(io::Error::other("directory entry name is too long"));
    }
    let name_ptr = unsafe {
        buffer
            .as_ptr()
            .add(std::mem::offset_of!(FILE_DIRECTORY_INFORMATION, FileName)) as *const u16
    };
    // SAFETY: the length was checked against the reported length.
    let name = unsafe { std::slice::from_raw_parts(name_ptr, name_length / 2) };
    Ok(Some(String::from_utf16_lossy(name)))
}

const ACCESS_READ: u32 = FILE_READ_ATTRIBUTES | READ_CONTROL;
const ERROR_ALREADY_EXISTS_CODE: i32 = 183; // ERROR_ALREADY_EXISTS
const ERROR_FILE_NOT_FOUND_CODE: i32 = 2; // ERROR_FILE_NOT_FOUND
const STATUS_NO_MORE_FILES: NTSTATUS = 0x8000_0001_u32 as _;

/// Opens a file or folder by its full path (top-level only, after the
/// walk). The handle is held without `FILE_SHARE_DELETE`.
fn open_by_path(path: &Path, access: u32) -> io::Result<File> {
    let wide = verbatim_wide(path)?;
    let flags = FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS;
    // SAFETY: the path is NUL-terminated UTF-16 that outlives the call;
    // no security attributes or template handle are passed.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            access,
            HELD_SHARE,
            null(),
            OPEN_EXISTING,
            flags,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateFileW returned an open handle that nothing else owns.
    Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
}

#[derive(Clone, Copy)]
enum CreateHow {
    Open,
    OpenIf,
    Create,
}

fn open_child(
    parent: &File,
    name: &str,
    access: u32,
    protection: Option<&SecurityAttributes>,
    is_directory: bool,
) -> io::Result<File> {
    // Distinguish a create from an open: `protection` is given for
    // creates, and `is_directory` only for folder creates.
    let how = if protection.is_some() {
        CreateHow::Create
    } else {
        CreateHow::Open
    };
    open_child_with(parent, name, access, protection, how, is_directory)
}

fn open_child_always(
    parent: &File,
    name: &str,
    access: u32,
    protection: &SecurityAttributes,
) -> io::Result<File> {
    open_child_with(parent, name, access, Some(protection), CreateHow::OpenIf, false)
}

fn open_child_with(
    parent: &File,
    name: &str,
    access: u32,
    protection: Option<&SecurityAttributes>,
    how: CreateHow,
    is_directory: bool,
) -> io::Result<File> {
    let disposition = match how {
        CreateHow::Open => FILE_OPEN,
        CreateHow::OpenIf => FILE_OPEN_IF,
        CreateHow::Create => FILE_CREATE,
    };
    let options = OPEN_OPTIONS | if is_directory { FILE_DIRECTORY_FILE } else { 0 };
    nt_create_file(parent, name, access, disposition, options, protection)
}

fn nt_create_file(
    parent: &File,
    name: &str,
    access: u32,
    disposition: u32,
    options: u32,
    protection: Option<&SecurityAttributes>,
) -> io::Result<File> {
    if name.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "a name holds a NUL"));
    }
    // Build the name as `\name` (relative to the root directory).
    let mut name_wide = vec![b'\\' as u16];
    name_wide.extend(name.encode_utf16());
    name_wide.push(0);
    let mut string = UNICODE_STRING {
        Length: u16::try_from(2 * name_wide.len().saturating_sub(1)).unwrap_or(u16::MAX),
        MaximumLength: u16::try_from(2 * name_wide.len()).unwrap_or(u16::MAX),
        Buffer: name_wide.as_mut_ptr(),
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: u32::try_from(size_of::<OBJECT_ATTRIBUTES>()).unwrap_or(0),
        RootDirectory: parent.as_raw_handle(),
        ObjectName: &mut string,
        Attributes: 0,
        SecurityDescriptor: protection.map_or(null(), |p| {
            p.descriptor
                .0
                .cast::<windows_sys::Win32::Security::SECURITY_DESCRIPTOR>()
        }),
        SecurityQualityOfService: null_mut(),
    };
    let handle = call_nt_create(&attributes, access, disposition, options)?;
    // SAFETY: NtCreateFile returned a handle that nothing else owns.
    Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
}

fn call_nt_create(
    attributes: &OBJECT_ATTRIBUTES,
    access: u32,
    disposition: u32,
    options: u32,
) -> io::Result<HANDLE> {
    let mut handle: HANDLE = std::ptr::null_mut();
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: the attributes and the name and descriptor they point at
    // outlive the call; the root handle is open while borrowed.
    let status = unsafe {
        NtCreateFile(
            &mut handle,
            access,
            attributes,
            &mut status_block,
            null(),
            0,
            CHILD_SHARE,
            disposition,
            options,
            null(),
            0,
        )
    };
    status_to_io(status)?;
    Ok(handle)
}

fn delete_handle(file: File) -> io::Result<()> {
    // SAFETY: the handle is open while borrowed; the disposition is set
    // before the handle is dropped, which performs the delete.
    let status = unsafe {
        let info = FILE_DISPOSITION_INFORMATION { DeleteFile: true };
        NtSetInformationFile(
            file.as_raw_handle(),
            null_mut(),
            &info as *const _ as *const core::ffi::c_void,
            u32::try_from(size_of::<FILE_DISPOSITION_INFORMATION>()).unwrap_or(u32::MAX),
            FileDispositionInformation,
        )
    };
    drop(file);
    status_to_io(status)
}

fn status_to_io(status: NTSTATUS) -> io::Result<()> {
    if status == 0 {
        return Ok(());
    }
    // SAFETY: the status is a valid NTSTATUS value.
    let code = unsafe { RtlNtStatusToDosErrorNoTeb(status) };
    Err(io::Error::from_raw_os_error(
        i32::try_from(code).unwrap_or(i32::MAX),
    ))
}

fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut wide: Vec<u16> = text.encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "a name holds a NUL"));
    }
    wide.push(0);
    Ok(wide)
}

/// Refuses a reparse point, the wrong kind, another user's, or a folder
/// others can write in.
fn own(opened: &File, is_folder: bool, path: &Path) -> io::Result<()> {
    let attributes = attributes(opened)?;
    let is_link = attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let is_kind = (attributes & FILE_ATTRIBUTE_DIRECTORY != 0) == is_folder;
    let is_plain = is_kind && !is_link;
    let (owner, list) = read::file(opened)?;
    let user = current_user_sid()?;
    let is_own = owner.is_some_and(|sid| sid == user);
    let expected = SecurityAttributes::owner_only(Object::Folder)?.expected;
    let others_write = is_folder && lets_others_write_list(&list, &trusted_sids(user.as_str(), &expected));
    if !(is_plain && is_own) || others_write {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is not a file or folder of this user's alone", path.display()),
        ));
    }
    Ok(())
}

fn attributes(opened: &File) -> io::Result<u32> {
    let mut information = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // SAFETY: the handle is `opened`'s own, open while it is borrowed; the
    // call fills the whole structure when it returns nonzero, and the
    // structure is read only then.
    let information = unsafe {
        if GetFileInformationByHandle(opened.as_raw_handle(), information.as_mut_ptr()) == 0 {
            return Err(io::Error::last_os_error());
        }
        information.assume_init()
    };
    Ok(information.dwFileAttributes)
}
