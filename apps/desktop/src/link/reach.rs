//! How the link reaches an engine: connecting to the one that listens, and
//! starting one when none answers.

use std::future::Future;
use std::io;
use std::path::Path;
use std::process::Child;
use std::time::Duration;

use bw_core::paths::Endpoint;
use bw_rpc_client::{Client, location, start};

use super::{Failure, Folders, POLL, Spawned};

/// How many tries a freshly started engine gets to listen: 30 s of polls.
const ATTEMPTS: u32 = 300;

/// Opens a connection to the engine of a data folder.
pub trait Connect: Sync {
    fn connect(&self) -> impl Future<Output = io::Result<Client>> + Send;
}

/// Also starts the engine of a data folder.
pub trait Launch: Connect {
    /// A connection to an engine started for the folder, and its process
    /// unless another engine answered.
    fn start(&self) -> impl Future<Output = Result<(Client, Option<Child>), Failure>> + Send;
}

/// Starts one engine process for a data folder.
pub trait Spawn: Sync {
    fn spawn(&self, folders: &Folders) -> Result<Spawned, String>;
}

/// The engine binary at this path.
impl Spawn for Path {
    fn spawn(&self, folders: &Folders) -> Result<Spawned, String> {
        super::spawn(folders, self)
    }
}

impl Connect for Endpoint {
    async fn connect(&self) -> io::Result<Client> {
        Client::connect(self).await
    }
}

/// The engine of a data folder, where it records it listens.
pub struct Recorded<'a>(pub &'a Path);

impl Connect for Recorded<'_> {
    async fn connect(&self) -> io::Result<Client> {
        location::connect(self.0).await
    }
}

/// How a started engine is waited for.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Between tries.
    pub poll: Duration,
    pub attempts: u32,
    /// Before an engine that found the data folder held is started again.
    pub restart: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            poll: POLL,
            attempts: ATTEMPTS,
            restart: start::RESTART_PAUSE,
        }
    }
}

/// The engine `engine` starts for `folders`, found where it records it
/// listens, read again at each try.
pub struct Installed<'a, S: ?Sized = Path> {
    pub folders: &'a Folders,
    pub engine: &'a S,
    pub pace: Pace,
}

impl<S: Spawn + ?Sized> Connect for Installed<'_, S> {
    async fn connect(&self) -> io::Result<Client> {
        location::connect(&self.folders.data).await
    }
}

impl<S: Spawn + ?Sized> Launch for Installed<'_, S> {
    async fn start(&self) -> Result<(Client, Option<Child>), Failure> {
        super::start(self).await
    }
}
