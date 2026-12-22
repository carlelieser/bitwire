//! Waiting for the engine to listen, and starting it again while another
//! holds its data folder (ARCHITECTURE §2): one still starting, which will
//! listen, or one on its way out, which will not.

use bw_core::location::Location;
use bw_core::paths::Endpoint;
use bw_rpc_client::{location, start};
use tokio::time::Instant;

use super::attempt::{Missed, attempt};
use super::started::said_besides;
use super::{Launch, Launched, LocalEngine, Session};
use crate::failure::Failure;

/// The engine this run started, as far as the wait knows.
pub(super) enum Started {
    /// This run started none, or none yet.
    None,
    Running(Box<dyn Launched>),
    /// Ended because another held the data folder; started again at `again`.
    Held {
        again: Instant,
    },
}

/// What the last tries met.
enum Waiting {
    Absent,
    Refused(Endpoint),
    /// The engine this run started found another holding the data folder.
    Held,
}

impl<L: Launch> LocalEngine<L> {
    /// Tries until the engine answers, `attempts` times `poll` apart.
    /// Before each try it follows the engine this run started; an engine
    /// that is absent or goes away while this run has started none is
    /// started, unless `--no-spawn` says not to.
    pub(super) async fn wait(&self, at: &Location, mut started: Started) -> Result<Session, Failure> {
        let mut last = Waiting::Absent;
        for _ in 0..self.start.attempts {
            tokio::time::sleep(self.start.poll).await;
            started = self.follow(at, started).await?;
            last = match (&started, last) {
                (Started::Held { .. }, _) => Waiting::Held,
                (Started::Running(_), Waiting::Held) => Waiting::Absent,
                (_, last) => last,
            };
            let is_ours_absent = matches!(started, Started::None) && self.may_spawn;
            match attempt(at, self.start.deadlines).await {
                Ok(session) => return Ok(session),
                Err(Missed::Failed(failure)) => return Err(failure),
                Err(Missed::Refused(endpoint)) => last = Waiting::Refused(endpoint),
                Err(Missed::Absent | Missed::Gone) if is_ours_absent => started = self.launch(at).await?,
                Err(Missed::Absent | Missed::Gone) => {}
            }
        }
        let endpoint = location::endpoint(&at.data);
        Err(match last {
            Waiting::Refused(endpoint) => Failure::refused_token(&endpoint),
            Waiting::Held => Failure::held_elsewhere(&at.data, &endpoint),
            Waiting::Absent => Failure::not_listening(&endpoint, self.start.attempts, self.start.poll),
        })
    }

    /// Whether the engine this run started has ended, and so is to be
    /// started again: one that found the data folder held is, after the
    /// pause; any other end fails the wait.
    async fn follow(&self, at: &Location, started: Started) -> Result<Started, Failure> {
        match started {
            Started::Running(mut engine) => {
                let exited = engine.exited().map_err(|error| Failure::lost(&error))?;
                let Some(exited) = exited else {
                    return Ok(Started::Running(engine));
                };
                self.note(said_besides(&exited));
                if !start::is_started_again(exited.code) {
                    return Err(Failure::ended(&exited));
                }
                Ok(Started::Held {
                    again: Instant::now() + self.start.restart,
                })
            }
            Started::Held { again } if Instant::now() >= again => self.launch(at).await,
            other => Ok(other),
        }
    }

    /// Keeps `lines` for `-v`.
    fn note(&self, lines: impl Iterator<Item = String>) {
        if let Some(log) = &self.log {
            log.lock().expect("the log").extend(lines);
        }
    }

    pub(super) async fn launch(&self, at: &Location) -> Result<Started, Failure> {
        let started = self.start.launcher.launch(at).await;
        let engine = started.map_err(|error| Failure::not_started(&error))?;
        Ok(Started::Running(engine))
    }
}
