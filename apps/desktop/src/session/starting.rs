//! Reaching the engine for a session: connecting to the one that listens,
//! or starting it when none does (ARCHITECTURE §2).

use std::future::Future;
use std::pin::Pin;

use bw_rpc_client::Client;

use crate::link::{self, EngineInfo, Failure, Folders, Process};

/// A start's outcome: the connection, the engine's hello, and the process
/// when this start began it.
pub type Starting<'a> = Pin<
    Box<dyn Future<Output = Result<(Client, EngineInfo, Option<Box<dyn Process>>), Failure>> + Send + 'a>,
>;

/// Connects to the engine of `folders`, starting it if none listens.
pub trait StartEngine: Send + Sync {
    fn start<'a>(&'a self, folders: &'a Folders) -> Starting<'a>;
}

/// The start the app makes: the engine installed beside the shell ([`link::open_owned`]).
pub struct LinkStart;

impl StartEngine for LinkStart {
    fn start<'a>(&'a self, folders: &'a Folders) -> Starting<'a> {
        Box::pin(async move {
            let (client, info, started) = link::open_owned(folders, &link::engine_binary()).await?;
            let process = started.map(|started| Box::new(started) as Box<dyn Process>);
            Ok((client, info, process))
        })
    }
}
