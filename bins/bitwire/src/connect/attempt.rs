//! One try at reaching the engine of a location, and what its outcome means.

use std::io;
use std::time::Duration;

use bw_core::api::{ClientInfo, ErrorKind};
use bw_core::location::Location;
use bw_core::paths::{self, Endpoint};
use bw_rpc_client::{Client, ClientError, location, read_token};

use super::session::{Session, timed_out};
use crate::exit;
use crate::failure::Failure;

/// How long a connection and the hello on it, then each call, may take.
#[derive(Clone, Copy, Debug)]
pub struct Deadlines {
    pub connect: Duration,
    pub call: Duration,
}

/// A try that did not end in a session.
pub(super) enum Missed {
    /// Nothing listens there.
    Absent,
    /// An engine listens but refused the token read, or wrote none yet:
    /// one that is starting, or that rotated the token since.
    Refused(Endpoint),
    /// The connection closed or broke before the engine answered the
    /// hello: the engine was on its way out.
    Gone,
    /// A failure trying again does not mend.
    Failed(Failure),
}

pub(super) async fn attempt(at: &Location, deadlines: Deadlines) -> Result<Session, Missed> {
    let endpoint = location::endpoint(&at.data);
    let connected = tokio::time::timeout(deadlines.connect, Client::connect(&endpoint)).await;
    let mut client = match connected {
        Ok(Ok(client)) => client,
        Ok(Err(error)) if is_absent(&error) => return Err(Missed::Absent),
        Ok(Err(error)) => return Err(Missed::Failed(unreachable(&endpoint, &error))),
        Err(_) => return Err(Missed::Failed(silent(&endpoint, deadlines.connect))),
    };
    let token = match read_token(&at.data) {
        Ok(token) => token,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Missed::Refused(endpoint)),
        Err(error) => return Err(Missed::Failed(unreadable_token(&at.data, &error))),
    };
    let hello = tokio::time::timeout(deadlines.connect, client.hello(&token, me())).await;
    match hello {
        Ok(Ok(_)) => Ok(Session::new(client, deadlines.call)),
        Ok(Err(ClientError::Rpc(rpc))) if rpc.kind() == Some(ErrorKind::Unauthorized) => {
            Err(Missed::Refused(endpoint))
        }
        Ok(Err(ClientError::Io(_))) => Err(Missed::Gone),
        Ok(Err(error)) => Err(Missed::Failed(error.into())),
        Err(_) => Err(Missed::Failed(silent(&endpoint, deadlines.connect))),
    }
}

fn me() -> ClientInfo {
    ClientInfo {
        name: "bitwire".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

/// No engine listens: its socket is gone, or nothing accepts on it.
fn is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    )
}

pub(super) fn shown(endpoint: &Endpoint) -> String {
    match endpoint {
        Endpoint::Socket(path) => path.display().to_string(),
        Endpoint::Pipe(name) => name.clone(),
    }
}

fn unreachable(endpoint: &Endpoint, error: &io::Error) -> Failure {
    let message = format!("Bitwire can't reach the engine at {}: {error}", shown(endpoint));
    Failure::new(exit::ENGINE_UNAVAILABLE, message)
}

fn silent(endpoint: &Endpoint, within: Duration) -> Failure {
    Failure::from(timed_out(&format!("the engine at {}", shown(endpoint)), within))
}

fn unreadable_token(data_dir: &std::path::Path, error: &io::Error) -> Failure {
    let token = paths::token(data_dir);
    let message = format!(
        "Bitwire can't read the engine's access token {}: {error}",
        token.display()
    );
    Failure::new(exit::ENGINE_UNAVAILABLE, message).hint("run bitwire as the user the engine runs as.")
}
