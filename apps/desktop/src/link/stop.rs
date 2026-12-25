//! Stopping the engine: asked first, then made to (FEATURES "Engine
//! connection").

use std::future::Future;
use std::io;
use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};

use bw_core::paths;
use bw_core::ports::ClockPort;
use bw_rpc_client::location;

use super::Started;
use super::clock::TokioClock;
use super::holder::{self, Signal};
use super::{POLL, engine_binary, hello};

/// Counted from asking the engine to stop.
pub const TERMINATE_AFTER: Duration = Duration::from_secs(5);
pub const KILL_AFTER: Duration = Duration::from_secs(10);
pub const EXIT_WITHIN: Duration = Duration::from_secs(5);

struct Step {
    until: Duration,
    signal: Option<Signal>,
}

const STEPS: [Step; 3] = [
    Step {
        until: TERMINATE_AFTER,
        signal: Some(Signal::Terminate),
    },
    Step {
        until: KILL_AFTER,
        signal: Some(Signal::Kill),
    },
    Step {
        until: KILL_AFTER.saturating_add(EXIT_WITHIN),
        signal: None,
    },
];

pub trait Owned: Send {
    fn has_ended(&mut self) -> io::Result<bool>;
}

impl Owned for Started {
    fn has_ended(&mut self) -> io::Result<bool> {
        Ok(self.try_wait()?.is_some())
    }
}

impl Owned for Child {
    fn has_ended(&mut self) -> io::Result<bool> {
        Ok(self.try_wait()?.is_some())
    }
}

pub async fn stop(data_dir: &Path) -> Result<(), String> {
    stop_owned(data_dir, &engine_binary(), None).await
}

pub async fn stop_owned(
    data_dir: &Path,
    engine: &Path,
    process: Option<&mut dyn Owned>,
) -> Result<(), String> {
    let stopper = Stopper {
        engine,
        clock: &TokioClock,
    };
    stopper.stop(data_dir, process).await
}

pub struct Stopper<'a> {
    /// The engine binary, which Windows needs to tell the engine from another
    /// program that has the lock file open.
    pub engine: &'a Path,
    pub clock: &'a dyn ClockPort,
}

impl Stopper<'_> {
    pub async fn stop(&self, data_dir: &Path, process: Option<&mut dyn Owned>) -> Result<(), String> {
        let lock = paths::lock(data_dir);
        let asked = self.clock.now();
        // A refusal or silence is what a stuck engine does; the signals answer it.
        drop(self.within(TERMINATE_AFTER, ask_to_stop(data_dir)).await);
        for step in &STEPS {
            if self.is_released(&lock, asked + step.until).await? {
                self.wait_until_unreachable(data_dir).await?;
                return self.reap(process).await;
            }
            if let Some(signal) = step.signal {
                send(&lock, self.engine, signal)?;
            }
        }
        Err("The engine didn't stop in time.".into())
    }

    async fn within<T>(&self, limit: Duration, work: impl Future<Output = T>) -> Option<T> {
        tokio::select! {
            biased;
            done = work => Some(done),
            () = self.clock.sleep(limit) => None,
        }
    }

    async fn is_released(&self, lock: &Path, deadline: Instant) -> Result<bool, String> {
        loop {
            if holders(lock, self.engine)?.is_empty() {
                return Ok(true);
            }
            if self.clock.now() >= deadline {
                return Ok(false);
            }
            self.clock.sleep(POLL).await;
        }
    }

    async fn wait_until_unreachable(&self, data_dir: &Path) -> Result<(), String> {
        let deadline = self.clock.now() + EXIT_WITHIN;
        while location::connect(data_dir).await.is_ok() {
            if self.clock.now() > deadline {
                return Err("The engine didn't stop in time.".into());
            }
            self.clock.sleep(POLL).await;
        }
        Ok(())
    }

    /// Collects the exit of an engine this shell started. One still running
    /// holds no lock, so it is not the engine of this folder and is left to end.
    async fn reap(&self, process: Option<&mut dyn Owned>) -> Result<(), String> {
        let Some(process) = process else { return Ok(()) };
        let deadline = self.clock.now() + EXIT_WITHIN;
        while self.clock.now() < deadline {
            let has_ended = process
                .has_ended()
                .map_err(|error| format!("Bitwire lost track of the engine: {error}."))?;
            if has_ended {
                return Ok(());
            }
            self.clock.sleep(POLL).await;
        }
        Ok(())
    }
}

/// Asks where the engine is reached: a stale record does not hide one that
/// listens where it is computed.
async fn ask_to_stop(data_dir: &Path) -> Result<(), String> {
    let Ok(client) = location::connect(data_dir).await else {
        return Ok(());
    };
    let (mut client, _) = hello(data_dir, client).await?;
    client
        .engine_shutdown()
        .await
        .map_err(|error| format!("The engine refused to stop: {error}."))
}

/// This process is never signalled, though an engine inside it holds the lock.
fn send(lock: &Path, engine: &Path, signal: Signal) -> Result<(), String> {
    let me = std::process::id();
    for holder in holders(lock, engine)?.iter().filter(|holder| holder.pid() != me) {
        holder.signal(signal).map_err(|error| {
            format!(
                "Bitwire can't stop the engine (process {}): {error}.",
                holder.pid()
            )
        })?;
    }
    Ok(())
}

fn holders(lock: &Path, engine: &Path) -> Result<Vec<holder::Holder>, String> {
    holder::find(lock, engine).map_err(|error| {
        format!(
            "Bitwire can't tell which process holds {}: {error}.",
            lock.display()
        )
    })
}
