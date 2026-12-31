//! Each report gets a name nothing in the folder has, so nothing is ever
//! written over. A process writes only once it has checked the data folder
//! and holds its run's lock there; until then its reports wait in memory.

use std::io;
use std::path::{Path, PathBuf};

use bw_core::time::Timestamp;
use bw_private::CheckedFolder;

use crate::Report;
use crate::resolve::resolve;

mod lock;
mod run;
mod saved;
mod write;

pub use run::NOT_FATAL_PER_RUN;
pub use saved::Saved;

use lock::RunLock;
use run::{Held, Hold, Kept, Run, Waiting, WritingHere};

/// A running process's reports stay beyond this; the oldest of the others go.
pub const KEPT: usize = 10;

const NAMES_TRIED: u32 = 16;

const FOLDER: &str = "crashes";

#[derive(Clone, Debug)]
pub struct Reports {
    data_dir: PathBuf,
    folder: PathBuf,
}

impl Reports {
    pub fn in_data_dir(data_dir: &Path) -> Self {
        Self {
            data_dir: data_dir.to_owned(),
            folder: data_dir.join(FOLDER),
        }
    }

    /// Goes on only when the engine's start would keep the data folder as it
    /// is: in one it would still repair, or refuses, nothing is made. Until
    /// this holds, [`Self::keep`] keeps reports waiting.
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
        // Before pruning can take a stale lock, mark the last report of
        // each run that left one: it ended without a clean exit.
        write::mark_unclean_runs(&crashes, lock.name());
        run.held
            .push(Held::new(self.folder.clone(), Hold { crashes, lock, file }));
        self.write_waiting(&mut run);
        Ok(())
    }

    /// Prunes whatever the setting: the runs that are over may have left
    /// more than their share, and this one may write none.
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

    /// Within a second, by process and then write order, so a run's first
    /// crash comes before the panics that followed it.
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

    /// Reads a report and, on Windows, resolves any frames that were
    /// left unresolved in the panic path. Resolution happens here,
    /// outside any panic, and only fills in a symbol name; a frame
    /// that cannot be resolved is left as written. The stored file
    /// is not changed, and the internal address and module path are
    /// stripped from the returned report.
    pub fn read(&self, saved: &Saved) -> io::Result<Report> {
        let text = self.text(saved)?;
        let mut report: Report = serde_json::from_str(&text).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} is not a report", self.folder.join(saved.name()).display()),
            )
        })?;
        resolve(&mut report);
        Ok(report)
    }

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

    pub fn warning(&self) -> Option<String> {
        let run = Run::now();
        let held = run.held(&self.folder).map(|held| held.not_written);
        let waiting = || run.waiting(&self.folder).map(|waiting| waiting.not_written);
        let not_written = held.or_else(waiting).unwrap_or(0);
        (not_written > 0).then(|| format!("{not_written} more not written"))
    }

    /// A fatal report is written past the cap. In a folder not held yet the
    /// report waits in memory, and an error says it is not written yet.
    /// Called by the panic hook: a panic raised on this thread while this
    /// runs writes no report, and does not wait for this one.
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

/// Prunes this run's reports as a finished run's, so once every process has
/// quit, its newest [`KEPT`] are what is left.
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

    fn owner_only_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        #[cfg(unix)]
        std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .expect("owner-only");
        dir
    }
}
