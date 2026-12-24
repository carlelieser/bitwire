//! The module a frame is in, for a frame whose symbol is not read: its
//! file name alone, such as `bitwired.exe` or `ntdll.dll`, never the
//! folder it was loaded from.

use std::ffi::c_void;

/// The longest module name a report holds.
const MAX_LEN: usize = 64;

/// The file name of the module loaded at `base`; none where the system
/// does not say it, or the name is not plain.
pub(crate) fn file_name(base: *mut c_void) -> Option<String> {
    name_of(&path_of(base)?)
}

/// The last name of `path`, kept only when it is plain: ASCII letters,
/// digits, dots, dashes and underscores, at most [`MAX_LEN`] of them.
pub(crate) fn name_of(path: &str) -> Option<String> {
    let name = path.rsplit(['\\', '/']).next()?;
    let is_allowed = |character: char| character.is_ascii_alphanumeric() || "._-".contains(character);
    let is_plain = !name.is_empty() && name.len() <= MAX_LEN && name.chars().all(is_allowed);
    is_plain.then(|| name.to_owned())
}

/// The path the system loaded the module at `base` from.
#[cfg(windows)]
fn path_of(base: *mut c_void) -> Option<String> {
    let mut path = [0_u16; 1024];
    let length = usize::try_from(module_file_name(base, &mut path)).ok()?;
    // Nothing read, or a path cut short to the buffer, whose last name
    // would not be the module's.
    if length == 0 || length >= path.len() {
        return None;
    }
    String::from_utf16(&path[..length]).ok()
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "GetModuleFileNameW has no safe wrapper")]
fn module_file_name(base: *mut c_void, path: &mut [u16; 1024]) -> u32 {
    let size = u32::try_from(path.len()).unwrap_or(u32::MAX);
    // SAFETY: `base` is a module's base address as the stack walk read it,
    // which is its handle; the call writes at most `size` units into
    // `path`, which holds that many, and reads nothing else of ours.
    unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(base, path.as_mut_ptr(), size) }
}

/// Only Windows says a frame's module without reading its symbols.
#[cfg(not(windows))]
fn path_of(_base: *mut c_void) -> Option<String> {
    None
}
