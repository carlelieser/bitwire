//! Queues are named ignoring case.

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
    let queues = list(session).await?;
    Ok(find(&queues, name)?.id.clone())
}

pub fn find<'a>(queues: &'a [QueueView], name: &str) -> Result<&'a QueueView, Failure> {
    let wanted = name.to_lowercase();
    let found = queues.iter().find(|queue| queue.name.to_lowercase() == wanted);
    found.ok_or_else(|| {
        Failure::new(exit::USAGE, format!("no queue named {name}"))
            .hint("run 'bitwire queue ls' to list them.")
    })
}
