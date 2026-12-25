//! Launchers that start the engine in this process, as `bitwired` would,
//! or that start nothing, for the start path's tests.

use std::io;
use std::sync::{Arc, Mutex};

use std::path::Path;
use std::time::Duration;

use bitwire::{Deadlines, Exited, Launch, Launched, LocalEngine, Start};
use bw_core::exit;
use bw_core::location::Location;
use bw_core::own_path::OwnLine;
use bw_engine::{Engine, EngineConfig, NoPolicy};
use bw_rpc_client::start::{Pace, StartError};
use tokio::sync::{Barrier, watch};

use super::{Ran, run_with};

pub const DEADLINES: Deadlines = Deadlines {
    connect: Duration::from_secs(5),
    call: Duration::from_secs(30),
};

/// Tries a second apart, and a start again half a second after one that
/// found the data folder held.
pub fn start<L: Launch>(launcher: L, attempts: u32) -> Start<L> {
    let pace = Pace {
        poll: Duration::from_secs(1),
        attempts,
        restart: Duration::from_millis(500),
    };
    Start {
        launcher,
        pace,
        deadlines: DEADLINES,
    }
}

/// Tries and starts again with no pause between, for tests whose engine
/// is ready by the time it is tried, so they never wait on the clock.
pub fn start_now<L: Launch>(launcher: L, attempts: u32) -> Start<L> {
    let pace = Pace {
        poll: Duration::ZERO,
        attempts,
        restart: Duration::ZERO,
    };
    Start {
        pace,
        ..start(launcher, attempts)
    }
}

/// Counts the launches of `L`, and when on Tokio's clock each came.
pub struct Counted<L> {
    launcher: L,
    launched: Mutex<Vec<tokio::time::Instant>>,
}

impl<L: Launch> Counted<L> {
    pub fn new(launcher: L) -> Self {
        Self {
            launcher,
            launched: Mutex::default(),
        }
    }

    pub fn launches(&self) -> usize {
        self.launched().len()
    }

    pub fn launched(&self) -> Vec<tokio::time::Instant> {
        self.launched.lock().expect("launches").clone()
    }
}

impl<L: Launch> Launch for &Counted<L> {
    async fn launch(&self, location: &Location) -> Result<Box<dyn Launched>, StartError> {
        let now = tokio::time::Instant::now();
        self.launched.lock().expect("launches").push(now);
        self.launcher.launch(location).await
    }
}

/// `bitwire config get connections.per_job` on the engine of `data_dir`.
pub async fn get<L: Launch>(data_dir: &Path, start: Start<L>) -> Ran {
    let data = data_dir.to_str().expect("UTF-8");
    let args = ["config", "get", "connections.per_job", "--data-dir", data];
    run_with(&args, move |global| LocalEngine::starting_with(global, start)).await
}

/// `bitwire` with `args` on the engine of `data_dir`, started as `start` says.
pub async fn run_args<L: Launch>(args: &[&str], data_dir: &Path, start: Start<L>) -> Ran {
    let data = data_dir.to_str().expect("UTF-8");
    let args: Vec<&str> = args.iter().copied().chain(["--data-dir", data]).collect();
    run_with(&args, move |global| LocalEngine::starting_with(global, start)).await
}

/// As [`get`], with `-v`.
pub async fn get_verbose<L: Launch>(data_dir: &Path, start: Start<L>) -> Ran {
    let data = data_dir.to_str().expect("UTF-8");
    let args = ["config", "get", "connections.per_job", "-v", "--data-dir", data];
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
    async fn launch(&self, location: &Location) -> Result<Box<dyn Launched>, StartError> {
        if let Some(together) = &self.together {
            together.wait().await;
        }
        let mut config = EngineConfig::at(location.clone()).with_policy(Arc::new(NoPolicy));
        config.download_dir = location.data().join("downloads");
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
    async fn refused(&self, error: &bw_engine::StartError) -> Ended {
        let ended = Exited {
            code: Some(i32::from(error.exit_code())),
            said: format!("bitwired: {}\n", error.terminal()),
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

/// A launcher that starts nothing, or finds no program, or whose engine
/// ended at once.
pub enum Scripted {
    Nothing,
    Missing(&'static str),
    Ends(Exited),
}

impl Launch for Scripted {
    async fn launch(&self, _location: &Location) -> Result<Box<dyn Launched>, StartError> {
        match self {
            Self::Nothing => Ok(Box::new(Running)),
            Self::Missing(program) => Err(StartError::Missing {
                program: program.into(),
                error: io::Error::new(io::ErrorKind::NotFound, "not found"),
            }),
            Self::Ends(exited) => Ok(Box::new(Ended(exited.clone()))),
        }
    }
}

/// Holds the data folder's lock, as an engine that is saving on its way
/// out does, and lets go once the first launch has ended for it as
/// `bitwired` does; every launch after starts the engine in this process.
pub struct HeldOnce {
    holder: Mutex<Option<std::fs::File>>,
    pub engine: InProcess,
    launches: Mutex<usize>,
}

impl HeldOnce {
    pub fn holding(data_dir: &Path) -> Self {
        std::fs::create_dir_all(data_dir).expect("create data dir");
        let lock = std::fs::File::create(bw_core::paths::lock(data_dir)).expect("create lock");
        lock.try_lock().expect("lock the data folder");
        Self {
            holder: Mutex::new(Some(lock)),
            engine: InProcess::default(),
            launches: Mutex::new(0),
        }
    }

    pub fn launches(&self) -> usize {
        *self.launches.lock().expect("launches")
    }
}

impl Launch for &HeldOnce {
    async fn launch(&self, location: &Location) -> Result<Box<dyn Launched>, StartError> {
        *self.launches.lock().expect("launches") += 1;
        let Some(holder) = self.holder.lock().expect("holder").take() else {
            return self.engine.launch(location).await;
        };
        let config = EngineConfig::at(location.clone()).with_policy(Arc::new(NoPolicy));
        let error = Engine::start(config).await.err().expect("the folder is held");
        assert_eq!(error.exit_code(), exit::ALREADY_RUNNING, "{error}");
        drop(holder);
        Ok(Box::new(Ended(Exited {
            code: Some(i32::from(error.exit_code())),
            said: format!("bitwired: {}\n", error.terminal()),
        })))
    }
}
