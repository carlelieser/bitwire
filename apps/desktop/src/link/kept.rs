//! The engine process this shell keeps as a connection opens (#443).

use std::io;
use std::process::ExitStatus;

use super::{Owned, Started};

/// Windows has no signals, so every end there is an exit code, a crash's
/// included.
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

pub trait Process: Owned {
    fn id(&self) -> u32;
    fn wait(&mut self) -> io::Result<Exit>;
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

/// `started` is none when the connection found an engine already running,
/// which stays `kept` while it runs. Whatever is not kept is collected once it
/// ends ([`Process::reap`]), never ended.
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
