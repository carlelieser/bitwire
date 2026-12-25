#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// Private to this user, as a client reads no other; an existing file keeps its mode.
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
