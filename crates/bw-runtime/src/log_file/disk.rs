//! Where the log files are kept: the logs folder, or a stand-in.

use std::fs::{DirBuilder, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::PathBuf;

/// The files of one logs folder, by name.
pub trait LogDisk: Send + Sync {
    /// The file's size; 0 when there is none.
    fn size(&self, file: &str) -> io::Result<u64>;

    /// Adds `bytes` at the file's end in one write, creating it.
    fn append(&self, file: &str, bytes: &[u8]) -> io::Result<()>;

    /// Moves `from` to `to`, replacing it; nothing when `from` is absent.
    fn rename(&self, from: &str, to: &str) -> io::Result<()>;
}

/// A disk shared with whoever else holds it, such as a test that reads
/// back what was written.
impl<T: LogDisk + ?Sized> LogDisk for std::sync::Arc<T> {
    fn size(&self, file: &str) -> io::Result<u64> {
        (**self).size(file)
    }

    fn append(&self, file: &str, bytes: &[u8]) -> io::Result<()> {
        (**self).append(file, bytes)
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        (**self).rename(from, to)
    }
}

/// The logs folder on the disk. It is made, owner-only, on the first
/// write; the folder it is in is not, so a missing data folder is never
/// made with other permissions than the engine's own.
#[derive(Clone, Debug)]
pub struct LogsFolder {
    folder: PathBuf,
}

impl LogsFolder {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    fn create(&self) -> io::Result<()> {
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&self.folder) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
            created => created,
        }
    }
}

impl LogDisk for LogsFolder {
    fn size(&self, file: &str) -> io::Result<u64> {
        match std::fs::metadata(self.folder.join(file)) {
            Ok(metadata) => Ok(metadata.len()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error),
        }
    }

    /// Opened for each line, in append mode, so a line lands whole at the
    /// end of whichever file holds the name now, whatever another process
    /// writing or rotating the same files did.
    fn append(&self, file: &str, bytes: &[u8]) -> io::Result<()> {
        self.create()?;
        let mut opened = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.folder.join(file))?;
        opened.write_all(bytes)
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        match std::fs::rename(self.folder.join(from), self.folder.join(to)) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            renamed => renamed,
        }
    }
}
