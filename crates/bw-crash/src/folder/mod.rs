//! The folder of one data folder's crash reports, `<data_dir>/crashes`:
//! one file per report, `<time>-<pid>-<counter>.json`, `<time>` in seconds
//! since 1970 (UTC), `<pid>` the writing process's id, and `<counter>` how
//! many names that process took before it. Each report gets a name no file
//! of the folder holds, so nothing is ever written over. The newest
//! [`KEPT`] are kept, and never one of the current run's.

use std::cell::Cell;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use bw_core::time::Timestamp;

use crate::Report;

mod saved;

use saved::PARTIAL;
pub use saved::Saved;

/// The most reports a folder keeps; the oldest goes first.
pub const KEPT: usize = 10;

/// The names a report tries, each one another file's already, finished or
/// half written, before it is given up.
const NAMES_TRIED: u32 = 16;

/// This run's reports, written one at a time, so no thread removes a
/// report another is writing.
static WRITING: Mutex<Run> = Mutex::new(Run {
    next: 0,
    written: Vec::new(),
});

thread_local! {
    /// Whether this thread is writing a report: a panic raised meanwhile
    /// writes none, rather than wait for the lock its own thread holds.
    static IS_WRITING_HERE: Cell<bool> = const { Cell::new(false) };
}

const FOLDER: &str = "crashes";

/// The crash reports of one data folder.
#[derive(Clone, Debug)]
pub struct Reports {
    folder: PathBuf,
}

/// What this process wrote.
struct Run {
    /// The counter of the next name this process takes.
    next: u64,
    /// This run's reports, by their folder.
    written: Vec<(PathBuf, Saved)>,
}

impl Run {
    fn wrote(&self, folder: &Path, name: &str) -> bool {
        self.written
            .iter()
            .any(|(into, saved)| into == folder && saved.name() == name)
    }

    fn wrote_at(&self, folder: &Path, time: Timestamp) -> bool {
        self.written
            .iter()
            .any(|(into, saved)| into == folder && saved.time == time)
    }
}

/// This thread's turn at writing a report: none while it writes one.
struct WritingHere;

impl WritingHere {
    fn enter() -> Option<Self> {
        (!IS_WRITING_HERE.replace(true)).then_some(Self)
    }
}

impl Drop for WritingHere {
    fn drop(&mut self) {
        IS_WRITING_HERE.set(false);
    }
}

impl Reports {
    /// The reports of `data_dir`.
    pub fn in_data_dir(data_dir: &Path) -> Self {
        Self {
            folder: data_dir.join(FOLDER),
        }
    }

    /// The reports saved, the newest second first and, within a second, in
    /// the order they were written, so a run's first crash comes before the
    /// panics that followed it; none when the folder does not exist.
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
        saved.sort_by(Saved::is_listed_before);
        Ok(saved)
    }

    /// A saved report's text, exactly as it was written.
    pub fn text(&self, saved: &Saved) -> io::Result<String> {
        fs::read_to_string(self.folder.join(saved.name()))
    }

    /// Writes `report` as one of `at` under a name no file holds, then
    /// removes the oldest beyond [`KEPT`], never one of this run's. A report
    /// not known to be fatal is left out when this run wrote one in that
    /// second already; a fatal one is written beside it (A-125). Called by
    /// the panic hook: a panic raised on this thread while this runs writes
    /// no report, and does not wait for this one.
    pub fn keep(&self, report: &Report, at: Timestamp) -> io::Result<()> {
        let Some(_here) = WritingHere::enter() else {
            return Err(io::Error::other("a report is being written on this thread"));
        };
        let mut run = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        private_folder(&self.folder)?;
        let at = Timestamp(at.0.max(0));
        if !report.fatal && run.wrote_at(&self.folder, at) {
            return Ok(());
        }
        let text = serde_json::to_vec_pretty(report).map_err(io::Error::other)?;
        let saved = self.write_new(&mut run, at, &text)?;
        run.written.push((self.folder.clone(), saved));
        self.remove_oldest(&run)
    }

    /// Writes `text` under this process's next name of `at` that no file
    /// holds, finished or half written: one left by an earlier run, or held
    /// open by another program, is passed over, never replaced. The name is
    /// this process's own, by its id, so no other writes it while this one
    /// runs, and the rename that ends the write replaces nothing.
    fn write_new(&self, run: &mut Run, at: Timestamp, text: &[u8]) -> io::Result<Saved> {
        let mut refused = io::Error::new(io::ErrorKind::AlreadyExists, "every name tried is taken");
        for _ in 0..NAMES_TRIED {
            let saved = Saved::new(at, std::process::id(), run.next);
            run.next += 1;
            let path = self.folder.join(saved.name());
            // A name the system cannot tell is free is taken.
            if path.try_exists().unwrap_or(true) {
                continue;
            }
            let partial = self.folder.join(format!("{}{PARTIAL}", saved.name()));
            let written = private_file(&partial).and_then(|file| {
                write_whole(file, text)
                    .and_then(|()| fs::rename(&partial, &path))
                    .inspect_err(|_| drop(fs::remove_file(&partial)))
            });
            match written {
                Ok(()) => return Ok(saved),
                Err(error) => refused = error,
            }
        }
        Err(refused)
    }

    /// Removes the oldest files beyond [`KEPT`], reports and half-written
    /// ones alike, never one of this run's reports: those stay whatever the
    /// clock said when they were written, and take their places first. A
    /// file another process is writing is among the newest.
    fn remove_oldest(&self, run: &Run) -> io::Result<()> {
        let mut others = Vec::new();
        let mut ours = 0;
        for entry in fs::read_dir(&self.folder)? {
            let name = entry?.file_name();
            let Some(saved) = name.to_str().and_then(Saved::of_file) else {
                continue;
            };
            if run.wrote(&self.folder, saved.name()) {
                ours += 1;
            } else {
                others.push(saved);
            }
        }
        others.sort_by(Saved::is_listed_before);
        let mut removed = Ok(());
        for old in others.iter().skip(KEPT.saturating_sub(ours)) {
            removed = removed.and(gone(fs::remove_file(self.folder.join(old.name()))));
        }
        removed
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

/// A new file the owner alone can read; an error when any file has its
/// name already.
fn private_file(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn write_whole(mut file: File, text: &[u8]) -> io::Result<()> {
    file.write_all(text)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use bw_core::time::Timestamp;

    use super::{Reports, WritingHere};
    use crate::{Process, Report};

    #[test]
    fn a_report_kept_while_its_thread_writes_one_is_refused_not_waited_for() {
        let dir = tempfile::tempdir().expect("temp dir");
        let reports = Reports::in_data_dir(dir.path());
        let _here = WritingHere::enter().expect("no report being written");

        let kept = reports.keep(&Report::of_process(Process::Engine), Timestamp(1));

        assert!(kept.is_err());
        assert_eq!(reports.list().expect("list"), []);
    }
}
