//! The folder of one data folder's crash reports, `<data_dir>/crashes`:
//! one file per report, `<time>-<pid>-<counter>.json`, `<time>` in seconds
//! since 1970 (UTC), `<pid>` the writing process's id, and `<counter>` how
//! many names that process took before it. Each report gets a name nothing
//! in the folder has, so nothing is ever written over. A process writes
//! there only once it has checked the data folder itself and holds its
//! run's lock in the folder, and only through the folder's checked handle
//! (#489); until then its reports wait in memory. A run writes at most
//! [`NOT_FATAL_PER_RUN`] reports not known to be fatal, and the newest
//! [`KEPT`] of every run are kept, and a running one's beyond them while it
//! runs: pruned as each process holds its lock, after each write, and at a
//! clean exit.

use std::io;
use std::path::{Path, PathBuf};

use bw_core::time::Timestamp;
use bw_private::CheckedFolder;

use crate::Report;

mod lock;
mod run;
mod saved;
mod write;

pub use run::NOT_FATAL_PER_RUN;
pub use saved::Saved;

use lock::RunLock;
use run::{Held, Hold, Kept, Run, Waiting, WritingHere};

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
    data_dir: PathBuf,
    folder: PathBuf,
}

impl Reports {
    /// The reports of `data_dir`.
    pub fn in_data_dir(data_dir: &Path) -> Self {
        Self {
            data_dir: data_dir.to_owned(),
            folder: data_dir.join(FOLDER),
        }
    }

    /// Checks the data folder as the engine's start does, with nothing
    /// made or repaired (ARCHITECTURE §9.1), and goes on only when the
    /// engine's start would keep it as it is: in one it would still repair,
    /// or refuses, nothing is made (#553). It then holds this run's lock in
    /// the folder, `run-<pid>-<start>.lock`, for as long as the process
    /// runs, making the folder the owner's alone when it is missing. The
    /// reports kept before are written then, and the folder is pruned as
    /// after a write: the reports of runs that are over and older than the
    /// newest [`KEPT`] go, and so do their locks. A process writes a report
    /// only into a folder it holds its lock in; until it does,
    /// [`Self::keep`] keeps it waiting. Held already, it is held still.
    pub fn hold_run(&self, start: Timestamp) -> io::Result<()> {
        let Some(_here) = WritingHere::enter() else {
            return Err(io::Error::other("a report is being written on this thread"));
        };
        let mut run = Run::now();
        if run.held(&self.folder).is_some() {
            return Ok(());
        }
        let crashes = CheckedFolder::open(&self.data_dir)?.folder(FOLDER)?;
        let waiting = run.waiting(&self.folder).and_then(Waiting::since);
        let lock = RunLock::new(
            std::process::id(),
            waiting.map_or(start, |since| since.min(start)),
        );
        let file = lock::hold(&crashes, &lock)?;
        run.held
            .push(Held::new(self.folder.clone(), Hold { crashes, lock, file }));
        self.write_waiting(&mut run);
        Ok(())
    }

    /// Writes the reports that waited for the folder this run now holds,
    /// then prunes it whatever the setting: the runs that are over may have
    /// left more than their share, and this one may write none.
    fn write_waiting(&self, run: &mut Run) {
        let waiting = run.take_waiting(&self.folder);
        let Run { next, held, .. } = run;
        let Some(held) = held.iter_mut().find(|held| held.folder == self.folder) else {
            return;
        };
        if let Some(waiting) = waiting {
            for kept in &waiting.reports {
                drop(write::keep(held, next, kept));
            }
            held.not_written += waiting.not_written;
        }
        drop(write::remove_oldest(&held.crashes, Some(held)));
    }

    /// The reports saved, the newest second first and, within a second, by
    /// the process that wrote them and then in the order it wrote them, so
    /// a run's first crash comes before the panics that followed it; none
    /// when the folder does not exist. Read through the checked data
    /// folder (#553): a name that is not the user's own file, a link
    /// included, is passed over.
    pub fn list(&self) -> io::Result<Vec<Saved>> {
        let Some(crashes) = self.saved_folder()? else {
            return Ok(Vec::new());
        };
        let mut saved = Vec::new();
        for name in crashes.names()? {
            let Some(report) = Saved::named(&name) else {
                continue;
            };
            if is_own_report(&crashes, &name)? {
                saved.push(report);
            }
        }
        saved.sort_by(Saved::is_listed_before);
        Ok(saved)
    }

    /// A saved report's text, exactly as it was written, read through the
    /// checked data folder; refused when it is not the user's own file.
    pub fn text(&self, saved: &Saved) -> io::Result<String> {
        let path = self.folder.join(saved.name());
        let missing = || {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} is not there", path.display()),
            )
        };
        let bytes = self.saved_folder()?.ok_or_else(missing)?.read(saved.name())?;
        String::from_utf8(bytes).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} is not text", path.display()),
            )
        })
    }

    /// The folder of reports, reached through the data folder once it
    /// passes the check; none when either is missing.
    fn saved_folder(&self) -> io::Result<Option<CheckedFolder>> {
        let opened = CheckedFolder::open(&self.data_dir)
            .map_err(io::Error::from)
            .and_then(|data| data.open_folder(FOLDER));
        match opened {
            Ok(crashes) => Ok(Some(crashes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// This run's warning, as the diagnostics summary's warnings give it:
    /// `N more not written` when it left reports out past
    /// [`NOT_FATAL_PER_RUN`], written or still waiting; none when it left
    /// none out.
    pub fn warning(&self) -> Option<String> {
        let run = Run::now();
        let held = run.held(&self.folder).map(|held| held.not_written);
        let waiting = || run.waiting(&self.folder).map(|waiting| waiting.not_written);
        let not_written = held.or_else(waiting).unwrap_or(0);
        (not_written > 0).then(|| format!("{not_written} more not written"))
    }

    /// Writes `report` as one of `at` under a name nothing in the folder
    /// has, then removes the oldest beyond [`KEPT`], never a running
    /// process's. A report not known to be fatal is only counted once this
    /// run wrote [`NOT_FATAL_PER_RUN`] of them, and is left out when this
    /// run wrote one in that second already; a fatal one is written all
    /// the same (A-125). In a folder this process holds no lock in yet, the
    /// report waits in memory by the same rules, and is written once it
    /// does ([`Self::hold_run`]): an error says it is not written yet.
    /// Called by the panic hook: a panic raised on this thread while this
    /// runs writes no report, and does not wait for this one. After a
    /// clean exit nothing is kept.
    pub fn keep(&self, report: &Report, at: Timestamp) -> io::Result<()> {
        let Some(_here) = WritingHere::enter() else {
            return Err(io::Error::other("a report is being written on this thread"));
        };
        let kept = Kept {
            report: report.clone(),
            at: Timestamp(at.0.max(0)),
        };
        let mut run = Run::now();
        let Run { next, held, .. } = &mut *run;
        if let Some(held) = held.iter_mut().find(|held| held.folder == self.folder) {
            return write::keep(held, next, &kept);
        }
        if !run.is_over {
            run.wait(&self.folder, &kept);
        }
        Err(io::Error::other("this process holds no lock in the folder yet"))
    }
}

/// Whether the report `name` opens through `crashes` as the user's own
/// file: a link, a pipe or another user's file is not, nor is one removed
/// since the folder was read.
fn is_own_report(crashes: &CheckedFolder, name: &str) -> io::Result<bool> {
    match crashes.open_file(name) {
        Ok(_) => Ok(true),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// Ends this process's runs as it exits cleanly: gives back each folder's
/// run lock, then prunes the folder with this run's reports as a finished
/// run's, so once every process has quit, its newest [`KEPT`] are what is
/// left. The reports still waiting are dropped. A panic after this writes
/// no report.
pub fn end_runs() {
    let Some(_here) = WritingHere::enter() else {
        return;
    };
    let mut run = Run::now();
    run.is_over = true;
    run.waiting.clear();
    for held in run.held.drain(..) {
        let crashes = held.release();
        drop(write::remove_oldest(&crashes, None));
    }
}

#[cfg(test)]
mod tests {
    use bw_core::time::Timestamp;

    use super::{Reports, WritingHere};
    use crate::{Process, Report};

    #[test]
    fn a_report_kept_while_its_thread_writes_one_is_refused_not_waited_for() {
        let dir = owner_only_dir();
        let reports = Reports::in_data_dir(dir.path());
        reports.hold_run(Timestamp(0)).expect("the run's lock");
        let _here = WritingHere::enter().expect("no report being written");

        let kept = reports.keep(&Report::of_process(Process::Engine), Timestamp(1));

        assert!(kept.is_err());
        assert_eq!(reports.list().expect("list"), []);
    }

    /// A data folder as the engine's start leaves it, owner-only (#553).
    fn owner_only_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        #[cfg(unix)]
        std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .expect("owner-only");
        dir
    }
}
