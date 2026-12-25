//! Each id prints at the length that tells its job apart from every other
//! one, and at least [`MIN_SHOWN`] characters. The engine counts the length.

use std::collections::HashMap;

use bw_core::api::job::{ListResult, MAX_IDS};
use serde_json::json;

use crate::connect::Session;
use crate::failure::Failure;

/// The shortest id printed, however short the engine says it may be.
const MIN_SHOWN: usize = 8;

/// An id the engine no longer knows has no length.
pub fn short(id: &str, length: Option<u32>) -> String {
    let wanted = length.map_or(MIN_SHOWN, |length| MIN_SHOWN.max(length as usize));
    id.chars().take(wanted).collect()
}

/// Read after the command, so the lengths hold what it left.
pub async fn short_ids(session: &mut Session, ids: &[String]) -> Result<Vec<String>, Failure> {
    let mut lengths = HashMap::new();
    for chunk in ids.chunks(MAX_IDS) {
        let params = json!({ "ids": chunk, "fields": "withPrefix", "limit": chunk.len() });
        let page: ListResult = session.call_as("job.list", params).await?;
        for job in page.jobs {
            lengths.insert(job.id, job.id_prefix_length);
        }
    }
    Ok(ids
        .iter()
        .map(|id| short(id, lengths.get(id).copied().flatten()))
        .collect())
}
