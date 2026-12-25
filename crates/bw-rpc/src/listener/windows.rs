//! A named pipe that refuses remote clients.

use std::io;

use bw_core::paths::Endpoint;
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

use super::Connection;

pub struct Inner {
    name: String,
    next: NamedPipeServer,
}

fn create(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    ServerOptions::new()
        .first_pipe_instance(first)
        .reject_remote_clients(true)
        .create(name)
}

pub fn bind(endpoint: &Endpoint) -> io::Result<Inner> {
    let Endpoint::Pipe(name) = endpoint else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Unix sockets are not used on Windows",
        ));
    };
    Ok(Inner {
        name: name.clone(),
        next: create(name, true)?,
    })
}

pub async fn accept(inner: &mut Inner) -> io::Result<Box<dyn Connection>> {
    inner.next.connect().await?;
    let connected = std::mem::replace(&mut inner.next, create(&inner.name, false)?);
    Ok(Box::new(connected))
}
