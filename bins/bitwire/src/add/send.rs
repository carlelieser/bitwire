//! Sending `add`'s rows: a reply lost to a dropped connection is sent again
//! once, with the same keys, so it adds nothing twice (A-147 item 4); a row
//! the engine refuses is that link's failure, and the others are sent
//! again (FEATURES F-5.2 *Partial failure*).

use bw_core::api::{ErrorData, RefusedRule, RpcError};
use bw_core::locator::LocatorRule;
use bw_rpc_client::ClientError;
use serde_json::{Value, json};

use crate::connect::{Connect, Session};
use crate::failure::Failure;

/// Each link with the row that sends it.
pub type Rows = Vec<(String, Value)>;

/// The answer of the call that went through, if one did, and the links
/// the engine refused.
pub struct Sent {
    pub answer: Option<Value>,
    pub failures: Vec<Failure>,
    pub total: usize,
}

/// What one `job.add` came to.
enum Outcome {
    Added(Value),
    Refused(RpcError),
}

/// Sends `rows` with the `shared` options until a call adds or no row is
/// left; an error at no row ends the command.
pub async fn all(
    session: &mut Session,
    connector: &impl Connect,
    (mut rows, shared): (Rows, Value),
) -> Result<Sent, Failure> {
    let total = rows.len();
    let mut failures = Vec::new();
    while !rows.is_empty() {
        let mut params = shared.clone();
        params["inputs"] = json!(rows.iter().map(|(_, row)| row).collect::<Vec<_>>());
        let refusal = match resent(session, connector, params).await? {
            Outcome::Added(answer) => {
                let answer = Some(answer);
                return Ok(Sent {
                    answer,
                    failures,
                    total,
                });
            }
            Outcome::Refused(refusal) => refusal,
        };
        let Some(at) = row_of(&refusal).filter(|at| *at < rows.len()) else {
            return Err(ClientError::Rpc(refusal).into());
        };
        let (link, _) = rows.remove(at);
        failures.push(of_link(&link, refusal, total));
    }
    Ok(Sent {
        answer: None,
        failures,
        total,
    })
}

/// One call, made again on a new connection when the first one is lost.
async fn resent(session: &mut Session, connector: &impl Connect, params: Value) -> Result<Outcome, Failure> {
    let called = match session.call("job.add", params.clone()).await {
        Err(ClientError::Io(_)) => {
            *session = connector.connect().await?;
            session.call("job.add", params).await
        }
        called => called,
    };
    match called {
        Ok(answer) => Ok(Outcome::Added(answer)),
        Err(ClientError::Rpc(refusal)) => Ok(Outcome::Refused(refusal)),
        Err(error) => Err(error.into()),
    }
}

/// The row a refusal names, by its `data.path`: `inputs[N]`, or a field in it.
fn row_of(refusal: &RpcError) -> Option<usize> {
    let data: ErrorData = serde_json::from_value(refusal.data.clone()).ok()?;
    let rest = data.path?.strip_prefix("inputs[")?.to_owned();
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
