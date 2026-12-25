//! Whether a panic is known to end the process (A-125): a report is fatal
//! when the panic is on a path that nothing catches, which the process's
//! own main path marks with [`fatal_here`]. A panic anywhere else is not
//! known to be fatal: a task's, which the async runtime catches, a
//! thread's, or one [`caught`] here; the process may still end after it,
//! so `false` never means it was recovered from.

use std::cell::Cell;
use std::marker::PhantomData;
use std::panic::UnwindSafe;

thread_local! {
    /// Whether this thread is now on a path a panic ends the process from.
    static IS_FATAL_PATH: Cell<bool> = const { Cell::new(false) };
}

/// Marks the current thread's path as one a panic ends the process from,
/// until the value is dropped: main's, before its runtime or event loop
/// runs. It stays on the thread that made it, so its drop restores that
/// thread's mark and no other's.
#[must_use = "the mark lasts only while the value is kept"]
pub struct Fatal {
    was_fatal: bool,
    _on_this_thread: PhantomData<*const ()>,
}

/// Marks this thread's path, from here until the value is dropped, as one
/// a panic ends the process from.
pub fn fatal_here() -> Fatal {
    Fatal {
        was_fatal: IS_FATAL_PATH.replace(true),
        _on_this_thread: PhantomData,
    }
}

impl Drop for Fatal {
    fn drop(&mut self) {
        IS_FATAL_PATH.set(self.was_fatal);
    }
}

/// Runs `body`, catching a panic in it: its report, if it writes one, is
/// one of a panic not known to be fatal.
pub fn caught<R>(body: impl FnOnce() -> R + UnwindSafe) -> std::thread::Result<R> {
    let was_fatal = IS_FATAL_PATH.replace(false);
    let ran = std::panic::catch_unwind(body);
    IS_FATAL_PATH.set(was_fatal);
    ran
}

/// Whether a panic on this thread now ends the process; while the thread
/// is being torn down, it is not known to.
pub(crate) fn is_fatal() -> bool {
    IS_FATAL_PATH.try_with(Cell::get).unwrap_or(false)
}
