//! Sending `add`'s rows, in as many calls as they need. A call whose
//! connection dropped before any reply is sent once more on a new
//! connection, with the same rows and keys, so it adds nothing twice
//! (A-147 item 4); one that timed out is not, as the engine may still be
//! at it. A row the engine refuses is that link's failure, and the others
//! are sent again (FEATURES F-5.2 *Partial failure*).

use std::io;

use bw_core::api::{ErrorData, RefusalDetail, RefusedRule, RpcError};
use bw_core::locator::LocatorRule;
use bw_rpc_client::ClientError;
use serde_json::{Value, json};

use super::split;
use crate::connect::{Connect, Session};
use crate::failure::Failure;

/// Each link with the row that sends it.
pub type Rows = Vec<(String, Value)>;

/// The answer of a call that went through, and how many links the calls
/// before it carried.
pub struct Answered {
    pub answer: Value,
    pub offset: usize,
}

/// What the calls came to: the answers of those that went through, the
/// links the engine refused, and the call that failed outright, if one
/// did, after which nothing more was sent.
pub struct Sent {
    pub answers: Vec<Answered>,
    pub failures: Vec<Failure>,
    pub ended: Option<Failure>,
    pub total: usize,
}

/// What one `job.add` came to.
enum Outcome {
    Added(Value),
    Refused(RpcError),
}

struct Calls<'a, C> {
    session: &'a mut Session,
    connector: &'a C,
    shared: Value,
}

/// Sends `rows` with the `shared` options, call by call.
pub async fn all(session: &mut Session, connector: &impl Connect, (rows, shared): (Rows, Value)) -> Sent {
    let mut sent = Sent {
        answers: Vec::new(),
        failures: Vec::new(),
        ended: None,
        total: rows.len(),
    };
    let mut calls = Calls {
        session,
        connector,
        shared,
    };
    let mut offset = 0;
    for batch in split::calls(rows, &calls.shared) {
        let count = batch.len();
        if let Err(failure) = calls.batch(batch, offset, &mut sent).await {
            sent.ended = Some(failure);
            break;
        }
        offset += count;
    }
    sent
}

impl<C: Connect> Calls<'_, C> {
    /// One call's rows, until it adds or no row is left; an error at no
    /// row ends the command.
    async fn batch(&mut self, mut rows: Rows, offset: usize, sent: &mut Sent) -> Result<(), Failure> {
        while !rows.is_empty() {
            let mut params = self.shared.clone();
            params["inputs"] = json!(rows.iter().map(|(_, row)| row).collect::<Vec<_>>());
            match self.resent(params).await? {
                Outcome::Added(answer) => {
                    sent.answers.push(Answered { answer, offset });
                    return Ok(());
                }
                Outcome::Refused(refusal) => refuse(&mut rows, refusal, sent)?,
            }
        }
        Ok(())
    }

    /// One call, made again on a new connection when the first one dropped.
    async fn resent(&mut self, params: Value) -> Result<Outcome, Failure> {
        let called = match self.session.call("job.add", params.clone()).await {
            Err(ClientError::Io(error)) if is_dropped(&error) => {
                *self.session = self.connector.connect().await?;
                self.session.call("job.add", params).await
            }
            called => called,
        };
        match called {
            Ok(answer) => Ok(Outcome::Added(answer)),
            Err(ClientError::Rpc(refusal)) => Ok(Outcome::Refused(refusal)),
            Err(error) => Err(error.into()),
        }
    }
}

/// A connection that failed, as against one that gave no answer in time.
fn is_dropped(error: &io::Error) -> bool {
    error.kind() != io::ErrorKind::TimedOut
}

/// Takes the rows a refusal names out of `rows`, each a failure of its
/// link; a refusal that names none ends the command.
fn refuse(rows: &mut Rows, refusal: RpcError, sent: &mut Sent) -> Result<(), Failure> {
    if let Some(failure) = super::folder::of_refusal(&refusal) {
        return Err(failure);
    }
    let Some(at) = refused_rows(&refusal, rows.len()) else {
        return Err(ClientError::Rpc(refusal).into());
    };
    let removed: Vec<String> = at.iter().rev().map(|index| rows.remove(*index).0).collect();
    for link in removed.into_iter().rev() {
        sent.failures.push(of_link(&link, refusal.clone(), sent.total));
    }
    Ok(())
}

/// The rows a refusal names, rising: by its `data.path` (`inputs[N]`, or a
/// field in it), or the torrent gate's `data.inputs`.
fn refused_rows(refusal: &RpcError, len: usize) -> Option<Vec<usize>> {
    let data: ErrorData = serde_json::from_value(refusal.data.clone()).ok()?;
    let mut named = match (&data.path, &data.inputs) {
        (Some(path), _) => vec![row_of(path)?],
        (None, Some(inputs)) if data.detail == Some(RefusalDetail::TorrentsUnavailable) => inputs
            .iter()
            .map(|index| usize::try_from(*index).ok())
            .collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    named.sort_unstable();
    named.dedup();
    let is_within = !named.is_empty() && named.iter().all(|index| *index < len);
    is_within.then_some(named)
}

/// The row a path names: `inputs[N]`, or a field in it.
fn row_of(path: &str) -> Option<usize> {
    let rest = path.strip_prefix("inputs[")?;
    let (index, _) = rest.split_once(']')?;
    index.parse().ok()
}

/// Whether the engine refused the link as a file on another machine.
fn is_network_path(refusal: &RpcError) -> bool {
    let data: Option<ErrorData> = serde_json::from_value(refusal.data.clone()).ok();
    let rule = data.and_then(|data| data.rule);
    rule == Some(RefusedRule::Locator(LocatorRule::NetworkPath))
}

/// With several links, the error names the one it is about; a file not on
/// one of this computer's own drives is worded from its rule (P-132).
fn of_link(link: &str, refusal: RpcError, total: usize) -> Failure {
    if is_network_path(&refusal) {
        return Failure::refused(format!(
            "{link}: Bitwire only opens files on this computer's own drives"
        ))
        .hint("copy it to one of them, then add it.");
    }
    let failure = Failure::from(ClientError::Rpc(refusal));
    if total == 1 {
        return failure;
    }
    Failure {
        message: format!("{link}: {}", failure.message),
        ..failure
    }
}
