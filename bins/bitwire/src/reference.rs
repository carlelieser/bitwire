//! A job named on the command line: a full id, or the start of one, 4 to
//! 26 characters in either case (FEATURES F-5.2 *Conventions*, ARCHITECTURE
//! A-95 D1). The engine finds the jobs the text starts.

use bw_core::api::job::{JobView, ListResult};
use bw_core::id_prefix::{IdPrefix, MIN_ID_PREFIX};
use serde_json::json;

use crate::connect::Session;
use crate::exit;
use crate::failure::Failure;
use crate::prefix::short_ids;

/// One more than the candidates listed, to tell that there are more.
const ASKED: u32 = 11;
const LISTED: usize = 10;

/// The id of the one job `text` names.
pub async fn resolve(session: &mut Session, text: &str) -> Result<String, Failure> {
    resolve_job(session, text).await.map(|job| job.id)
}

/// The one job `text` names, with the length its id prints at.
pub async fn resolve_job(session: &mut Session, text: &str) -> Result<JobView, Failure> {
    IdPrefix::parse(text).map_err(|_| unreadable(text))?;
    let params = json!({ "idPrefix": text, "limit": ASKED, "fields": "withPrefix" });
    let mut page: ListResult = session.call_as("job.list", params).await?;
    match page.jobs.len() {
        0 => Err(Failure::new(exit::FAILURE, format!("no download matches {text}"))),
        1 => Ok(page.jobs.remove(0)),
        _ => Err(ambiguous(session, text, &page.jobs).await),
    }
}

fn unreadable(text: &str) -> Failure {
    Failure::new(exit::USAGE, format!("'{text}' is not a download's id")).hint(format!(
        "give {MIN_ID_PREFIX} to 26 characters of its id, as 'bitwire ls' prints it."
    ))
}

/// Exit 2, listing up to 10 of the jobs the text starts.
async fn ambiguous(session: &mut Session, text: &str, found: &[JobView]) -> Failure {
    let listed = &found[..found.len().min(LISTED)];
    let ids: Vec<String> = listed.iter().map(|job| job.id.clone()).collect();
    let shown = match short_ids(session, &ids).await {
        Ok(shown) => shown,
        Err(failure) => return failure,
    };
    let mut message = format!("{text} matches more than one download:");
    for (job, id) in listed.iter().zip(shown) {
        message.push_str(&format!("\n  {id}  {}", job.name));
    }
    if found.len() > LISTED {
        message.push_str("\n  and more");
    }
    Failure::new(exit::USAGE, message).hint("use more characters of the id.")
}
