//! The folder of one data folder's crash reports, `<data_dir>/crashes`:
//! one file per report, `<time>-<process>.json`, `<time>` in seconds
//! since 1970, the newest [`KEPT`] kept.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use bw_core::time::Timestamp;

use crate::{Process, Report, Wall};

/// The most reports a folder keeps; the oldest goes first.
pub const KEPT: usize = 10;

const FOLDER: &str = "crashes";
const EXTENSION: &str = ".json";

/// The crash reports of one data folder.
#[derive(Clone)]
pub struct Reports {
    folder: PathBuf,
    wall: Wall,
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
    /// The reports of `data_dir`, timed by `wall`.
    pub fn in_data_dir(data_dir: &Path, wall: Wall) -> Self {
        Self {
            folder: data_dir.join(FOLDER),
            wall,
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

    /// Writes `report` as now's, then removes the oldest beyond [`KEPT`].
    /// Of two reports of one process in one second, the first is kept.
    pub(crate) fn keep(&self, report: &Report) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let saved = Saved::new((self.wall)(), report.process);
        let path = self.folder.join(&saved.name);
        if path.try_exists()? {
            return Ok(());
        }
        let text = serde_json::to_vec_pretty(report).map_err(io::Error::other)?;
        let partial = self.folder.join(format!("{}.partial", saved.name));
        fs::write(&partial, text)?;
        fs::rename(&partial, &path)?;
        self.remove_oldest()
    }

    fn remove_oldest(&self) -> io::Result<()> {
        for old in self.list()?.iter().skip(KEPT) {
            fs::remove_file(self.folder.join(&old.name))?;
        }
        Ok(())
    }
}
