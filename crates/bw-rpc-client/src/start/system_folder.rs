//! The folder an engine started on Windows works in (#519): the system's
//! own Windows folder, as `GetSystemWindowsDirectoryW` gives it, which no
//! user can change, never the temporary folder, which `TMP` or `TEMP`
//! names and anyone may point anywhere. The engine is given only absolute
//! folders, so where it works changes nothing it reads.

use std::io;

/// The UTF-16 characters a first read is given room for.
const ROOM: usize = 260;

/// The folder `read` writes, NUL-ended for `CreateProcessW`. `read` is
/// `GetSystemWindowsDirectoryW` over a buffer: it gives the characters it
/// wrote, without the NUL; or, when the buffer is too small, the room it
/// needs, with the NUL; or 0 when it failed. One more read is made with
/// the room asked for; a second shortfall is refused.
pub(crate) fn system_folder(mut read: impl FnMut(&mut [u16]) -> u32) -> io::Result<Vec<u16>> {
    let mut buffer = vec![0; ROOM];
    for _ in 0..2 {
        let written = usize::try_from(read(&mut buffer)).map_err(io::Error::other)?;
        if written == 0 {
            return Err(io::Error::last_os_error());
        }
        if written < buffer.len() {
            buffer.truncate(written);
            buffer.push(0);
            return Ok(buffer);
        }
        buffer.resize(written, 0);
    }
    Err(io::Error::other("the Windows folder's path kept growing"))
}

/// The system's Windows folder, NUL-ended.
#[cfg(windows)]
#[allow(unsafe_code, reason = "GetSystemWindowsDirectoryW has no safe wrapper")]
pub(crate) fn windows_folder() -> io::Result<Vec<u16>> {
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;

    system_folder(|buffer| {
        let room = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        // SAFETY: the buffer is writable for the `room` characters given.
        unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), room) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read that writes `folder` where it fits, as the system call does.
    fn writing(folder: &str) -> impl FnMut(&mut [u16]) -> u32 {
        let folder: Vec<u16> = folder.encode_utf16().collect();
        move |buffer: &mut [u16]| {
            if buffer.len() <= folder.len() {
                return u32::try_from(folder.len() + 1).expect("a short path");
            }
            buffer[..folder.len()].copy_from_slice(&folder);
            buffer[folder.len()] = 0;
            u32::try_from(folder.len()).expect("a short path")
        }
    }

    fn nul_ended(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    #[test]
    fn the_windows_folder_is_given_nul_ended() {
        let folder = system_folder(writing(r"C:\Windows")).expect("the folder");

        assert_eq!(folder, nul_ended(r"C:\Windows"));
    }

    #[test]
    fn a_folder_longer_than_the_first_buffer_is_read_again_with_its_room() {
        let long = format!(r"D:\{}", "w".repeat(ROOM + 40));
        let mut reads = 0;
        let mut inner = writing(&long);

        let folder = system_folder(|buffer| {
            reads += 1;
            inner(buffer)
        })
        .expect("the folder");

        assert_eq!((folder, reads), (nul_ended(&long), 2));
    }

    #[test]
    fn a_failed_or_still_short_read_is_refused() {
        assert!(system_folder(|_| 0).is_err());
        assert!(system_folder(|buffer| u32::try_from(buffer.len() + 1).expect("small")).is_err());
    }
}
