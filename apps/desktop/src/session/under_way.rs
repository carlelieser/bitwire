//! Which restart of the engine is under way, so a Restart engine press
//! starts no second one (ARCHITECTURE §10.1, #652). The person's own
//! restart, from any window, makes a press meanwhile do nothing. The
//! shell's automatic restart, a window's reconnect that starts the engine,
//! is joined: the press sets the failure count to 0 for it, as the person
//! acted, so that start gets the full sequence.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::current::Current;

/// The person's restart, once pressed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pressed {
    /// It waits for the session or runs.
    Own,
    /// An automatic restart began while it waited, and it joins that one.
    Joined,
}

#[derive(Default)]
struct Under {
    is_automatic: bool,
    person: Option<Pressed>,
}

#[derive(Default)]
pub(super) struct Restarts(Mutex<Under>);

/// What a Restart engine press comes to.
pub(super) enum Press<'a> {
    /// The person's own restart, which this press begins.
    Restart(Turn<'a>),
    /// A restart is under way: the press hears the session it leaves.
    Join,
}

/// The person's restart under way, until it is dropped.
pub(super) struct Turn<'a>(&'a Restarts);

/// The shell's automatic restart under way, until it is dropped.
pub(super) struct Automatic<'a>(&'a Restarts);

impl Restarts {
    fn under(&self) -> MutexGuard<'_, Under> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A Restart engine press, whose count is `current`'s.
    pub(super) fn press<'a>(&'a self, current: &Current) -> Press<'a> {
        let mut under = self.under();
        if under.person.is_some() {
            return Press::Join;
        }
        if under.is_automatic {
            current.start_again();
            return Press::Join;
        }
        under.person = Some(Pressed::Own);
        Press::Restart(Turn(self))
    }

    /// A window's reconnect starts the engine. A press already waiting for
    /// the session joins this restart, and the count starts again for it.
    pub(super) fn automatic<'a>(&'a self, current: &Current) -> Automatic<'a> {
        let mut under = self.under();
        under.is_automatic = true;
        if under.person == Some(Pressed::Own) {
            current.start_again();
            under.person = Some(Pressed::Joined);
        }
        Automatic(self)
    }
}

impl Turn<'_> {
    /// Whether an automatic restart began while the press waited, which
    /// the press then joins instead of restarting again.
    pub(super) fn is_joined(&self) -> bool {
        self.0.under().person == Some(Pressed::Joined)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.under().person = None;
    }
}

impl Drop for Automatic<'_> {
    fn drop(&mut self) {
        self.0.under().is_automatic = false;
    }
}
