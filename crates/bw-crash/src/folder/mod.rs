//! The folder of one data folder's crash reports, `<data_dir>/crashes`:
//! one file per report, `<time>-<pid>-<counter>.json`, `<time>` in seconds
//! since 1970 (UTC), `<pid>` the writing process's id, and `<counter>` how
//! many names that process took before it. Each report gets a name no file
//! of the folder holds, so nothing is ever written over. Each writing
//! process holds its run's lock there; a run writes at most
//! [`NOT_FATAL_PER_RUN`] reports not known to be fatal, and the newest
//! [`KEPT`] of every run are kept, and a running one's beyond them while it
//! runs: pruned as each process starts, after each write, and at a clean
//! exit.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bw_core::time::Timestamp;

use crate::Report;

mod lock;
mod run;
mod saved;

pub use run::NOT_FATAL_PER_RUN;
pub use saved::Saved;

use lock::RunLock;
use run::{Held, Run, WritingHere};
use saved::PARTIAL;

/// The newest reports a folder keeps, whatever their run; a running
/// process's stay beyond them, and the oldest of the others go.
pub const KEPT: usize = 10;

/// The names a report tries, each one another file's already, finished or
/// half written, before it is given up.
const NAMES_TRIED: u32 = 16;

const FOLDER: &str = "crashes";

/// The crash reports of one data folder.
#[derive(Clone, Debug)]
pub struct Reports {
    folder: PathBuf,
}

impl Reports {
    /// The reports of `data_dir`.
    pub fn in_data_dir(data_dir: &Path) -> Self {
        Self {
            folder: data_dir.join(FOLDER),
        }
    }

    /// Holds this run's lock in the folder, `run-<pid>-<start>.lock`, for
    /// as long as the process runs, making the folder as [`Self::keep`]
    /// does, then prunes it as after a write: the reports of runs that are
    /// over and older than the newest [`KEPT`] go, and so do their locks.
    /// A process writes
    /// a report only into a folder it holds its lock in: [`Self::keep`]
    /// refuses one anywhere else. Held already, it is held still.
    pub fn hold_run(&self, start: Timestamp) -> io::Result<()> {
        let Some(_here) = WritingHere::enter() else {
            return Err(io::Error::other("a report is being written on this thread"));
        };
        let mut run = Run::now();
        if run.held(&self.folder).is_some() {
            return Ok(());
        }
        private_folder(&self.folder)?;
        let lock = RunLock::new(std::process::id(), start);
        let file = lock::hold(&self.folder, &lock)?;
        run.held.push(Held::new(self.folder.clone(), lock, file));
        // Whatever the setting: the runs that are over may have left more
        // than their share, and this one may write none.
        drop(self.remove_oldest(run.held.last()));
        Ok(())
    }

    /// The reports saved, the newest second first and, within a second, by
    /// the process that wrote them and then in the order it wrote them, so
    /// a run's first crash comes before the panics that followed it; none
    /// when the folder does not exist.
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

    /// This run's warning, as the diagnostics summary's warnings give it:
    /// `N more not written` when it left reports out past
    /// [`NOT_FATAL_PER_RUN`]; none when it left none out.
    pub fn warning(&self) -> Option<String> {
        let run = Run::now();
        let not_written = run.held(&self.folder).map_or(0, |held| held.not_written);
        (not_written > 0).then(|| format!("{not_written} more not written"))
    }

    /// Writes `report` as one of `at` under a name no file holds, then
    /// removes the oldest beyond [`KEPT`], never a running process's. A
    /// report not known to be fatal is only counted once this run wrote
    /// [`NOT_FATAL_PER_RUN`] of them, and is left out when this run wrote
    /// one in that second already; a fatal one is written all the same
    /// (A-125). Refused in a folder this process holds no lock in. Called
    /// by the panic hook: a panic raised on this thread while this runs
    /// writes no report, and does not wait for this one.
    pub fn keep(&self, report: &Report, at: Timestamp) -> io::Result<()> {
        let Some(_here) = WritingHere::enter() else {
            return Err(io::Error::other("a report is being written on this thread"));
        };
        let mut run = Run::now();
        let Run { next, held } = &mut *run;
        let Some(held) = held.iter_mut().find(|held| held.folder == self.folder) else {
            return Err(io::Error::other("this process holds no lock in the folder"));
        };
        private_folder(&self.folder)?;
        let at = Timestamp(at.0.max(0));
        if !report.fatal && (held.count_if_capped() || held.wrote_at(at)) {
            return Ok(());
        }
        let text = serde_json::to_vec_pretty(report).map_err(io::Error::other)?;
        let saved = self.write_new(next, at, &text)?;
        held.add(saved, report.fatal);
        self.remove_oldest(Some(held))
    }

    /// Writes `text` under this process's next name of `at` that no file
    /// holds, finished or half written: one left by an earlier run, or held
    /// open by another program, is passed over, never replaced. The name is
    /// this process's own, by its id, so no other writes it while this one
    /// runs, unless two running processes have one id, as two containers
    /// on one data volume can: the rename that ends the write replaces a
    /// file made between the check and it.
    fn write_new(&self, next: &mut u64, at: Timestamp, text: &[u8]) -> io::Result<Saved> {
        let mut refused = io::Error::new(io::ErrorKind::AlreadyExists, "every name tried is taken");
        for _ in 0..NAMES_TRIED {
            let saved = Saved::new(at, std::process::id(), *next);
            *next += 1;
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

    /// Removes the files older than the newest [`KEPT`] of every run,
    /// running or over, reports and half-written ones alike, but never one
    /// of a running process's: this run's, whatever the clock said when
    /// they were written, and those another process holds its run's lock
    /// for stay beyond them while that run lasts. The lock of a run that is
    /// over goes too. `ours` is this run, none once it is over.
    fn remove_oldest(&self, ours: Option<&Held>) -> io::Result<()> {
        let names = self.names()?;
        let own_lock = ours.map_or("", |held| held.lock.name());
        let running = lock::running(&self.folder, &names, own_lock);
        let mut every: Vec<Saved> = names.iter().filter_map(|name| Saved::of_file(name)).collect();
        every.sort_by(Saved::is_listed_before);
        let mut removed = Ok(());
        for old in every.iter().skip(KEPT) {
            let is_ours = ours.is_some_and(|held| held.wrote(old.name()));
            if !is_ours && !running.iter().any(|lock| lock.covers(old)) {
                removed = removed.and(gone(fs::remove_file(self.folder.join(old.name()))));
            }
        }
        removed
    }

    /// The names of the folder's files that are text.
    fn names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.folder)? {
            names.extend(entry?.file_name().into_string().ok());
        }
        Ok(names)
    }
}

/// Ends this process's runs as it exits cleanly: gives back each folder's
/// run lock, then prunes the folder with this run's reports as a finished
/// run's, so once every process has quit, its newest [`KEPT`] are what is
/// left. A panic after this writes no report.
pub fn end_runs() {
    let Some(_here) = WritingHere::enter() else {
        return;
    };
    let mut run = Run::now();
    for held in run.held.drain(..) {
        let reports = Reports {
            folder: held.folder.clone(),
        };
        held.release();
        drop(reports.remove_oldest(None));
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
        reports.hold_run(Timestamp(0)).expect("the run's lock");
        let _here = WritingHere::enter().expect("no report being written");

        let kept = reports.keep(&Report::of_process(Process::Engine), Timestamp(1));

        assert!(kept.is_err());
        assert_eq!(reports.list().expect("list"), []);
    }
}
