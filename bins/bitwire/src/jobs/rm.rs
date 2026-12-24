//! `rm`: takes downloads off the list, keeping finished files or moving
//! them to the Trash, and deleting the partial data of the ones it
//! cancels. Finished and unfinished downloads go in separate calls, each
//! naming the group the person was asked about.

use bw_core::api::job::JobView;
use bw_core::api::remove::{RemoveResult, StateGroup};
use bw_core::api::select::{SkippedJob, Skips};
use bw_core::job::JobState;
use serde_json::{Value, json};

use super::{Named, REMOVE, Report, printed, resolve_all};
use crate::cli::RmArgs;
use crate::confirm;
use crate::connect::{Connect, Session};
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;

pub async fn run(
    args: &RmArgs,
    ctx: Ctx<'_, impl Connect>,
    console: &mut Console<'_>,
) -> Result<Printed, Failure> {
    confirm::require(console, args.yes, "remove downloads")?;
    let mut session = ctx.connector.connect().await?;
    let named = resolve_all(&mut session, &args.jobs).await?;
    if let Some(job) = named
        .jobs
        .iter()
        .find(|job| !is_finished(job))
        .filter(|_| !args.cancel)
    {
        return Err(unfinished(job));
    }
    if !named.jobs.is_empty() && !confirm::proceed(console, args.yes, &question(&named, args.trash))? {
        return Ok(Printed {
            notice: Some("Nothing removed.".to_owned()),
            ..Printed::default()
        });
    }
    let removed = remove(&mut session, &named, args.trash).await?;
    let json = ctx.output.is_json.then(|| removal_json(&removed).to_string());
    report(named, &removed).finish(json)
}

fn is_finished(job: &JobView) -> bool {
    job.state == JobState::Complete
}

fn unfinished(job: &JobView) -> Failure {
    Failure::new(exit::USAGE, format!("{} isn't finished", printed(job)))
        .hint("add --cancel to remove it and delete its partial data.")
}

fn count(n: usize) -> String {
    format!("{n} download{}", if n == 1 { "" } else { "s" })
}

fn question(named: &Named, is_trash: bool) -> String {
    let finished = named.jobs.iter().filter(|job| is_finished(job)).count();
    let unfinished = named.jobs.len() - finished;
    let mut parts = Vec::new();
    if finished > 0 {
        parts.push(
            if is_trash {
                "move finished files to the Trash"
            } else {
                "keep finished files"
            }
            .to_owned(),
        );
    }
    if unfinished > 0 {
        parts.push(format!("delete the partial data of {unfinished}"));
    }
    format!("Remove {}: {}?", count(named.jobs.len()), parts.join(", "))
}

/// The engine's answers, one per group, as one result.
async fn remove(session: &mut Session, named: &Named, is_trash: bool) -> Result<RemoveResult, Failure> {
    let mut total = RemoveResult {
        removed_count: 0,
        ids: Vec::new(),
        trashed_count: 0,
        skips: Skips::default(),
        data_kept: Vec::new(),
        data_kept_count: 0,
        undo: None,
    };
    for (group, is_group) in [(StateGroup::Finished, true), (StateGroup::Unfinished, false)] {
        let ids: Vec<&String> = named
            .jobs
            .iter()
            .filter(|job| is_finished(job) == is_group)
            .map(|job| &job.id)
            .collect();
        if ids.is_empty() {
            continue;
        }
        let mut params = json!({ "ids": ids, "expect": group });
        if is_trash {
            params["deleteData"] = json!(true);
        }
        if let Some(undo) = &total.undo {
            params["undo"] = json!(undo);
        }
        let answer = session.call("job.remove", params).await?;
        let part: RemoveResult = serde_json::from_value(answer)
            .map_err(|error| Failure::new(exit::FAILURE, format!("bad reply from engine: {error}")))?;
        add(&mut total, part);
    }
    Ok(total)
}

fn add(total: &mut RemoveResult, part: RemoveResult) {
    total.removed_count += part.removed_count;
    total.ids.extend(part.ids);
    total.trashed_count += part.trashed_count;
    total.skips.skipped_count += part.skips.skipped_count;
    total.skips.skipped.extend(part.skips.skipped);
    total.data_kept_count += part.data_kept_count;
    total.data_kept.extend(part.data_kept);
    total.undo = part.undo.or(total.undo.take());
}

fn removal_json(removed: &RemoveResult) -> Value {
    serde_json::to_value(removed).expect("a result is plain JSON")
}

/// A line per removed job in the order given, with the length its id had
/// before it went; a job whose data stays is told as a failure.
fn report(named: Named, removed: &RemoveResult) -> Report {
    let Named { jobs, failures } = named;
    let mut report = Report::new(REMOVE, jobs.len() + failures.len(), failures);
    let skips: &[SkippedJob] = &removed.skips.skipped;
    for job in &jobs {
        match skips.iter().find(|skip| skip.id == job.id) {
            Some(skip) => report.skipped(Some(job), skip),
            None if removed.data_kept.iter().any(|kept| kept.id == job.id) => report.kept(job),
            None if removed.ids.contains(&job.id) => report.done(job, &printed(job)),
            None => {}
        }
    }
    report
}
