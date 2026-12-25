//! Reaching the engine: the running one, or one this starts unless told
//! not to (ARCHITECTURE §2, FEATURES F-5.2 *Conventions*).

mod attempt;
mod launch;
mod session;
mod started;
mod wait;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_core::api::settings::StartWarning;
use bw_core::location::Location;
use bw_crash::{Reports, Switch};
use bw_rpc_client::location;
use bw_rpc_client::start::Pace;

pub use attempt::Deadlines;
use attempt::{Missed, attempt};
pub use launch::{Engine, Exited, Launch, Launched, Process};
pub use session::{Log, Session, Warned};
use wait::Started;

use crate::cli::GlobalArgs;
use crate::exit;
use crate::failure::Failure;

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

    /// What the engine said, in the answers this run heard, that its start
    /// left out of the settings.
    fn start_warnings(&self) -> Vec<StartWarning> {
        Vec::new()
    }
}

/// How an engine this run starts is waited for.
pub struct Start<L> {
    pub launcher: L,
    /// The tries, and the pause before a start again, as the desktop's.
    pub pace: Pace,
    pub deadlines: Deadlines,
}

impl Default for Start<Process> {
    fn default() -> Self {
        Self {
            launcher: Process::beside_this_program(),
            pace: Pace::default(),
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
    /// The panic hook's, set from the settings the engine answers with.
    crash_reports: Option<Switch>,
    /// The hook's folder, held once the engine is reached.
    reports: Option<Reports>,
    /// What the engine said it left out at start, as the run heard it.
    warned: Warned,
}

impl LocalEngine {
    pub fn new(global: &GlobalArgs) -> Self {
        Self::starting_with(global, Start::default())
    }

    /// The same engine, with this process's panic hook installed over its
    /// data folder: it writes a report once an answer of the engine's says
    /// `telemetry.crash_reports` is on (FEATURES F-7.3), which until the
    /// next slice only a `bitwire config` run hears. It writes there only
    /// once this run checked the data folder itself (#489): as it is
    /// installed, and again once the engine is reached; until then a
    /// report waits in memory.
    #[must_use]
    pub fn keeping_crash_reports(mut self) -> Self {
        let Ok(at) = self.location() else {
            return self;
        };
        let reports = Reports::in_data_dir(at.data());
        let wall = Arc::new(bw_crash::system_wall);
        let switch = bw_crash::install(reports.clone(), bw_crash::Process::Cli, wall);
        self.reports = Some(reports);
        self.following(switch)
    }
}

impl<L: Launch> LocalEngine<L> {
    /// The same engine, setting `switch` from each answer of the engine's
    /// that carries the settings.
    #[must_use]
    pub fn following(mut self, switch: Switch) -> Self {
        self.crash_reports = Some(switch);
        self
    }

    pub fn starting_with(global: &GlobalArgs, start: Start<L>) -> Self {
        Self {
            data_dir: global.data_dir.clone(),
            may_spawn: !global.no_spawn,
            start,
            log: global.verbose.then(Log::default),
            crash_reports: None,
            reports: None,
            warned: Warned::default(),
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
    /// Reaches the engine; one that is absent never ran or has gone, so
    /// one is started unless `--no-spawn` says not to; one that closes the
    /// connection before it answers the hello is on its way out, so one is
    /// started after the pause (FEATURES F-5.2 *Engine unavailable*).
    async fn reach(&self, at: &Location) -> Result<Session, Failure> {
        match attempt(at, self.start.deadlines).await {
            Ok(session) => Ok(session),
            Err(Missed::Failed(failure)) => Err(failure),
            Err(Missed::Refused(_)) => self.wait(at, Started::None).await,
            Err(Missed::Absent) if self.may_spawn => {
                let started = self.launch(at).await?;
                self.wait(at, started).await
            }
            Err(Missed::Gone) if self.may_spawn => self.wait(at, Started::Paused).await,
            Err(Missed::Absent | Missed::Gone) => Err(Failure::engine_unavailable()),
        }
    }
}

impl<L: Launch> Connect for LocalEngine<L> {
    async fn connect(&self) -> Result<Session, Failure> {
        let at = self.location()?;
        let session = self.reach(&at).await?;
        if let Some(reports) = &self.reports {
            // A data folder that does not pass gets no report.
            drop(reports.hold_run(bw_crash::system_wall()));
        }
        if let Some(log) = &self.log {
            let endpoint = attempt::shown(&attempt::endpoint_of(&at)?);
            log.lock()
                .expect("the log")
                .push(format!("connected to {endpoint}"));
        }
        Ok(session
            .logging(self.log.clone())
            .keeping(self.crash_reports.clone())
            .warning_to(Warned::clone(&self.warned)))
    }

    fn detail(&self) -> Vec<String> {
        let Some(log) = &self.log else {
            return Vec::new();
        };
        log.lock().expect("the log").clone()
    }

    fn start_warnings(&self) -> Vec<StartWarning> {
        self.warned.lock().expect("the warnings").clone()
    }
}
