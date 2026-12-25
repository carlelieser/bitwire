//! A session that ended by itself, and how the engine ended, taken from the
//! shell's own wait on its process, never from anything the engine said (#604).

use std::path::Path;

use bw_core::ports::ClockPort;
use bw_crash::Reports;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::change::{Change, StartFailed, announce};
use super::current::Ended;
use super::{Connection, Session};
use crate::link::{self, Exit, Failure, Process, Reason};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EndedBy {
    Exit {
        code: i32,
    },
    /// Named as the system names it, such as `SIGSEGV`.
    Signal {
        signal: String,
    },
    /// Not started by this shell, or no exit within [`link::EXIT_WITHIN`].
    Unknown,
}

impl EndedBy {
    pub fn of(exit: Exit) -> Self {
        if let Some(code) = exit.code {
            return Self::Exit { code };
        }
        exit.signal.map_or(Self::Unknown, |number| Self::Signal {
            signal: signal_name(number),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepsStopping {
    pub ended_by: EndedBy,
    pub has_crash_report: bool,
}

/// Called with the session's slot held, so no start is tried meanwhile.
pub(super) async fn ended<R: Runtime>(app: &AppHandle<R>, broken: Session) {
    let connection = app.state::<Connection>();
    let change = match connection.current.ended(connection.clock.now()) {
        Ended::Stopped => Change::Stopped,
        Ended::KeepsStopping => {
            let started = connection.engine.lock().await.take();
            let data_dir = connection.folders.as_ref().map(|folders| folders.data.as_path());
            let stops = last_stop(started, connection.clock.as_ref(), data_dir).await;
            Change::Failed(kept_stopping(connection.session.generation(), stops))
        }
    };
    announce(app, change);
    // Last: it ends the task following the session's events, which may be this one.
    drop(broken);
}

pub(super) async fn last_stop(
    started: Option<Box<dyn Process>>,
    clock: &dyn ClockPort,
    data_dir: Option<&Path>,
) -> KeepsStopping {
    let Some(started) = started else {
        return KeepsStopping {
            ended_by: EndedBy::Unknown,
            has_crash_report: false,
        };
    };
    let pid = started.id();
    let ended_by = exited(started, clock).await;
    KeepsStopping {
        ended_by,
        has_crash_report: data_dir.is_some_and(|data_dir| has_crash_report(data_dir, pid)),
    }
}

pub(super) fn kept_stopping(generation: u64, stops: KeepsStopping) -> StartFailed {
    StartFailed {
        failure: Failure {
            cause: String::new(),
            reason: Reason::EngineKeepsStopping,
        },
        generation,
        stops: Some(stops),
    }
}

/// The blocking wait goes on to collect the exit if it outlasts [`link::EXIT_WITHIN`].
async fn exited(mut started: Box<dyn Process>, clock: &dyn ClockPort) -> EndedBy {
    let waiting = tauri::async_runtime::spawn_blocking(move || started.wait());
    tokio::select! {
        biased;
        waited = waiting => match waited {
            Ok(Ok(exit)) => EndedBy::of(exit),
            Ok(Err(_)) | Err(_) => EndedBy::Unknown,
        },
        () = clock.sleep(link::EXIT_WITHIN) => EndedBy::Unknown,
    }
}

/// A folder that can't be read holds no report that can be sent.
fn has_crash_report(data_dir: &Path, pid: u32) -> bool {
    let saved = Reports::in_data_dir(data_dir).list();
    saved.is_ok_and(|saved| saved.iter().any(|report| report.pid == pid))
}

#[cfg(unix)]
fn signal_name(number: i32) -> String {
    let named = SIGNALS.iter().find(|&&(signal, _)| signal == number);
    named.map_or_else(|| number.to_string(), |&(_, name)| name.to_owned())
}

#[cfg(not(unix))]
fn signal_name(number: i32) -> String {
    number.to_string()
}

#[cfg(unix)]
const SIGNALS: [(libc::c_int, &str); 15] = [
    (libc::SIGHUP, "SIGHUP"),
    (libc::SIGINT, "SIGINT"),
    (libc::SIGQUIT, "SIGQUIT"),
    (libc::SIGILL, "SIGILL"),
    (libc::SIGTRAP, "SIGTRAP"),
    (libc::SIGABRT, "SIGABRT"),
    (libc::SIGBUS, "SIGBUS"),
    (libc::SIGFPE, "SIGFPE"),
    (libc::SIGKILL, "SIGKILL"),
    (libc::SIGUSR1, "SIGUSR1"),
    (libc::SIGSEGV, "SIGSEGV"),
    (libc::SIGUSR2, "SIGUSR2"),
    (libc::SIGPIPE, "SIGPIPE"),
    (libc::SIGALRM, "SIGALRM"),
    (libc::SIGTERM, "SIGTERM"),
];

#[cfg(test)]
mod tests;
