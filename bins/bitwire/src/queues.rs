//! Queues by name, as `--queue` names them (queues are named ignoring case).

use bw_core::api::queue::{QueueListResult, QueueView};
use serde_json::Value;

use crate::connect::Session;
use crate::exit;
use crate::failure::Failure;

pub async fn list(session: &mut Session) -> Result<Vec<QueueView>, Failure> {
    let listed: QueueListResult = session.call_as("queue.list", Value::Null).await?;
    Ok(listed.queues)
}

pub async fn names(session: &mut Session) -> Result<Vec<(String, String)>, Failure> {
    Ok(list(session)
        .await?
        .into_iter()
        .map(|queue| (queue.id, queue.name))
        .collect())
}

pub async fn id_named(session: &mut Session, name: &str) -> Result<String, Failure> {
    let wanted = name.to_lowercase();
    let queues = names(session).await?;
    let found = queues
        .into_iter()
        .find(|(_, queue)| queue.to_lowercase() == wanted);
    found.map(|(id, _)| id).ok_or_else(|| {
        Failure::new(exit::USAGE, format!("no queue named {name}"))
            .hint("run 'bitwire queue ls' to list them.")
    })
}
