//! Reaching the engine: the running one, or one this starts unless told
//! not to (ARCHITECTURE §2, FEATURES F-5.2 *Conventions*).

mod attempt;
mod launch;
mod session;
mod started;

use std::path::PathBuf;
use std::time::Duration;

use bw_core::exit::Refusal;
use bw_core::location::Location;
use bw_core::paths::Endpoint;
use bw_rpc_client::location;

pub use attempt::Deadlines;
use attempt::{Missed, attempt};
pub use launch::{Engine, Exited, Launch, Launched, Process};
pub use session::{Log, Session};

use crate::cli::GlobalArgs;
use crate::exit;
use crate::failure::Failure;

/// How long a started engine may take to listen: 300 tries, 100 ms apart.
const ATTEMPTS: u32 = 300;
const POLL: Duration = Duration::from_millis(100);
/// FEATURES F-5.2 *Conventions*: a connection and its hello, and each call.
const DEADLINES: Deadlines = Deadlines {
    connect: Duration::from_secs(5),
    call: Duration::from_secs(30),
};

/// A way to an engine that has said hello.
#[allow(async_fn_in_trait, reason = "only this crate and its tests implement it")]
pub trait Connect {
    async fn connect(&self) -> Result<Session, Failure>;

    /// What `-v` prints: the connection and each request, in order.
    fn detail(&self) -> Vec<String> {
        Vec::new()
    }
}

/// How an engine this run starts is waited for.
pub struct Start<L> {
    pub launcher: L,
    /// Between tries.
    pub poll: Duration,
    /// Tries after the start before giving up.
    pub attempts: u32,
    pub deadlines: Deadlines,
}

impl Default for Start<Process> {
    fn default() -> Self {
        Self {
            launcher: Process::beside_this_program(),
            poll: POLL,
            attempts: ATTEMPTS,
            deadlines: DEADLINES,
        }
    }
}

/// The engine of one data folder on this machine.
pub struct LocalEngine<L = Process> {
    data_dir: Option<PathBuf>,
    may_spawn: bool,
    start: Start<L>,
    /// Kept with `-v`.
    log: Option<Log>,
}

impl LocalEngine {
    pub fn new(global: &GlobalArgs) -> Self {
        Self::starting_with(global, Start::default())
    }
}

impl<L: Launch> LocalEngine<L> {
    pub fn starting_with(global: &GlobalArgs, start: Start<L>) -> Self {
        Self {
            data_dir: global.data_dir.clone(),
            may_spawn: !global.no_spawn,
            start,
            log: global.verbose.then(Log::default),
        }
    }

    /// Where the engine lives: `--data-dir`, else as `bitwired` finds it
    /// (ARCHITECTURE §8.2).
    fn location(&self) -> Result<Location, Failure> {
        let explicit = match &self.data_dir {
            Some(dir) => Some(std::path::absolute(dir).map_err(|error| {
                Failure::new(exit::USAGE, format!("--data-dir {}: {error}", dir.display()))
            })?),
            None => None,
        };
        location::this_user(explicit.as_deref()).ok_or_else(|| {
            Failure::new(exit::USAGE, "no per-user data folder on this system").hint("pass --data-dir.")
        })
    }

    /// Tries until the engine answers, `attempts` times `poll` apart.
    /// Before each try it looks whether the engine this run started, if
    /// any, has ended: one that found another engine holding the folder
    /// leaves that one to be tried; any other end ends the wait.
    async fn wait(&self, at: &Location, mut started: Option<Box<dyn Launched>>) -> Result<Session, Failure> {
        let mut last = Waiting::Absent;
        for _ in 0..self.start.attempts {
            tokio::time::sleep(self.start.poll).await;
            if watch(&mut started)? {
                last = Waiting::Held;
            }
            match attempt(at, self.start.deadlines).await {
                Ok(session) => return Ok(session),
                Err(Missed::Failed(failure)) => return Err(failure),
                Err(Missed::Refused(endpoint)) => last = Waiting::Refused(endpoint),
                Err(Missed::Absent) => {}
            }
        }
        let endpoint = location::endpoint(&at.data);
        Err(match last {
            Waiting::Refused(endpoint) => Failure::refused_token(&endpoint),
            Waiting::Held => Failure::held_elsewhere(&at.data, &endpoint),
            Waiting::Absent => Failure::not_listening(&endpoint, self.start.attempts, self.start.poll),
        })
    }

    async fn start_and_wait(&self, at: &Location) -> Result<Session, Failure> {
        let started = self.start.launcher.launch(at).await;
        let started = started.map_err(|error| Failure::not_started(&error))?;
        self.wait(at, Some(started)).await
    }
}

/// What the last tries met.
enum Waiting {
    Absent,
    Refused(Endpoint),
    /// The engine this run started found another holding the data folder.
    Held,
}

/// Whether the started engine ended because another holds the data folder,
/// which is no failure: that one may yet listen. Any other end is one.
fn watch(started: &mut Option<Box<dyn Launched>>) -> Result<bool, Failure> {
    let Some(engine) = started.as_mut() else {
        return Ok(false);
    };
    let exited = engine.exited().map_err(|error| Failure::lost(&error))?;
    let Some(exited) = exited else {
        return Ok(false);
    };
    *started = None;
    match exited.code.and_then(Refusal::of_status) {
        Some(Refusal::AlreadyRunning) => Ok(true),
        _ => Err(Failure::ended(&exited)),
    }
}

impl<L: Launch> LocalEngine<L> {
    async fn reach(&self, at: &Location) -> Result<Session, Failure> {
        match attempt(at, self.start.deadlines).await {
            Ok(session) => Ok(session),
            Err(Missed::Failed(failure)) => Err(failure),
            Err(Missed::Refused(_)) => self.wait(at, None).await,
            Err(Missed::Absent) if self.may_spawn => self.start_and_wait(at).await,
            Err(Missed::Absent) => Err(Failure::engine_unavailable()),
        }
    }
}

impl<L: Launch> Connect for LocalEngine<L> {
    async fn connect(&self) -> Result<Session, Failure> {
        let at = self.location()?;
        let session = self.reach(&at).await?;
        if let Some(log) = &self.log {
            let endpoint = attempt::shown(&location::endpoint(&at.data));
            log.lock()
                .expect("the log")
                .push(format!("connected to {endpoint}"));
        }
        Ok(session.logging(self.log.clone()))
    }

    fn detail(&self) -> Vec<String> {
        let Some(log) = &self.log else {
            return Vec::new();
        };
        log.lock().expect("the log").clone()
    }
}
