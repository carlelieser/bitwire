//! The folder a run owns: made fresh under the temporary folder, refused if
//! it exists, and removed on every path out of the run.

use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How many names are tried before giving up on a folder.
const ATTEMPTS: u32 = 16;

/// A folder only this user may open, removed when dropped. Its name is
/// short, because the engine's socket lives under it and a Unix socket's
/// path is limited to about 100 bytes.
#[derive(Debug)]
pub struct RunFolder {
    path: PathBuf,
}

impl RunFolder {
    /// A new folder under `parent`, mode 0700, under a name nothing else has.
    pub fn create(parent: &Path) -> io::Result<Self> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.subsec_nanos());
        let mut last = io::Error::new(io::ErrorKind::AlreadyExists, "no free name");
        for attempt in 0..ATTEMPTS {
            let name = nanos ^ std::process::id().rotate_left(16) ^ attempt.wrapping_mul(0x9E37_79B1);
            match Self::at(parent.join(format!("bw-{name:08x}"))) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last = error,
                made => return made,
            }
        }
        Err(last)
    }

    /// The folder `path`, mode 0700; refused if anything is there.
    pub fn at(path: PathBuf) -> io::Result<Self> {
        DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Removes the folder and reports a failure to; dropping it removes the
    /// folder too, and says nothing, for a run that is failing anyway.
    pub fn close(self) -> io::Result<()> {
        std::fs::remove_dir_all(&self.path)
    }
}

impl Drop for RunFolder {
    fn drop(&mut self) {
        // The run is ending on another error; a folder left behind is the
        // lesser one, and `close` reports the same failure on the good path.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// NFR-P9 counts what the engine writes to storage; a memory-backed folder
/// writes none, so the figure would be zero.
pub fn refuse_for_p9(filesystem: &str) -> Result<(), String> {
    if matches!(filesystem, "tmpfs" | "ramfs") {
        return Err(format!(
            "the run folder is on {filesystem}, which is memory and writes nothing to storage; \
             set TMPDIR to a folder on a disk and run p9 again"
        ));
    }
    Ok(())
}
