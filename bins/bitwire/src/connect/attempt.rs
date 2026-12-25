//! One try at reaching the engine of a location, and what its outcome means.

use std::io;
use std::time::Duration;

use bw_core::api::{ClientInfo, ErrorKind};
use bw_core::exit::Refusal;
use bw_core::location::Location;
use bw_core::paths::{self, Endpoint};
use bw_rpc_client::{Client, ClientError, Distrust, location, read_token};

use super::session::{Session, timed_out};
use crate::failure::Failure;

/// The hint for a data folder or a file in it this client refuses as not
/// private (P-166): the app's Restart engine, whose start replaces the
/// files once no engine holds the folder. No command does it yet, and no
/// hint says to remove a file, which could be one the person needs.
const RESTART_IN_THE_APP: &str = "open Bitwire and choose Restart engine, then try again.";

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
    let (mut client, endpoint) = connected(at, deadlines.connect).await?;
    let token = match read_token(at.data()) {
        Ok(token) => token,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Missed::Refused(endpoint)),
        Err(error) => {
            return Err(Missed::Failed(
                distrusted(&error, at).unwrap_or_else(|| unreadable_token(at.data(), &error)),
            ));
        }
    };
    let hello = tokio::time::timeout(deadlines.connect, client.hello(&token, me())).await;
    match hello {
        Ok(Ok(_)) => Ok(Session::new(client, deadlines.call)),
        Ok(Err(ClientError::Rpc(rpc))) if rpc.kind() == Some(ErrorKind::Unauthorized) => {
            Err(Missed::Refused(endpoint))
        }
        Ok(Err(ClientError::Io(_) | ClientError::NotSent(_))) => Err(Missed::Gone),
        Ok(Err(error)) => Err(Missed::Failed(Failure::at_hello(&error))),
        Err(_) => Err(Missed::Failed(silent(&endpoint, deadlines.connect))),
    }
}

fn me() -> ClientInfo {
    ClientInfo {
        name: "bitwire".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

/// A connection on the first endpoint the engine may listen on where one
/// does, read afresh each try, as a started engine rewrites the record.
async fn connected(at: &Location, within: Duration) -> Result<(Client, Endpoint), Missed> {
    let failed = |error: io::Error, endpoint: Option<&Endpoint>| {
        let failure = distrusted(&error, at);
        Missed::Failed(failure.unwrap_or_else(|| unreachable(endpoint, &error)))
    };
    let endpoints = location::endpoints(at.data()).map_err(|error| failed(error, None))?;
    for endpoint in endpoints {
        match tokio::time::timeout(within, Client::connect(&endpoint)).await {
            Ok(Ok(client)) => return Ok((client, endpoint)),
            Ok(Err(error)) if location::is_absent(&error) => {}
            Ok(Err(error)) => return Err(failed(error, Some(&endpoint))),
            Err(_) => return Err(Missed::Failed(silent(&endpoint, within))),
        }
    }
    Err(Missed::Absent)
}

/// Where the engine of `at` is said to listen, or what the CLI says when
/// its record could not be read.
pub(super) fn endpoint_of(at: &Location) -> Result<Endpoint, Failure> {
    location::endpoint(at.data())
        .map_err(|error| distrusted(&error, at).unwrap_or_else(|| unreachable(None, &error)))
}

/// What the CLI says when it did not trust what it found (A-167): a data
/// folder or a file in it the engine's walk refuses, by that refusal's
/// sentence and status; or another user's program at the endpoint, which
/// was sent nothing (P-136). None for any other error.
pub(super) fn distrusted(error: &io::Error, at: &Location) -> Option<Failure> {
    let distrust = Distrust::of(error)?;
    Some(match distrust {
        Distrust::Folder { refusal, .. } => {
            let code = refusal.data_folder_status()?;
            let failure = Failure::new(code, refusal.data_folder_sentence(at.data(), distrust.marked().as_ref())?);
            match refusal {
                Refusal::DataFolderNotPrivate => failure.hint(RESTART_IN_THE_APP),
                _ => failure,
            }
        }
        Distrust::EngineNotYours { endpoint } => Failure::unreachable(format!(
            "the program answering at {} belongs to another user of this computer, so bitwire sent it nothing",
            shown(endpoint)
        ))
        .hint("if another user is running Bitwire, ask them to quit it; otherwise, ask whoever manages this computer."),
    })
}

pub(super) fn shown(endpoint: &Endpoint) -> String {
    match endpoint {
        Endpoint::Socket(path) => path.display().to_string(),
        Endpoint::Pipe(name) => name.clone(),
    }
}

/// An endpoint that could not be tried, or none when its record could not
/// be read.
fn unreachable(endpoint: Option<&Endpoint>, error: &io::Error) -> Failure {
    let message = match endpoint {
        Some(endpoint) => format!("Bitwire can't reach the engine at {}: {error}", shown(endpoint)),
        None => format!("Bitwire can't read where the engine listens: {error}"),
    };
    Failure::unreachable(message)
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
    Failure::unreachable(message).hint("run bitwire as the user the engine runs as.")
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use bw_core::location::{Surroundings, locate};

    use super::*;

    fn at(data: &Path) -> Location {
        locate(&Surroundings::default(), Some(data)).expect("a location")
    }

    /// P-136: the address in full, exit 3, and nothing sent.
    #[test]
    fn another_users_program_at_the_endpoint_is_named_by_its_address() {
        let socket = PathBuf::from("/run/user/501/bitwire/rpc.sock");
        let error = io::Error::from(Distrust::EngineNotYours {
            endpoint: Endpoint::Socket(socket),
        });

        let failure = distrusted(&error, &at(Path::new("/home/me/data"))).expect("a distrust");

        assert_eq!(
            failure,
            Failure {
                message: "the program answering at /run/user/501/bitwire/rpc.sock belongs to another user of this computer, so bitwire sent it nothing".to_owned(),
                hint: Some(
                    "if another user is running Bitwire, ask them to quit it; otherwise, ask whoever manages this computer."
                        .to_owned()
                ),
                code: 3,
            }
        );
    }

    /// P-166: a file the engine left that this client refuses ends with
    /// the engine's 81 and the hint to restart the engine from the app;
    /// no hint to remove a file.
    #[test]
    fn a_refused_client_file_hints_at_restart_engine_in_the_app() {
        let error = io::Error::from(Distrust::Folder {
            refusal: Refusal::DataFolderNotPrivate,
            reason: "its rpc.token is refused: it is not a regular file".to_owned(),
            depth: None,
            file: Some("rpc.token".to_owned()),
        });

        let failure = distrusted(&error, &at(Path::new("/home/me/data"))).expect("a distrust");

        assert_eq!(failure.code, 81);
        assert_eq!(
            failure.hint.as_deref(),
            Some("open Bitwire and choose Restart engine, then try again.")
        );
    }
}
