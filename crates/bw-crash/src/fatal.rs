//! Whether a panic ends the process (A-125): a report is fatal when the
//! panic is on a thread's path that nothing catches, which the process's
//! own main path marks with [`fatal_here`]. A panic anywhere else is one
//! the process survives: a task's, which the async runtime catches, or a
//! thread's whose end the process outlives, or one [`caught`] here.

use std::cell::Cell;
use std::panic::UnwindSafe;

thread_local! {
    /// Whether a panic on this thread, now, ends the process.
    static ENDS_THE_PROCESS: Cell<bool> = const { Cell::new(false) };
}

/// Marks the current thread's path as one a panic ends the process from,
/// until the value is dropped: main's, before its runtime or event loop
/// runs.
#[must_use = "the mark lasts only while the value is kept"]
pub struct Fatal {
    before: bool,
}

/// Marks this thread's path, from here until the value is dropped, as one
/// a panic ends the process from.
pub fn fatal_here() -> Fatal {
    Fatal {
        before: ENDS_THE_PROCESS.replace(true),
    }
}

impl Drop for Fatal {
    fn drop(&mut self) {
        ENDS_THE_PROCESS.set(self.before);
    }
}

/// Runs `body`, catching a panic in it: its report, if it writes one, is
/// one the process survives.
pub fn caught<R>(body: impl FnOnce() -> R + UnwindSafe) -> std::thread::Result<R> {
    let before = ENDS_THE_PROCESS.replace(false);
    let ran = std::panic::catch_unwind(body);
    ENDS_THE_PROCESS.set(before);
    ran
}

/// Whether a panic on this thread now ends the process; while the thread
/// is being torn down, it does not.
pub(crate) fn is_fatal() -> bool {
    ENDS_THE_PROCESS.try_with(Cell::get).unwrap_or(false)
}
