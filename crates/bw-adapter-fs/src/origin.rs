//! The OS origin marker (NFR-S6) on a finalized file. A failure to mark
//! is ignored: the file is complete, and marking is advisory.

use std::path::Path;

use bw_core::ports::OriginMark;

/// Marks `path` after it has been placed. Failure is ignored.
pub(crate) fn apply(path: &Path, origin: &OriginMark) {
    let _ = apply_inner(path, origin);
}

#[cfg(target_os = "macos")]
fn apply_inner(path: &Path, origin: &OriginMark) -> std::io::Result<()> {
    use rustix::fs::{XattrFlags, setxattr};
    let mut value = vec![1_u8];
    if let OriginMark::Url(url) = origin {
        let bytes = url.as_bytes();
        if bytes.len() > u16::MAX as usize {
            return Ok(());
        }
        value.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        value.extend_from_slice(bytes);
    }
    setxattr(path, "com.apple.quarantine", &value, XattrFlags::empty()).map_err(|error| error.into())
}

#[cfg(target_os = "windows")]
fn apply_inner(path: &Path, origin: &OriginMark) -> std::io::Result<()> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStrExt;
    let mut name = path.as_os_str().to_os_string();
    name.push(":Zone.Identifier");
    let mut file = std::fs::File::create(OsString::from(name))?;
    use std::io::Write;
    write!(file, "ZoneId=3\r\n")?;
    if let OriginMark::Url(url) = origin {
        write!(file, "[ZoneTransfer]\r\nHostUrl={url}\r\n")?;
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn apply_inner(_path: &Path, _origin: &OriginMark) -> std::io::Result<()> {
    Ok(())
}
