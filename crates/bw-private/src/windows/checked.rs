//! Windows: each name is opened by its path in the folder with
//! `FILE_FLAG_OPEN_REPARSE_POINT`, so a link or a junction there is opened
//! as itself and refused, never followed; what is made gets the owner-only
//! access list as it is made. The folder itself is held without
//! `FILE_SHARE_DELETE`, so nobody renames or removes it while it is held;
//! but as each name is opened by its path, a folder above it renamed
//! between the check and an open is not caught. Opens relative to the
//! folder's handle are #520.

use std::fs::File;
use std::io;
use std::mem::MaybeUninit;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetFileInformationByHandle, OPEN_ALWAYS, OPEN_EXISTING, READ_CONTROL,
};

use super::{SecurityAttributes, current_user_sid, read, verbatim_wide};
use crate::{Object, lets_others_write_list, trusted_sids};

/// How a name is opened: as it is, as a folder held so nobody renames or
/// removes it (`Held`), or made with the owner-only list when nothing has
/// it (`New`), or either (`Always`).
enum Disposition<'a> {
    Existing,
    Held,
    New(&'a SecurityAttributes),
    Always(&'a SecurityAttributes),
}

#[derive(Debug)]
pub(crate) struct Handle {
    path: PathBuf,
    /// Held open without `FILE_SHARE_DELETE`: the folder checked cannot be
    /// renamed or removed while it is. The names in it are still opened by
    /// their paths (see the module).
    folder: File,
}

impl Handle {
    /// The path it was checked by.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let access = READ_CONTROL | FILE_READ_ATTRIBUTES;
        let folder = open(path, access, Disposition::Held)?;
        own(&folder, true, path)?;
        Ok(Self {
            path: path.to_owned(),
            folder,
        })
    }

    pub(crate) fn open_folder(&self, name: &str) -> io::Result<Self> {
        Self::open(&self.path.join(name))
    }

    /// `RemoveDirectoryW` removes a link itself, but the folder is opened
    /// as itself and checked first, then let go.
    pub(crate) fn remove_dir(&self, name: &str) -> io::Result<()> {
        drop(self.open_folder(name)?);
        std::fs::remove_dir(self.path.join(name))
    }

    pub(crate) fn folder(&self, name: &str) -> io::Result<Self> {
        let path = self.path.join(name);
        let protection = SecurityAttributes::owner_only(Object::Folder)?;
        let wide = verbatim_wide(&path)?;
        // SAFETY: the path is NUL-terminated UTF-16, and the attributes live
        // in `protection`; both outlive the call, which only reads them.
        let is_made = unsafe { CreateDirectoryW(wide.as_ptr(), &protection.attributes) } != 0;
        let error = io::Error::last_os_error();
        let is_there = error.raw_os_error() == i32::try_from(ERROR_ALREADY_EXISTS).ok();
        if !is_made && !is_there {
            return Err(error);
        }
        // This folder still passes before the one in it is used (A-160 Q5).
        own(&self.folder, true, &self.path)?;
        Self::open(&path)
    }

    pub(crate) fn create_new(&self, name: &str) -> io::Result<File> {
        let protection = SecurityAttributes::owner_only(Object::File)?;
        open(
            &self.path.join(name),
            GENERIC_WRITE,
            Disposition::New(&protection),
        )
    }

    pub(crate) fn open_or_create(&self, name: &str) -> io::Result<File> {
        let protection = SecurityAttributes::owner_only(Object::File)?;
        let access = GENERIC_READ | GENERIC_WRITE | READ_CONTROL;
        let path = self.path.join(name);
        let file = open(&path, access, Disposition::Always(&protection))?;
        own(&file, false, &path)?;
        Ok(file)
    }

    pub(crate) fn open_file(&self, name: &str) -> io::Result<File> {
        let access = GENERIC_READ | READ_CONTROL;
        let path = self.path.join(name);
        let file = open(&path, access, Disposition::Existing)?;
        own(&file, false, &path)?;
        Ok(file)
    }

    pub(crate) fn exists(&self, name: &str) -> io::Result<bool> {
        match std::fs::symlink_metadata(self.path.join(name)) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// `MoveFileExW`, which moves a link itself, never what it names.
    pub(crate) fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        std::fs::rename(self.path.join(from), self.path.join(to))
    }

    /// `DeleteFileW` removes a link itself, but a link is refused first.
    pub(crate) fn remove_file(&self, name: &str) -> io::Result<()> {
        drop(self.open_file(name)?);
        std::fs::remove_file(self.path.join(name))
    }

    pub(crate) fn names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&self.path)? {
            names.extend(entry?.file_name().into_string().ok());
        }
        Ok(names)
    }
}

/// `path` opened as itself: a reparse point is opened as one, never
/// followed.
fn open(path: &Path, access: u32, disposition: Disposition<'_>) -> io::Result<File> {
    let wide = verbatim_wide(path)?;
    let share = match disposition {
        Disposition::Held => FILE_SHARE_READ | FILE_SHARE_WRITE,
        _ => FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
    };
    let flags = FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS;
    let (how, attributes): (u32, *const SECURITY_ATTRIBUTES) = match disposition {
        Disposition::Existing | Disposition::Held => (OPEN_EXISTING, null()),
        Disposition::New(protection) => (CREATE_NEW, &protection.attributes),
        Disposition::Always(protection) => (OPEN_ALWAYS, &protection.attributes),
    };
    // SAFETY: the path is NUL-terminated UTF-16 that outlives the call; the
    // attributes, when given, live in the caller's protection past it; no
    // template handle is passed.
    let handle = unsafe { CreateFileW(wide.as_ptr(), access, share, attributes, how, flags, null_mut()) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateFileW returned an open handle that nothing else owns.
    Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
}

/// Refused, naming `path`, unless `opened` is no reparse point, a folder
/// when `is_folder` and a file otherwise, the user's, and, for a folder,
/// closed to others' writes.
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
