//! Reading a token file only when no one else could have read or written it.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// The trimmed text of `path`, which on Unix must be mode 0600 and owned by
/// this user. The checks are made on the file opened, so the file read is
/// the one checked.
pub fn read_owner_only(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    if !is_owner_only(&file)? {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{name} is not owner-only"),
        ));
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(text.trim().to_owned())
}

#[cfg(unix)]
fn is_owner_only(file: &File) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;

    let metadata = file.metadata()?;
    let is_mine = metadata.uid() == rustix::process::getuid().as_raw();
    Ok(is_mine && metadata.mode() & 0o7777 == 0o600)
}

/// Not checked on Windows, where the file takes the data folder's access list.
#[cfg(not(unix))]
fn is_owner_only(_: &File) -> io::Result<bool> {
    Ok(true)
}
