//! A panic is known to be fatal only on a path nothing catches, marked with
//! [`fatal_here`]. Elsewhere the process may still end, so `false` never
//! means the panic was recovered from.

use std::cell::Cell;
use std::marker::PhantomData;
use std::panic::UnwindSafe;

thread_local! {
    static IS_FATAL_PATH: Cell<bool> = const { Cell::new(false) };
}

/// The mark is per thread, so its drop restores only this thread's.
#[must_use = "the mark lasts only while the value is kept"]
pub struct Fatal {
    was_fatal: bool,
    _on_this_thread: PhantomData<*const ()>,
}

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

/// A panic caught here is reported as not known to be fatal.
pub fn caught<R>(body: impl FnOnce() -> R + UnwindSafe) -> std::thread::Result<R> {
    let was_fatal = IS_FATAL_PATH.replace(false);
    let ran = std::panic::catch_unwind(body);
    IS_FATAL_PATH.set(was_fatal);
    ran
}

/// Not known to be fatal while the thread is being torn down.
pub(crate) fn is_fatal() -> bool {
    IS_FATAL_PATH.try_with(Cell::get).unwrap_or(false)
}
