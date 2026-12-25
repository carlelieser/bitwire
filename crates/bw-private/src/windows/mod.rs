//! Windows: a security descriptor built from [`owner_only_entries`] is
//! given to `CreateDirectoryW` or `CreateFileW`, so the thing has its
//! access list from the moment it exists; a folder that was already there
//! is given the same list; each is read back. No rule lives here.
#![allow(
    unsafe_code,
    reason = "security descriptors, and making things with them, have no safe wrapper"
)]

pub(crate) mod checked;
pub(crate) mod file;
mod read;
mod sid;

use std::ffi::{OsStr, c_void};
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE,
};

pub use sid::{current_user_sid, process_user_sid};

use crate::{
    Found, Maker, Object, Owner, UserSid, is_owner_only_list, is_trusted_link_owner, lets_others_write_list,
    owner_only_entries, trusted_sids, verbatim,
};

/// The attributes a pipe is made with to be owner-only: `CreateNamedPipeW`'s
/// last argument, or tokio's `create_with_security_attributes_raw`.
pub fn pipe_security() -> io::Result<SecurityAttributes> {
    SecurityAttributes::owner_only(Object::Pipe)
}

/// An owner-only security descriptor, and the `SECURITY_ATTRIBUTES` that
/// point at it for the call that makes a thing. The handle made is not
/// inherited by child processes.
pub struct SecurityAttributes {
    attributes: SECURITY_ATTRIBUTES,
    descriptor: Local,
    user: UserSid,
    /// The descriptor's access list as the system writes it, to compare
    /// what is read back with.
    expected: String,
}

impl SecurityAttributes {
    fn owner_only(object: Object) -> io::Result<Self> {
        let user = current_user_sid()?;
        let descriptor = descriptor(&owner_only_entries(&user).sddl(object))?;
        let expected = read::dacl_text(descriptor.0)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).expect("a small struct"),
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        Ok(Self {
            attributes,
            descriptor,
            user,
            expected,
        })
    }

    /// Whose a thing owned by `owner` is.
    fn owner(&self, owner: Option<&UserSid>) -> Owner {
        match owner {
            Some(sid) if *sid == self.user => Owner::User,
            Some(_) => Owner::Other,
            None => Owner::Missing,
        }
    }

    /// The `SECURITY_ATTRIBUTES`, valid while `self` lives.
    pub fn as_mut_ptr(&mut self) -> *mut c_void {
        (&raw mut self.attributes).cast()
    }
}

pub(crate) struct Native;

impl Maker for Native {
    type Protection = SecurityAttributes;

    fn protection(&self, object: Object) -> io::Result<SecurityAttributes> {
        SecurityAttributes::owner_only(object)
    }

    fn make_dir(&self, path: &Path, protection: &SecurityAttributes) -> io::Result<()> {
        let path = verbatim_wide(path)?;
        // SAFETY: the path is NUL-terminated UTF-16, and the attributes and
        // the descriptor they point at live in `protection`; both outlive
        // the call, which only reads them.
        let is_made = unsafe { CreateDirectoryW(path.as_ptr(), &protection.attributes) } != 0;
        if is_made {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// The access list given as it was made is not narrowed.
    fn set_made(&self, _: &Path, _: &SecurityAttributes) -> io::Result<()> {
        Ok(())
    }

    /// As the system makes folders: with the access it inherits, which is
    /// not read back, as the folders above are not checked here.
    fn make_above(&self, path: &Path) -> io::Result<bool> {
        std::fs::create_dir(path).map(|()| true)
    }

    fn make_file(&self, path: &Path, protection: &SecurityAttributes) -> io::Result<File> {
        let path = verbatim_wide(path)?;
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        // SAFETY: as for `make_dir`; CREATE_NEW fails on anything already
        // at the path, and no template handle is passed.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_WRITE,
                share,
                &protection.attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: CreateFileW returned an open handle that nothing else owns.
        Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    fn folder(&self, path: &Path, protection: &SecurityAttributes) -> io::Result<Found> {
        let (owner, list) = read::folder(&verbatim_wide(path)?)?;
        let trusted = trusted_sids(protection.user.as_str(), &protection.expected);
        Ok(Found {
            owner: protection.owner(owner.as_ref()),
            is_private: is_owner_only_list(&list, &protection.expected),
            others_can_write: lets_others_write_list(&list, &trusted),
        })
    }

    /// No reparse point (std calls one a link), and owned by the user.
    fn is_own_made(&self, path: &Path) -> io::Result<bool> {
        if !std::fs::symlink_metadata(path)?.is_dir() {
            return Ok(false);
        }
        let owner = read::link_owner(&verbatim_wide(path)?)?;
        let user = current_user_sid()?;
        Ok(owner.is_some_and(|sid| sid == user))
    }

    fn link_owner(&self, path: &Path) -> io::Result<Option<Owner>> {
        // std calls a junction a link too (a name-surrogate reparse point).
        if !std::fs::symlink_metadata(path)?.file_type().is_symlink() {
            return Ok(None);
        }
        let owner = read::link_owner(&verbatim_wide(path)?)?;
        let user = current_user_sid()?;
        Ok(Some(match owner {
            Some(sid) if sid == user => Owner::User,
            Some(_) => Owner::Other,
            None => Owner::Missing,
        }))
    }

    fn is_trusted_link(&self, path: &Path) -> io::Result<bool> {
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if !metadata.file_type().is_symlink() => return Ok(true),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
            Err(error) => return Err(error),
        }
        let owner = read::link_owner(&verbatim_wide(path)?)?;
        let user = current_user_sid()?;
        Ok(owner.is_some_and(|sid| is_trusted_link_owner(sid.as_str(), user.as_str())))
    }

    /// The folders above are not checked on Windows (ARCHITECTURE §9.1).
    fn is_safe_from(&self, _: &Path) -> io::Result<bool> {
        Ok(true)
    }

    fn is_private_file(&self, file: &File, protection: &SecurityAttributes) -> io::Result<bool> {
        let (owner, list) = read::file(file)?;
        let is_own = protection.owner(owner.as_ref()) == Owner::User;
        Ok(is_own && is_owner_only_list(&list, &protection.expected))
    }

    fn repair(&self, path: &Path, protection: &SecurityAttributes) -> io::Result<()> {
        read::set_folder(&verbatim_wide(path)?, protection.descriptor.0)
    }

    /// The repair gives the whole access list: nothing is kept beside it.
    fn strip_extended(&self, _: &Path) -> io::Result<()> {
        Ok(())
    }
}

impl crate::config::SystemOwners for Native {
    fn is_system_owned(&self, path: &Path) -> io::Result<bool> {
        let (owner, _) = read::folder(&verbatim_wide(path)?)?;
        let user = current_user_sid()?;
        Ok(owner.is_some_and(|sid| is_trusted_link_owner(sid.as_str(), user.as_str())))
    }
}

/// Memory the system allocated for a result, freed with `LocalFree` once.
struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: the pointer came from a call documented to be freed with
        // LocalFree, and only this value frees it.
        unsafe { LocalFree(self.0) };
    }
}

fn descriptor(sddl: &str) -> io::Result<Local> {
    let text = wide(OsStr::new(sddl))?;
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the text is NUL-terminated UTF-16 that outlives the call; the
    // system writes one pointer to `descriptor`, and no size is asked for.
    let is_built = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    } != 0;
    if is_built {
        Ok(Local(descriptor))
    } else {
        Err(io::Error::last_os_error())
    }
}

/// `path` made absolute by the system's own rule, then prefixed for long
/// paths, as NUL-terminated UTF-16.
fn verbatim_wide(path: &Path) -> io::Result<Vec<u16>> {
    let absolute = std::path::absolute(path)?;
    let text = absolute
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path is not Unicode"))?;
    let prefixed = verbatim(text)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "the path has no drive or share"))?;
    wide(OsStr::new(&prefixed))
}

fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut wide: Vec<u16> = text.encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a path or text holds a NUL",
        ));
    }
    wide.push(0);
    Ok(wide)
}

/// The NUL-terminated UTF-16 at `text`.
///
/// # Safety
/// `text` points at a NUL-terminated string that lives past this call.
unsafe fn wide_text(text: *const u16) -> String {
    let mut length = 0;
    // SAFETY: the caller's promise: every unit up to the NUL is readable.
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: as above, for the `length` units before the NUL.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) })
}
