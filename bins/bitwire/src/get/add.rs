//! The download added and followed: one link, one add key, and the id of
//! the download to follow, be it the one added or the one a duplicate left
//! in place.

use std::path::Path;

use bw_core::api::add::AddResult;
use serde_json::json;

use crate::add::send::{self, Sent};
use crate::cli::GetArgs;
use crate::connect::{Connect, Session};
use crate::console::Console;
use crate::exit;
use crate::failure::Failure;
use crate::folder;

/// The download to follow, sent with an add key of its own, so a call whose
/// connection dropped before any reply is sent again and adds nothing twice.
pub async fn added(
    session: &mut Session,
    connector: &impl Connect,
    args: &GetArgs,
    console: &mut Console<'_>,
) -> Result<String, Failure> {
    let keys = console.add_keys(1)?;
    let mut options = json!({});
    let mut row = json!({ "input": args.link, "key": keys[0] });
    if let Some(output) = &args.output {
        if let Some(name) = output.file_name() {
            row["name"] = json!(name.to_string_lossy());
        }
        let parent = output.parent().filter(|parent| !parent.as_os_str().is_empty());
        let directory = folder::directory(parent.unwrap_or(Path::new(".")))?;
        options["directory"] = json!(directory);
    }
    let shared = json!({ "options": options, "onDuplicate": "skip" });
    let sent = send::all(session, connector, (vec![(args.link.clone(), row)], shared)).await;
    followed_by(sent, &args.link)
}

/// The id of the download to follow: the one added, the one a resent add
/// found it had already made, or the one a duplicate left in place.
fn followed_by(sent: Sent, link: &str) -> Result<String, Failure> {
    let Sent {
        answers,
        failures,
        ended,
        ..
    } = sent;
    if let Some(failure) = ended.or_else(|| failures.into_iter().next()) {
        return Err(failure);
    }
    let Some(answer) = answers.into_iter().next().map(|answered| answered.answer) else {
        return Err(no_download(link));
    };
    let result: AddResult =
        serde_json::from_value(answer).map_err(|error| Failure::new(exit::FAILURE, error.to_string()))?;
    let id = result
        .ids
        .first()
        .or_else(|| result.same_add.first().map(|same| &same.id))
        .or_else(|| result.jobs.first().map(|job| &job.id))
        .or_else(|| result.skipped.first().map(|job| &job.id))
        .map(String::to_owned)
        .ok_or_else(|| no_download(link))?;
    Ok(id)
}

fn no_download(link: &str) -> Failure {
    Failure::new(exit::FAILURE, format!("the engine added no download for {link}"))
}
