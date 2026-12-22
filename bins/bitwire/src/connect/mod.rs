//! Reaching the engine: the running one, or one this starts unless told
//! not to (ARCHITECTURE §2, FEATURES F-5.2 *Conventions*).

mod attempt;
mod launch;
mod session;
mod started;
mod wait;

use std::path::PathBuf;
use std::time::Duration;

use bw_core::location::Location;
use bw_rpc_client::{location, start};

pub use attempt::Deadlines;
use attempt::{Missed, attempt};
pub use launch::{Engine, Exited, Launch, Launched, Process};
pub use session::{Log, Session};
use wait::Started;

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
    /// Before an engine that found the data folder held is started again.
    pub restart: Duration,
    pub deadlines: Deadlines,
}

impl Default for Start<Process> {
    fn default() -> Self {
        Self {
            launcher: Process::beside_this_program(),
            poll: POLL,
            attempts: ATTEMPTS,
            restart: start::RESTART_PAUSE,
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
}

impl<L: Launch> LocalEngine<L> {
    /// Reaches the engine; one that is absent, or that closes the
    /// connection before it answers the hello, is on its way out or never
    /// ran, so one is started unless `--no-spawn` says not to.
    async fn reach(&self, at: &Location) -> Result<Session, Failure> {
        match attempt(at, self.start.deadlines).await {
            Ok(session) => Ok(session),
            Err(Missed::Failed(failure)) => Err(failure),
            Err(Missed::Refused(_)) => self.wait(at, Started::None).await,
            Err(Missed::Absent | Missed::Gone) if self.may_spawn => {
                let started = self.launch(at).await?;
                self.wait(at, started).await
            }
            Err(Missed::Absent | Missed::Gone) => Err(Failure::engine_unavailable()),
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
