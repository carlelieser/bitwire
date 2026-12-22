//! Launchers that start the engine in this process, as `bitwired` would,
//! or that start nothing, for the start path's tests.

use std::io;
use std::sync::{Arc, Mutex};

use std::path::Path;
use std::time::Duration;

use bitwire::{Deadlines, Exited, Launch, Launched, LocalEngine, Start};
use bw_core::exit;
use bw_core::location::Location;
use bw_engine::{Engine, EngineConfig, NoPolicy, StartError};
use tokio::sync::{Barrier, watch};

use super::{Ran, run_with};

pub const DEADLINES: Deadlines = Deadlines {
    connect: Duration::from_secs(5),
    call: Duration::from_secs(30),
};

/// Tries a second apart.
pub fn start<L: Launch>(launcher: L, attempts: u32) -> Start<L> {
    Start {
        launcher,
        poll: Duration::from_secs(1),
        attempts,
        deadlines: DEADLINES,
    }
}

/// Tries with no pause between, for tests whose engine is ready by the
/// time it is tried, so they never wait on the clock.
pub fn start_now<L: Launch>(launcher: L, attempts: u32) -> Start<L> {
    Start {
        poll: Duration::ZERO,
        ..start(launcher, attempts)
    }
}

/// `bitwire config get connections.per_job` on the engine of `data_dir`.
pub async fn get<L: Launch>(data_dir: &Path, start: Start<L>) -> Ran {
    let data = data_dir.to_str().expect("UTF-8");
    let args = ["config", "get", "connections.per_job", "--data-dir", data];
    run_with(&args, move |global| LocalEngine::starting_with(global, start)).await
}

/// An engine that runs until the launcher is dropped.
struct Running;

impl Launched for Running {
    fn exited(&mut self) -> io::Result<Option<Exited>> {
        Ok(None)
    }
}

/// An engine that ended as `bitwired` does on `error`.
struct Ended(Exited);

impl Launched for Ended {
    fn exited(&mut self) -> io::Result<Option<Exited>> {
        Ok(Some(self.0.clone()))
    }
}

/// Starts the engine in this process; with `together`, every launch waits
/// for the others to begin before starting, and a launch whose engine
/// another holds returns once that one listens.
#[derive(Clone, Default)]
pub struct InProcess {
    engines: Arc<Mutex<Vec<Engine>>>,
    refusals: Arc<Mutex<Vec<Exited>>>,
    together: Option<Arc<Barrier>>,
    /// Set once the launch that took the data folder has started its
    /// engine or failed, so one that found it taken never waits longer.
    listening: Arc<watch::Sender<bool>>,
}

impl InProcess {
    pub fn together(launches: usize) -> Self {
        Self {
            together: Some(Arc::new(Barrier::new(launches))),
            ..Self::default()
        }
    }

    pub fn started(&self) -> usize {
        self.engines.lock().expect("engines").len()
    }

    /// How the launches that did not start an engine ended.
    pub fn refusals(&self) -> Vec<Exited> {
        self.refusals.lock().expect("refusals").clone()
    }

    pub async fn stop(&self) {
        let engines: Vec<Engine> = std::mem::take(&mut *self.engines.lock().expect("engines"));
        for engine in engines {
            engine.shutdown().await;
        }
    }
}

impl Launch for InProcess {
    async fn launch(&self, location: &Location) -> io::Result<Box<dyn Launched>> {
        if let Some(together) = &self.together {
            together.wait().await;
        }
        let mut config = EngineConfig::at(location.clone()).with_policy(Arc::new(NoPolicy));
        config.download_dir = location.data.join("downloads");
        match Engine::start(config).await {
            Ok(engine) => {
                self.engines.lock().expect("engines").push(engine);
                self.listening.send_replace(true);
                Ok(Box::new(Running))
            }
            Err(error) => Ok(Box::new(self.refused(&error).await)),
        }
    }
}

impl InProcess {
    async fn refused(&self, error: &StartError) -> Ended {
        let ended = Exited {
            code: Some(i32::from(error.exit_code())),
            said: format!("bitwired: {error}\n"),
        };
        self.refusals.lock().expect("refusals").push(ended.clone());
        if error.exit_code() == exit::ALREADY_RUNNING {
            let mut listening = self.listening.subscribe();
            let _ = listening.wait_for(|is_settled| *is_settled).await;
        } else {
            self.listening.send_replace(true);
        }
        Ended(ended)
    }
}

/// A launcher that starts nothing, or fails, or whose engine ended at once.
pub enum Scripted {
    Nothing,
    Fails(io::ErrorKind, &'static str),
    Ends(Exited),
}

impl Launch for Scripted {
    async fn launch(&self, _location: &Location) -> io::Result<Box<dyn Launched>> {
        match self {
            Self::Nothing => Ok(Box::new(Running)),
            Self::Fails(kind, message) => Err(io::Error::new(*kind, *message)),
            Self::Ends(exited) => Ok(Box::new(Ended(exited.clone()))),
        }
    }
}
