use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use super::ManifestFiles;

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemFiles;

fn absent_as_none<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whatever is at `part` goes first: removing never follows a link, and a
/// new file is never opened through one.
fn write_synced(part: &Path, contents: &str) -> io::Result<()> {
    absent_as_none(fs::remove_file(part))?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(part)?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()
}

impl ManifestFiles for SystemFiles {
    fn read(&self, file: &Path) -> io::Result<Option<String>> {
        absent_as_none(fs::read_to_string(file))
    }

    /// Written beside it under a hidden name a browser does not read,
    /// synced, then renamed over it.
    fn write(&self, file: &Path, contents: &str) -> io::Result<()> {
        let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
            return Err(io::Error::other("the manifest's path names no file"));
        };
        fs::create_dir_all(folder)?;
        let part = folder.join(format!(".{}.part", name.to_string_lossy()));
        let written = write_synced(&part, contents).and_then(|()| fs::rename(&part, file));
        if written.is_err() {
            drop(fs::remove_file(&part));
        }
        written
    }
}
