//! Job ids as the command line prints them: each at the length that tells
//! its job apart from every other one, and at least [`MIN_SHOWN`] characters
//! (ARCHITECTURE A-95, D1). The engine counts the length.

use bw_core::api::job::ListResult;
use serde_json::json;

use crate::connect::Session;
use crate::failure::Failure;

/// The shortest id printed, however short the engine says it may be.
const MIN_SHOWN: usize = 8;

/// A page of `job.list` takes at most this many ids.
const MOST_IDS: usize = 1_000;

/// The characters of `id` to print, given the engine's `length` for it;
/// an id the engine no longer knows has none.
pub fn short(id: &str, length: Option<u32>) -> String {
    let wanted = length.map_or(MIN_SHOWN, |length| MIN_SHOWN.max(length as usize));
    id.chars().take(wanted).collect()
}

/// `ids` as they are printed, in their order: one `job.list` call per
/// 1,000 of them, after the command, so the lengths hold what it left.
pub async fn short_ids(session: &mut Session, ids: &[String]) -> Result<Vec<String>, Failure> {
    let mut lengths = std::collections::HashMap::new();
    for chunk in ids.chunks(MOST_IDS) {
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
