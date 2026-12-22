//! Reaching the engine: the running one, or one this starts unless told
//! not to (ARCHITECTURE §2, FEATURES F-5.2 *Conventions*).

mod attempt;
mod launch;
mod session;

use std::path::PathBuf;
use std::time::Duration;

use bw_core::location::Location;
use bw_core::paths::Endpoint;
use bw_rpc_client::location;

pub use attempt::Deadlines;
use attempt::{Missed, attempt, shown};
pub use launch::{Engine, Exited, Launch, Launched, Process};
pub use session::Session;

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
    async fn wait(&self, at: &Location) -> Result<Session, Failure> {
        let mut refused = None;
        for _ in 0..self.start.attempts {
            tokio::time::sleep(self.start.poll).await;
            match attempt(at, self.start.deadlines).await {
                Ok(session) => return Ok(session),
                Err(Missed::Failed(failure)) => return Err(failure),
                Err(Missed::Refused(endpoint)) => refused = Some(endpoint),
                Err(Missed::Absent) => {}
            }
        }
        Err(match refused {
            Some(endpoint) => Failure::refused_token(&endpoint),
            None => Failure::not_listening(&location::endpoint(&at.data), self.start.attempts, self.start.poll),
        })
    }

    async fn start_and_wait(&self, at: &Location) -> Result<Session, Failure> {
        self.start
            .launcher
            .launch(at)
            .await
            .map_err(|error| Failure::not_started(&error))?;
        self.wait(at).await
    }
}

impl<L: Launch> Connect for LocalEngine<L> {
    async fn connect(&self) -> Result<Session, Failure> {
        let at = self.location()?;
        match attempt(&at, self.start.deadlines).await {
            Ok(session) => Ok(session),
            Err(Missed::Failed(failure)) => Err(failure),
            Err(Missed::Refused(_)) => self.wait(&at).await,
            Err(Missed::Absent) if self.may_spawn => self.start_and_wait(&at).await,
            Err(Missed::Absent) => Err(Failure::engine_unavailable()),
        }
    }
}

impl Failure {
    fn refused_token(endpoint: &Endpoint) -> Self {
        let message = format!("the engine at {} refused the access token", shown(endpoint));
        Self::new(exit::ENGINE_UNAVAILABLE, message)
    }

    fn not_listening(endpoint: &Endpoint, attempts: u32, poll: Duration) -> Self {
        let waited = poll.saturating_mul(attempts).as_secs();
        let message = format!("the engine didn't listen at {} within {waited} s", shown(endpoint));
        Self::new(exit::ENGINE_UNAVAILABLE, message)
    }

    fn not_started(error: &std::io::Error) -> Self {
        Self::new(exit::ENGINE_UNAVAILABLE, format!("Bitwire can't start the engine: {error}"))
            .hint("install bitwired beside bitwire or on the PATH.")
    }
}
