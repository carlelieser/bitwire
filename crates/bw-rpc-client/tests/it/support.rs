//! Files as the engine leaves them in its data folder.
#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// Writes `text` to `path` as the engine writes its files, private to this
/// user, as a client reads none other (A-167). A file that exists keeps
/// its mode.
pub fn write_private(path: &Path, text: &str) {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .expect("open the file");
    file.write_all(text.as_bytes()).expect("write the file");
}
