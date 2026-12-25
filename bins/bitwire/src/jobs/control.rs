//! `pause`, `resume` and `retry`: one `job.*` call for every job named.

use std::collections::HashMap;

use bw_core::api::job::{JobView, JobsResult};
use serde_json::{Value, json};

use super::{Named, Report, Verb, printed, resolve_all};
use crate::cli::JobsArgs;
use crate::connect::{Connect, Session};
use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;
use crate::prefix::short_ids;

/// What the call sends besides the ids, and how the result is printed.
pub struct Change {
    pub verb: Verb,
    pub extra: Value,
    pub is_json: bool,
}

pub async fn run(verb: Verb, args: &JobsArgs, ctx: Ctx<'_, impl Connect>) -> Result<Printed, Failure> {
    let mut session = ctx.connector.connect().await?;
    let named = resolve_all(&mut session, &args.jobs).await?;
    let change = Change {
        verb,
        extra: json!({}),
        is_json: ctx.output.is_json,
    };
    apply(&mut session, named, change).await
}

/// Asks the engine to change the jobs named, then prints each at the length
/// that tells it apart as the engine stands after.
pub async fn apply(session: &mut Session, named: Named, change: Change) -> Result<Printed, Failure> {
    let Named { jobs, failures } = named;
    let mut report = Report::new(change.verb, jobs.len() + failures.len(), failures);
    if jobs.is_empty() {
        return report.finish(None);
    }
    let mut params = change.extra;
    params["ids"] = json!(jobs.iter().map(|job| &job.id).collect::<Vec<_>>());
    let answer = session.call(change.verb.method, params).await?;
    let result: JobsResult = serde_json::from_value(answer.clone())
        .map_err(|error| Failure::new(exit::FAILURE, format!("bad reply from engine: {error}")))?;
    let skipped = result.skips.skipped.iter().map(|skip| skip.id.clone());
    let shown = shown(
        session,
        &jobs,
        result.ids.iter().cloned().chain(skipped).collect(),
    )
    .await;
    let find = |id: &str| jobs.iter().find(|job| job.id == id);
    for skip in &result.skips.skipped {
        report.skipped(&shown[&skip.id], find(&skip.id), skip);
    }
    for id in &result.ids {
        if let Some(job) = find(id) {
            report.done(job, &shown[id]);
        }
    }
    report.changed(result.changed_count);
    report.finish(change.is_json.then(|| answer.to_string()))
}

/// Each id as printed, at the length the engine gives after the command.
/// The change is made whatever that read does, so if it fails each id
/// prints at the length read while resolving it.
async fn shown(session: &mut Session, jobs: &[JobView], ids: Vec<String>) -> HashMap<String, String> {
    if let Ok(texts) = short_ids(session, &ids).await {
        return ids.into_iter().zip(texts).collect();
    }
    let before = |id: &String| {
        jobs.iter()
            .find(|job| job.id == *id)
            .map_or_else(|| id.clone(), printed)
    };
    ids.iter().map(|id| (id.clone(), before(id))).collect()
}
