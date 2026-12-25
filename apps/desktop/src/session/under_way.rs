//! Which restart is under way, so a Restart engine press starts no second
//! one; an automatic restart is joined and the press resets the failure
//! count for it (ARCHITECTURE §10.1, #652).

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::current::Current;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pressed {
    Own,
    /// An automatic restart began while it waited.
    Joined,
}

#[derive(Default)]
struct Under {
    is_automatic: bool,
    person: Option<Pressed>,
}

#[derive(Default)]
pub(super) struct Restarts(Mutex<Under>);

pub(super) enum Press<'a> {
    Restart(Turn<'a>),
    Join,
}

pub(super) struct Turn<'a>(&'a Restarts);

pub(super) struct Automatic<'a>(&'a Restarts);

impl Restarts {
    fn under(&self) -> MutexGuard<'_, Under> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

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
