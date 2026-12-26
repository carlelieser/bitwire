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

const DEADLINES: Deadlines = Deadlines {
    connect: Duration::from_secs(5),
    call: Duration::from_secs(30),
};

#[allow(async_fn_in_trait, reason = "only this crate and its tests implement it")]
pub trait Connect {
    async fn connect(&self) -> Result<Session, Failure>;

    fn detail(&self) -> Vec<String> {
        Vec::new()
    }

    fn start_warnings(&self) -> Vec<StartWarning> {
        Vec::new()
    }
}

pub struct Start<L> {
    pub launcher: L,
    /// The same as the desktop's.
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

pub struct LocalEngine<L = Process> {
    data_dir: Option<PathBuf>,
    may_spawn: bool,
    start: Start<L>,
    log: Option<Log>,
    crash_reports: Option<Switch>,
    reports: Option<Reports>,
    warned: Warned,
}

impl LocalEngine {
    pub fn new(global: &GlobalArgs) -> Self {
        Self::starting_with(global, Start::default())
    }

    /// A run that starts no engine, whatever `--no-spawn` says, as `engine
    /// status` and `engine stop` need.
    #[must_use]
    pub fn never_spawning(mut self) -> Self {
        self.may_spawn = false;
        self
    }

    /// The data folder this run reads the engine at.
    pub fn data_folder(&self) -> Result<PathBuf, Failure> {
        Ok(self.location()?.data().to_path_buf())
    }

    /// A report is written once an engine answer says `telemetry.crash_reports`
    /// is on, and only into a data folder this run checked itself (#489); until
    /// then it waits in memory.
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
    /// An absent engine is started unless `--no-spawn` says not to; one that
    /// closes the connection before the hello is on its way out, so one is
    /// started after the pause.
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
