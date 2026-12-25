//! Waiting for the engine to listen, and starting it again while another
//! holds its data folder (ARCHITECTURE §2): one still starting, which will
//! listen, or one on its way out, which will not.

use bw_core::location::Location;
use bw_core::paths::Endpoint;
use bw_rpc_client::location;
use bw_rpc_client::start::{self, Turn, Wait};

use super::attempt::{Missed, attempt};
use super::started::said_besides;
use super::{Launch, Launched, LocalEngine, Session};
use crate::failure::Failure;

/// The engine this run started, as far as the wait knows.
pub(super) enum Started {
    /// This run started none, or none yet.
    None,
    Running(Box<dyn Launched>),
    /// To be started once the wait's pause is over: the engine this run
    /// started found another holding the data folder, or an engine closed
    /// the connection before it answered the hello.
    Paused,
}

/// What the tries met: an engine that refused the token at the last, else
/// whether one this run started ever found another holding the data folder.
enum Waiting {
    Absent,
    Refused(Endpoint),
    /// Kept to the end, whatever the engine started again then does.
    Held,
}

impl<L: Launch> LocalEngine<L> {
    /// Tries until the engine answers, as the shared [`Wait`] paces it.
    /// Before each try it follows the engine this run started; an engine
    /// that is absent while this run has started none is started, and one
    /// that goes away is after the pause, unless `--no-spawn` says not to.
    pub(super) async fn wait(&self, at: &Location, mut started: Started) -> Result<Session, Failure> {
        let mut tries = Wait::new(self.start.pace);
        if matches!(started, Started::Paused) {
            tries.pause();
        }
        let mut last = Waiting::Absent;
        while let Some(turn) = tries.next().await {
            let was_running = matches!(started, Started::Running(_));
            started = self.follow(at, started, turn).await?;
            if was_running && matches!(started, Started::Paused) {
                tries.pause();
                last = Waiting::Held;
            }
            let is_ours_absent = matches!(started, Started::None) && self.may_spawn;
            match attempt(at, self.start.deadlines).await {
                Ok(session) => return Ok(session),
                Err(Missed::Failed(failure)) => return Err(failure),
                Err(Missed::Refused(endpoint)) => last = Waiting::Refused(endpoint),
                Err(Missed::Absent) if is_ours_absent => started = self.launch(at).await?,
                Err(Missed::Gone) if is_ours_absent => {
                    started = Started::Paused;
                    tries.pause();
                }
                Err(Missed::Absent | Missed::Gone) => {}
            }
        }
        let endpoint = location::endpoint(at.data());
        Err(match last {
            Waiting::Refused(endpoint) => Failure::refused_token(&endpoint),
            Waiting::Held => Failure::held_elsewhere(at.data(), &endpoint),
            Waiting::Absent => Failure::not_listening(&endpoint, self.start.pace.bound()),
        })
    }

    /// Whether the engine this run started has ended, and so is to be
    /// started again: one that found the data folder held is, after the
    /// pause; any other end fails the wait.
    async fn follow(&self, at: &Location, started: Started, turn: Turn) -> Result<Started, Failure> {
        match started {
            Started::Running(mut engine) => {
                let exited = engine.exited().map_err(|error| Failure::lost(&error))?;
                let Some(exited) = exited else {
                    return Ok(Started::Running(engine));
                };
                self.note(said_besides(&exited));
                if !start::is_started_again(exited.code) {
                    return Err(Failure::ended(&exited, at.data()));
                }
                Ok(Started::Paused)
            }
            Started::Paused if turn == Turn::StartAgain => self.launch(at).await,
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
