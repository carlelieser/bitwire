//! The question stands only when the probe finds a link a download has. A
//! probe the engine refuses or cannot answer — an engine from before
//! `job.checkDuplicates`, or more links than it takes at once — leaves
//! `skip` to stand, and the add's own refusals speak for it.

use bw_core::api::duplicates::{CheckDuplicatesResult, DuplicateRow};
use serde_json::json;

use crate::connect::Session;

/// How many links a download already has, `None` when the engine could not
/// be asked or could not answer.
pub async fn found(session: &mut Session, links: &[String]) -> Option<usize> {
    let params = json!({ "inputs": links });
    let checked = session
        .call_as::<CheckDuplicatesResult>("job.checkDuplicates", params)
        .await
        .ok()?;
    Some(
        checked
            .duplicates
            .iter()
            .filter(|row| matches!(row, DuplicateRow::Existing { .. }))
            .count(),
    )
}

/// `{found} of {total} links already in downloads.`
pub fn question(found: usize, total: usize) -> String {
    let links = if total == 1 { "link" } else { "links" };
    format!("{found} of {total} {links} already in downloads.")
}
