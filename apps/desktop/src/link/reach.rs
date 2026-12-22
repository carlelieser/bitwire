//! How the link reaches an engine: connecting to the one that listens, and
//! starting one when none answers.

use std::future::Future;
use std::io;
use std::path::Path;
use std::process::Child;

use bw_core::paths::Endpoint;
use bw_rpc_client::Client;

use super::{Failure, Folders};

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

impl Connect for Endpoint {
    async fn connect(&self) -> io::Result<Client> {
        Client::connect(self).await
    }
}

/// The engine binary installed for `folders`.
pub struct Installed<'a> {
    pub folders: &'a Folders,
    pub engine: &'a Path,
    pub endpoint: Endpoint,
}

impl Connect for Installed<'_> {
    async fn connect(&self) -> io::Result<Client> {
        Client::connect(&self.endpoint).await
    }
}

impl Launch for Installed<'_> {
    async fn start(&self) -> Result<(Client, Option<Child>), Failure> {
        super::start(self.folders, &self.endpoint, self.engine).await
    }
}
