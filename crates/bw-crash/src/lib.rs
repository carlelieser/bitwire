//! Crash reports written on this machine (FEATURES F-7.3, ARCHITECTURE
//! §12.2). The engine, the desktop shell, and the CLI each install the
//! panic hook here; while their switch is on, a panic writes one report of
//! fixed fields to `<data_dir>/crashes/`, and nothing is ever sent.
//!
//! This crate depends on no engine crate: only std, serde, the crates that
//! read the stack and the system's version, and bw-core's plain types.

mod fatal;
mod folder;
mod frames;
mod module;
mod report;
mod system;

use std::collections::HashSet;
use std::panic::PanicHookInfo;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use bw_core::time::Timestamp;
use module::Places;

pub use fatal::{Fatal, caught, fatal_here};
pub use folder::{KEPT, NOT_FATAL_PER_RUN, Reports, Saved, end_runs};
pub use frames::{SymbolTurn, symbol_turn};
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
/// a panic writes its report to `reports`, timed by `wall`; a panic not
/// known to be fatal writes once for each place in the source it comes
/// from in this run, at most [`NOT_FATAL_PER_RUN`] in all, and a fatal one
/// unless its folder cannot be written. It holds this run's lock in that
/// folder from now on when the data folder passes this process's own check
/// ([`Reports::hold_run`]); until a later hold passes, reports wait in
/// memory, and a process that never holds the lock writes none, so a fatal
/// crash before then loses what waited. A process that exits cleanly calls
/// [`end_runs`] as it does. The hook it replaces runs after it, so the
/// panic is still written to stderr as before.
pub fn install(reports: Reports, process: Process, wall: Wall) -> Switch {
    let switch = Switch::default();
    // A folder the lock cannot be held in is one no report is written to.
    drop(reports.hold_run(wall()));
    let hook = Hook {
        switch: switch.clone(),
        reports,
        wall,
        blank: Report::of_process(process),
        places: Places::of_this_process(),
        seen: Mutex::default(),
    };
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        hook.keep(info);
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

/// What the panic hook keeps between panics.
struct Hook {
    switch: Switch,
    reports: Reports,
    wall: Wall,
    blank: Report,
    /// The folders whose modules a report names, read here so a panic
    /// asks the system for none of them.
    places: Places,
    /// The places panics came from in this run, never written anywhere:
    /// a panic caught in a loop writes one report, not ten that push out
    /// the ones kept.
    seen: Mutex<HashSet<Option<(String, u32, u32)>>>,
}

impl Hook {
    fn keep(&self, info: &PanicHookInfo<'_>) {
        if !self.switch.is_on() {
            return;
        }
        // A crash's report is left out by no limit (A-125): only a panic
        // not known to be fatal writes once per place.
        let fatal = fatal::is_fatal();
        if !fatal && !self.is_first_from(info.location()) {
            return;
        }
        // A report that cannot be written is lost: nobody can be told
        // while the process panics, and the panic itself is still written
        // by the hook that runs next.
        let report = self.blank.of_panic(info, fatal, &self.places);
        let _ = self.reports.keep(&report, (self.wall)());
    }

    /// Whether this run has had no panic from `place` before; nothing in
    /// here panics, so the lock is never poisoned by a panic it holds.
    fn is_first_from(&self, place: Option<&std::panic::Location<'_>>) -> bool {
        let place = place.map(|place| (place.file().to_owned(), place.line(), place.column()));
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(place)
    }
}
