//! The autostart folder's files on disk.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use super::AutostartFiles;

/// The real files, through the standard library.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemFiles;

fn absent_as_none<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes `contents` to `part`, a file made new, and flushes it to the
/// disk. Whatever is at that name goes first, a part file left over or a
/// link planted there: removing never follows a link, and a new file is
/// never opened through one.
fn write_synced(part: &Path, contents: &str) -> io::Result<()> {
    absent_as_none(fs::remove_file(part))?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(part)?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()
}

impl AutostartFiles for SystemFiles {
    fn read(&self, file: &Path) -> io::Result<Option<String>> {
        absent_as_none(fs::read_to_string(file))
    }

    /// Written beside it under a hidden name a desktop does not read, synced,
    /// then renamed over it, so a desktop never reads half an entry.
    fn write(&self, file: &Path, contents: &str) -> io::Result<()> {
        let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
            return Err(io::Error::other("the entry's path names no file"));
        };
        fs::create_dir_all(folder)?;
        let part = folder.join(format!(".{}.part", name.to_string_lossy()));
        let written = write_synced(&part, contents).and_then(|()| fs::rename(&part, file));
        if written.is_err() {
            drop(fs::remove_file(&part));
        }
        written
    }

    fn remove(&self, file: &Path) -> io::Result<()> {
        absent_as_none(fs::remove_file(file)).map(drop)
    }
}
