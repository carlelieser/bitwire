//! A call whose connection dropped before any reply is sent once more on a
//! new connection, with the same rows and keys, so it adds nothing twice; one
//! that timed out is not, as the engine may still be at it.

use std::io;

use bw_core::api::{ErrorData, RefusalDetail, RefusedRule, RpcError};
use bw_core::locator::LocatorRule;
use bw_rpc_client::ClientError;
use serde_json::{Value, json};

use super::split;
use crate::connect::{Connect, Session};
use crate::failure::Failure;

pub type Rows = Vec<(String, Value)>;

pub struct Answered {
    pub answer: Value,
    pub offset: usize,
}

pub struct Sent {
    pub answers: Vec<Answered>,
    pub failures: Vec<Failure>,
    pub ended: Option<Failure>,
    pub total: usize,
}

enum Outcome {
    Added(Value),
    Refused(RpcError),
}

struct Calls<'a, C> {
    session: &'a mut Session,
    connector: &'a C,
    shared: Value,
}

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
    /// An error at no row ends the command.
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

/// A refusal that names no row ends the command.
fn refuse(rows: &mut Rows, refusal: RpcError, sent: &mut Sent) -> Result<(), Failure> {
    if let Some(failure) = crate::folder::of_refusal(&refusal) {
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

fn row_of(path: &str) -> Option<usize> {
    let rest = path.strip_prefix("inputs[")?;
    let (index, _) = rest.split_once(']')?;
    index.parse().ok()
}

fn is_network_path(refusal: &RpcError) -> bool {
    let data: Option<ErrorData> = serde_json::from_value(refusal.data.clone()).ok();
    let rule = data.and_then(|data| data.rule);
    rule == Some(RefusedRule::Locator(LocatorRule::NetworkPath))
}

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
