//! Whether this process runs elevated, as administrator.
#![allow(
    unsafe_code,
    reason = "reading the process token has no safe wrapper in windows-sys"
)]

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub fn is_elevated() -> Result<bool, String> {
    let failed = || {
        format!(
            "Bitwire can't tell whether it runs as administrator: {}.",
            std::io::Error::last_os_error()
        )
    };
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the current process's pseudo handle needs no closing; `token` receives a handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(failed());
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut written = 0u32;
    let size = u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or(u32::MAX);
    // SAFETY: `elevation` is a TOKEN_ELEVATION of `size` bytes, which TokenElevation fills.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            size,
            &raw mut written,
        )
    };
    let answer = if read == 0 {
        Err(failed())
    } else {
        Ok(elevation.TokenIsElevated != 0)
    };
    // SAFETY: `token` was opened above and is closed once.
    unsafe { CloseHandle(token) };
    answer
}
