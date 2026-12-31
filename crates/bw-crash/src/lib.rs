//! Crash reports written on this machine to `<data_dir>/crashes/`; nothing is ever sent.

mod fatal;
mod folder;
mod frames;
mod module;
mod report;
mod resolve;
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

pub type Wall = Arc<dyn Fn() -> Timestamp + Send + Sync>;

/// Off until the process learns `telemetry.crash_reports`.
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

/// Reports wait in memory until [`Reports::hold_run`] passes, so a fatal
/// crash before then loses them. The replaced hook still runs after this
/// one, so the panic still reaches stderr.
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

pub fn system_wall() -> Timestamp {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    Timestamp(i64::try_from(since_epoch.as_secs()).unwrap_or(i64::MAX))
}

struct Hook {
    switch: Switch,
    reports: Reports,
    wall: Wall,
    blank: Report,
    /// Read up front so a panic asks the system for none of them.
    places: Places,
    /// Never written anywhere: a panic caught in a loop writes one report,
    /// not ten that push out the ones kept.
    seen: Mutex<HashSet<Option<(String, u32, u32)>>>,
}

impl Hook {
    fn keep(&self, info: &PanicHookInfo<'_>) {
        if !self.switch.is_on() {
            return;
        }
        // Only a panic not known to be fatal is limited to once per place.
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

    /// Nothing in here panics, so the lock is never poisoned.
    fn is_first_from(&self, place: Option<&std::panic::Location<'_>>) -> bool {
        let place = place.map(|place| (place.file().to_owned(), place.line(), place.column()));
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(place)
    }
}
