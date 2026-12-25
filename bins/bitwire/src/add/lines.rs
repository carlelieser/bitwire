//! What `add` prints: `Added {id}  {name}  {size} → {folder}  [{queue}]`
//! for each download it added, and `Skipped {name} (already {id})` for each
//! it left as it was (FEATURES F-5.2, P-128 item 4).

use bw_core::api::add::AddResult;
use bw_core::api::job::{JobView, ListResult};
use bw_core::api::queue::QueueView;
use bw_core::own_path::{Style, in_home};
use serde_json::json;

use crate::connect::Session;
use crate::failure::Failure;
use crate::jobs::printed;
use crate::prefix::short_ids;
use crate::queues;
use crate::units::iec;

/// How Windows writes the home folder, which these lines write as `~`.
const WINDOWS_HOME: &str = "%USERPROFILE%";

pub async fn of(session: &mut Session, result: &AddResult) -> Result<String, Failure> {
    let mut made = result.jobs.clone();
    made.extend(found_again(session, result).await?);
    let listed: Vec<&JobView> = made.iter().chain(&result.skipped).collect();
    let ids: Vec<String> = listed.iter().map(|job| job.id.clone()).collect();
    let shown = match short_ids(session, &ids).await {
        Ok(shown) => shown,
        Err(_) => listed.iter().map(|job| printed(job)).collect(),
    };
    let queues = queues::list(session).await?;
    let (made_shown, skipped_shown) = shown.split_at(made.len());
    let added = made
        .iter()
        .zip(made_shown)
        .map(|(job, id)| added(job, id, &queues));
    let skipped = result.skipped.iter().zip(skipped_shown);
    let skipped = skipped.map(|(job, id)| format!("Skipped {} (already {id})", job.name));
    Ok(added.chain(skipped).collect::<Vec<_>>().join("\n"))
}

/// The downloads a row sent again had made already, which `jobs` leaves out.
async fn found_again(session: &mut Session, result: &AddResult) -> Result<Vec<JobView>, Failure> {
    if result.same_add.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<&String> = result.same_add.iter().map(|same| &same.id).collect();
    let params = json!({ "ids": ids, "limit": ids.len() });
    let page: ListResult = session.call_as("job.list", params).await?;
    Ok(page.jobs)
}

/// An unknown size is left out, and the queue when it is the default one.
fn added(job: &JobView, id: &str, queues: &[QueueView]) -> String {
    let mut line = format!("Added {id}  {}", job.name);
    if let Some(size) = job.total_bytes {
        line.push_str(&format!("  {}", iec(size)));
    }
    if let Some(folder) = &job.directory {
        line.push_str(&format!(" → {}", homed(folder)));
    }
    let queue = queues.iter().find(|queue| queue.id == job.queue);
    if let Some(queue) = queue.filter(|queue| !queue.is_default) {
        line.push_str(&format!("  [{}]", queue.name));
    }
    line
}

/// `folder` with the home folder written as `~`.
fn homed(folder: &str) -> String {
    let home = std::env::home_dir();
    let home = home.as_deref().and_then(|home| home.to_str());
    let shown = home.and_then(|home| in_home(folder, home, Style::HOST));
    shown.map_or_else(|| folder.to_owned(), |shown| shown.replacen(WINDOWS_HOME, "~", 1))
}
