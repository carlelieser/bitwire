//! Crash reports written on this machine (FEATURES F-7.3, ARCHITECTURE
//! §12.2). The engine, the desktop shell, and the CLI each install the
//! panic hook here; while their switch is on, a panic writes one report of
//! fixed fields to `<data_dir>/crashes/`, and nothing is ever sent.

mod folder;
mod report;
mod system;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use bw_core::time::Timestamp;

pub use folder::{KEPT, Reports, Saved};
pub use report::{Channel, Frame, Location, Process, Report};

/// The wall clock a report's time is read from.
pub type Wall = Arc<dyn Fn() -> Timestamp + Send + Sync>;

/// Whether a panic writes a report: on while `telemetry.crash_reports` is,
/// as the process last learned it, and off until then.
#[derive(Clone, Debug, Default)]
pub struct Switch(Arc<AtomicBool>);

impl Switch {
    pub fn set(&self, is_on: bool) {
        self.0.store(is_on, Ordering::SeqCst);
    }

    pub fn is_on(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Installs this process's panic hook: while the switch it returns is on,
/// each panic writes its report to `reports`. The hook it replaces runs
/// after it, so the panic is still written to stderr as before.
pub fn install(reports: Reports, process: Process) -> Switch {
    let switch = Switch::default();
    let is_kept = switch.clone();
    let blank = Report::of_process(process);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if is_kept.is_on() {
            // A report that cannot be written is lost: nobody can be told
            // while the process panics, and the panic itself is still
            // written below.
            let _ = reports.keep(&blank.of_panic(info));
        }
        previous(info);
    }));
    switch
}

/// The system's wall clock, for a process that has no clock of its own;
/// before 1970 reads as 1970.
pub fn system_wall() -> Timestamp {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    Timestamp(i64::try_from(since_epoch.as_secs()).unwrap_or(i64::MAX))
}
