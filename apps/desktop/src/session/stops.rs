//! A session that ended by itself, and Start failed once the engine keeps
//! stopping: three failures in a row whose last is such a session ending
//! soon after it connected. That Start failed tells how the engine ended,
//! from the shell's own wait on the process it started, and whether a crash
//! report was saved for it, never anything the engine said (#604).

use std::path::Path;
use std::process::ExitStatus;

use bw_core::ports::ClockPort;
use bw_crash::Reports;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::change::{Change, StartFailed, announce};
use super::current::Ended;
use super::{Connection, Session};
use crate::link::{self, Failure, Reason, Started};

/// How the engine process ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EndedBy {
    Exit {
        code: i32,
    },
    /// `signal` as the system names it, such as `SIGSEGV`.
    Signal {
        signal: String,
    },
    /// The shell did not start that engine, so it can't wait on it; or it
    /// did not exit within [`link::EXIT_WITHIN`].
    Unknown,
}

impl EndedBy {
    pub fn of(status: ExitStatus) -> Self {
        if let Some(code) = status.code() {
            return Self::Exit { code };
        }
        signal_name(status).map_or(Self::Unknown, |signal| Self::Signal { signal })
    }
}

/// What Start failed tells of the engine that keeps stopping.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepsStopping {
    pub ended_by: EndedBy,
    /// Whether a crash report was saved for the engine's last run.
    pub has_crash_report: bool,
}

/// Ends the session `broken`, which ended by itself: every window is told
/// it stopped, or Start failed once the engine keeps stopping. Called with
/// the session's slot held, so no start is tried meanwhile.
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

/// How the engine's last session ended: `started`, the process the shell
/// started for it, if it did; `data_dir`, where its crash reports go.
pub(super) async fn last_stop(
    started: Option<Started>,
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

/// Start failed for an engine that keeps stopping, with the generation of
/// its last connection.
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

/// How `started` ended, waited for on a thread of its own, which goes on
/// to collect its exit when it takes longer than [`link::EXIT_WITHIN`].
async fn exited(mut started: Started, clock: &dyn ClockPort) -> EndedBy {
    let waiting = tauri::async_runtime::spawn_blocking(move || started.wait());
    tokio::select! {
        biased;
        waited = waiting => match waited {
            Ok(Ok(status)) => EndedBy::of(status),
            Ok(Err(_)) | Err(_) => EndedBy::Unknown,
        },
        () = clock.sleep(link::EXIT_WITHIN) => EndedBy::Unknown,
    }
}

/// Whether the process `pid` saved a crash report in `data_dir`; a folder
/// that can't be read holds none that can be sent.
fn has_crash_report(data_dir: &Path, pid: u32) -> bool {
    let saved = Reports::in_data_dir(data_dir).list();
    saved.is_ok_and(|saved| saved.iter().any(|report| report.pid == pid))
}

#[cfg(unix)]
fn signal_name(status: ExitStatus) -> Option<String> {
    use std::os::unix::process::ExitStatusExt;

    let number = status.signal()?;
    let named = SIGNALS.iter().find(|&&(signal, _)| signal == number);
    Some(named.map_or_else(|| number.to_string(), |&(_, name)| name.to_owned()))
}

#[cfg(not(unix))]
fn signal_name(_status: ExitStatus) -> Option<String> {
    None
}

/// The names of the signals an engine is likely to end by; any other is
/// told by its number.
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
