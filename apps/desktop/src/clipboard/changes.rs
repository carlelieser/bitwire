//! Selection changes as a system sends them, for a clipboard with no change
//! count of its own (Linux): each one moves the count, and its content waits
//! in a pipe until the monitor reads it, or the next change replaces it.

use std::io::{ErrorKind, Read};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::guard::{self, Copied, Skip};

/// The text formats asked for, in order.
const TEXT: [&str; 4] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING"];

/// The content of the latest change, not read yet.
#[derive(Debug)]
pub enum Pending<Pipe> {
    Waiting(Pipe),
    Skipped(Skip),
}

#[derive(Debug)]
struct State<Pipe> {
    count: u64,
    latest: Option<Pending<Pipe>>,
    failure: Option<String>,
}

#[derive(Debug)]
pub struct Changes<Pipe> {
    state: Mutex<State<Pipe>>,
}

impl<Pipe> Default for Changes<Pipe> {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                count: 0,
                latest: None,
                failure: None,
            }),
        }
    }
}

impl<Pipe> Changes<Pipe> {
    /// A new selection, with what it offers.
    pub fn record(&self, pending: Pending<Pipe>) {
        let mut state = self.state();
        state.count += 1;
        state.latest = Some(pending);
    }

    /// A new selection whose content is asked for only when it is read.
    pub fn moved(&self) {
        let mut state = self.state();
        state.count += 1;
        state.latest = None;
    }

    /// The system stopped sending changes.
    pub fn fail(&self, cause: String) {
        let mut state = self.state();
        state.latest = None;
        state.failure = Some(cause);
    }

    pub fn count(&self) -> Result<u64, String> {
        let state = self.state();
        state.failure.clone().map_or(Ok(state.count), Err)
    }

    /// The content of the latest change, which is then gone from here.
    pub fn take(&self) -> Option<Pending<Pipe>> {
        self.state().latest.take()
    }

    /// Nothing in it is left half changed.
    fn state(&self) -> MutexGuard<'_, State<Pipe>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a new selection offers, given its formats: its text is asked for
/// with `receive` only when it has some and is not marked private.
pub fn pending_of<Pipe>(formats: &[String], receive: impl FnOnce(&str) -> Option<Pipe>) -> Pending<Pipe> {
    if guard::is_private(formats.iter().map(String::as_str)) {
        return Pending::Skipped(Skip::Private);
    }
    let Some(mime) = TEXT
        .iter()
        .find(|mime| formats.iter().any(|format| format == *mime))
    else {
        return Pending::Skipped(Skip::NoText);
    };
    receive(mime).map_or(Pending::Skipped(Skip::NoText), Pending::Waiting)
}

/// Reads what `pipe` has so far into `read`, which carries over between
/// calls; `None` while the copying app is still writing. Stops reading once
/// the text is longer than the monitor takes.
pub fn drain(pipe: &mut impl Read, read: &mut Vec<u8>) -> std::io::Result<Option<Copied>> {
    let mut chunk = [0u8; 8192];
    loop {
        // One byte past the limit shows the text is too long.
        let room = (guard::MAX_BYTES + 1).saturating_sub(read.len()).min(chunk.len());
        match pipe.read(&mut chunk[..room]) {
            Ok(0) => return Ok(Some(guard::admit_utf8(std::mem::take(read)))),
            Ok(count) => read.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(None),
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
        if read.len() > guard::MAX_BYTES {
            read.clear();
            return Ok(Some(Copied::Skipped(Skip::TooLong)));
        }
    }
}
