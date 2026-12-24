//! Windows: a security descriptor built from [`owner_only_entries`] is
//! given to `CreateDirectoryW` or `CreateFileW`, so the thing has its
//! access list from the moment it exists. No rule lives here.
#![allow(
    unsafe_code,
    reason = "security descriptors, and making things with them, have no safe wrapper"
)]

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

pub use sid::current_user_sid;

use crate::{Maker, Object, owner_only_entries};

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
    _descriptor: Local,
}

impl SecurityAttributes {
    fn owner_only(object: Object) -> io::Result<Self> {
        let user = current_user_sid()?;
        let descriptor = descriptor(&owner_only_entries(&user).sddl(object))?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).expect("a small struct"),
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        Ok(Self {
            attributes,
            _descriptor: descriptor,
        })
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
        let path = wide(path.as_os_str())?;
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

    fn make_file(&self, path: &Path, protection: &SecurityAttributes) -> io::Result<File> {
        let path = wide(path.as_os_str())?;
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

fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut wide: Vec<u16> = text.encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} holds a NUL", text.display()),
        ));
    }
    wide.push(0);
    Ok(wide)
}
