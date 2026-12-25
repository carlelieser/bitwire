//! The downloads an add made or left, read by id: the result lists only the
//! first of them, and no prefix length (ARCHITECTURE §9.2).

use std::collections::HashMap;

use bw_core::api::job::{JobView, ListResult, MAX_IDS};
use serde_json::json;

use crate::connect::Session;
use crate::failure::Failure;

/// Each of `ids` the engine holds, as it holds it now and with its prefix
/// length: one `job.list` call per 1,000 ids, following its cursor while a
/// page ends short of them.
pub async fn views(session: &mut Session, ids: &[String]) -> Result<HashMap<String, JobView>, Failure> {
    let mut found = HashMap::new();
    for chunk in ids.chunks(MAX_IDS) {
        let mut cursor = None;
        loop {
            let mut params = json!({ "ids": chunk, "fields": "withPrefix", "limit": chunk.len() });
            if let Some(cursor) = cursor {
                params["cursor"] = json!(cursor);
            }
            let page: ListResult = session.call_as("job.list", params).await?;
            found.extend(page.jobs.into_iter().map(|job| (job.id.clone(), job)));
            cursor = page.next_cursor;
            if cursor.is_none() {
                break;
            }
        }
    }
    Ok(found)
}
