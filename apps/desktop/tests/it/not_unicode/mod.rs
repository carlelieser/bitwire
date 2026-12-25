//! Paths that aren't valid text cross the shell as the person's own or not
//! at all, never rewritten (#617): the pickers say so, and a start's
//! arguments stand for them without their text. What a start then opens and
//! tells is in `activation::open_with_not_unicode`.

mod arguments;
mod picked;

use std::ffi::OsString;

/// A full path, in the system's form, to a file `name` that isn't there.
pub(crate) fn absolute(name: &str) -> String {
    std::env::temp_dir().join(name).display().to_string()
}

/// A full path whose last name isn't valid text: on Unix a byte that is no
/// UTF-8, on Windows an unpaired surrogate. The Windows form was not run on
/// Windows.
#[cfg(unix)]
pub(crate) fn not_text() -> OsString {
    use std::os::unix::ffi::OsStringExt as _;

    OsString::from_vec(b"/tmp/film\xff.torrent".to_vec())
}

#[cfg(windows)]
pub(crate) fn not_text() -> OsString {
    use std::os::windows::ffi::OsStringExt as _;

    let mut wide: Vec<u16> = r"C:\Temp\film".encode_utf16().collect();
    wide.push(0xD800);
    wide.extend(".torrent".encode_utf16());
    OsString::from_wide(&wide)
}
