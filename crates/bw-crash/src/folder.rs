//! The folder of one data folder's crash reports, `<data_dir>/crashes`:
//! one file per report, `<time>-<process>.json`, `<time>` in seconds
//! since 1970, the newest [`KEPT`] kept.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use bw_core::time::Timestamp;

use crate::{Process, Report};

/// The most reports a folder keeps; the oldest goes first.
pub const KEPT: usize = 10;

/// One writer at a time in this process: of two reports of one second,
/// the one that came first is the one checked against, and no thread
/// removes a report another is still writing.
static WRITING: Mutex<()> = Mutex::new(());

const FOLDER: &str = "crashes";
const EXTENSION: &str = ".json";
/// A report being written, renamed to its name once it is whole.
const PARTIAL: &str = ".partial";

/// The crash reports of one data folder.
#[derive(Clone, Debug)]
pub struct Reports {
    folder: PathBuf,
}

/// A report in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub time: Timestamp,
    pub process: Process,
    name: String,
}

impl Saved {
    fn new(time: Timestamp, process: Process) -> Self {
        let seconds = time.0.max(0);
        Self {
            time: Timestamp(seconds),
            process,
            name: format!("{seconds}-{}{EXTENSION}", process.name()),
        }
    }

    /// The report a file of the folder is, by its name; none for any
    /// other file.
    fn named(name: &str) -> Option<Self> {
        let (time, process) = name.strip_suffix(EXTENSION)?.split_once('-')?;
        let is_digits = !time.is_empty() && time.bytes().all(|byte| byte.is_ascii_digit());
        let seconds = time.parse().ok().filter(|_| is_digits)?;
        Some(Self::new(Timestamp(seconds), Process::named(process)?))
    }

    /// The file's name, such as `1766590212-engine.json`.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Reports {
    /// The reports of `data_dir`.
    pub fn in_data_dir(data_dir: &Path) -> Self {
        Self {
            folder: data_dir.join(FOLDER),
        }
    }

    /// The reports saved, newest first; none when the folder does not exist.
    pub fn list(&self) -> io::Result<Vec<Saved>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut saved = Vec::new();
        for entry in entries {
            let name = entry?.file_name();
            saved.extend(name.to_str().and_then(Saved::named));
        }
        saved.sort_by(|newer, older| (older.time, &older.name).cmp(&(newer.time, &newer.name)));
        Ok(saved)
    }

    /// A saved report's text, exactly as it was written.
    pub fn text(&self, saved: &Saved) -> io::Result<String> {
        fs::read_to_string(self.folder.join(&saved.name))
    }

    /// Writes `report` as the one of `at`, then removes the oldest beyond
    /// [`KEPT`]. Of two reports of one process in one second, the first is
    /// kept, unless the second is fatal: a crash's report is never left
    /// out, and takes the second's name (A-125).
    pub fn keep(&self, report: &Report, at: Timestamp) -> io::Result<()> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        private_folder(&self.folder)?;
        let saved = Saved::new(at, report.process);
        let path = self.folder.join(&saved.name);
        if !report.fatal && path.try_exists()? {
            return Ok(());
        }
        let text = serde_json::to_vec_pretty(report).map_err(io::Error::other)?;
        let partial = self.folder.join(format!("{}{PARTIAL}", saved.name));
        // Another run of this process's kind is writing this second's.
        let Some(file) = private_file(&partial)? else {
            return Ok(());
        };
        if let Err(error) = write_whole(file, &text) {
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
        fs::rename(&partial, &path)?;
        self.remove_oldest()?;
        self.remove_left_over(&saved)
    }

    fn remove_oldest(&self) -> io::Result<()> {
        for old in self.list()?.iter().skip(KEPT) {
            gone(fs::remove_file(self.folder.join(&old.name)))?;
        }
        Ok(())
    }

    /// Removes what an earlier writer of the same process left half
    /// written, by a full disk or by its end; another process's is its own
    /// to finish. No thread of this process is writing one meanwhile: the
    /// caller holds [`WRITING`].
    fn remove_left_over(&self, newest: &Saved) -> io::Result<()> {
        for entry in fs::read_dir(&self.folder)? {
            let name = entry?.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let left = name.strip_suffix(PARTIAL).and_then(Saved::named);
            if left.is_some_and(|left| left.process == newest.process && left.time < newest.time) {
                gone(fs::remove_file(self.folder.join(name)))?;
            }
        }
        Ok(())
    }
}

/// A removal that found nothing to remove: another writer was first.
fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

/// Makes the reports' folder, the owner's alone like the data folder it is
/// in on unix, and on Windows with the data folder's access; one that is
/// there already is kept, and a data folder that is gone is not made again.
fn private_folder(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(folder) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        made => made,
    }
}

/// A new file the owner alone can read; none when it is there already.
fn private_file(path: &Path) -> io::Result<Option<File>> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    match options.open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(error) => Err(error),
    }
}

fn write_whole(mut file: File, text: &[u8]) -> io::Result<()> {
    file.write_all(text)?;
    file.sync_all()
}
