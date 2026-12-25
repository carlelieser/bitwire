//! The engine process this shell keeps as a connection opens (#443).

use std::io;
use std::process::ExitStatus;

use super::{Owned, Started};

/// How a process ended, as the system tells it: its exit code, or on Unix
/// the number of the signal that ended it. Windows has no signals, so every
/// end there is an exit code, a crash's included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exit {
    pub code: Option<i32>,
    pub signal: Option<i32>,
}

impl From<ExitStatus> for Exit {
    fn from(status: ExitStatus) -> Self {
        Self {
            code: status.code(),
            signal: signal_of(status),
        }
    }
}

#[cfg(unix)]
fn signal_of(status: ExitStatus) -> Option<i32> {
    std::os::unix::process::ExitStatusExt::signal(&status)
}

#[cfg(not(unix))]
fn signal_of(_status: ExitStatus) -> Option<i32> {
    None
}

/// An engine process a start began, which the shell keeps past its session
/// and waits on once it ends.
pub trait Process: Owned {
    fn id(&self) -> u32;
    /// Waits until it has ended.
    fn wait(&mut self) -> io::Result<Exit>;
    /// Leaves it to end on its own, and collects its exit once it has.
    fn reap(self: Box<Self>);
}

impl Process for Started {
    fn id(&self) -> u32 {
        Self::id(self)
    }

    fn wait(&mut self) -> io::Result<Exit> {
        Self::wait(self).map(Exit::from)
    }

    fn reap(self: Box<Self>) {
        Self::reap(*self);
    }
}

/// What the shell keeps of the engine it started, `kept`, once a connection
/// opened and found `started`: none was started when the connection found
/// an engine already running, which is `kept` while it runs. Whatever is
/// not kept is collected once it ends ([`Process::reap`]), never ended.
pub fn kept(kept: Option<Box<dyn Process>>, started: Option<Box<dyn Process>>) -> Option<Box<dyn Process>> {
    let Some(mut previous) = kept else {
        return started;
    };
    let is_running = matches!(previous.has_ended(), Ok(false));
    if started.is_none() && is_running {
        return Some(previous);
    }
    previous.reap();
    started
}
