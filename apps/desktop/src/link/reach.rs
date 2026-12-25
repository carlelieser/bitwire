//! How the link reaches an engine: connecting to the one that listens, and
//! starting one when none answers.

use std::future::Future;
use std::io;
use std::path::Path;

use bw_core::paths::{self, Endpoint};
use bw_rpc_client::start::Pace;
use bw_rpc_client::{Client, location};

use super::{Failure, Folders, Spawned, holder};

/// Opens a connection to the engine of a data folder.
pub trait Connect: Sync {
    fn connect(&self) -> impl Future<Output = io::Result<Client>> + Send;
}

/// Also starts the engine of a data folder.
pub trait Launch: Connect {
    /// A connection to an engine started for the folder, and its process
    /// unless another engine answered.
    fn start(&self) -> impl Future<Output = Result<(Client, Option<super::Started>), Failure>> + Send;

    /// Whether a process holds the data folder's `engine.lock` now. Held
    /// unless shown free, so a refused client file stays refused.
    fn is_lock_held(&self) -> bool {
        true
    }
}

/// Starts one engine process for a data folder.
pub trait Spawn: Sync {
    fn spawn(&self, folders: &Folders) -> Result<Spawned, String>;

    /// The engine binary, which Windows needs to tell the engine from
    /// another program that has the lock file open.
    fn program(&self) -> &Path {
        Path::new("bitwired")
    }
}

/// The engine binary at this path.
impl Spawn for Path {
    fn spawn(&self, folders: &Folders) -> Result<Spawned, String> {
        super::spawn(folders, self)
    }

    fn program(&self) -> &Path {
        self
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
    async fn start(&self) -> Result<(Client, Option<super::Started>), Failure> {
        super::start(self).await
    }

    /// Asks the system who holds the lock; one it can't tell is held.
    fn is_lock_held(&self) -> bool {
        let lock = paths::lock(&self.folders.data);
        let is_free = holder::find(&lock, self.engine.program()).is_ok_and(|holders| holders.is_empty());
        !is_free
    }
}
