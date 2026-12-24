//! `pause`, `resume` and `retry`: one `job.*` call for every job named.

use bw_core::api::job::JobsResult;
use serde_json::{Value, json};

use super::{Named, Report, Verb, resolve_all};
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
    for skip in &result.skips.skipped {
        report.skipped(jobs.iter().find(|job| job.id == skip.id), skip);
    }
    let shown = short_ids(session, &result.ids).await?;
    for (id, text) in result.ids.iter().zip(&shown) {
        if let Some(job) = jobs.iter().find(|job| job.id == *id) {
            report.done(job, text);
        }
    }
    report.finish(change.is_json.then(|| answer.to_string()))
}
