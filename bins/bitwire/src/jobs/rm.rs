//! `rm`: takes downloads off the list, keeping finished files or moving
//! them to the Trash, and deleting the partial data of the ones it
//! cancels. Finished and unfinished downloads go in separate calls, each
//! naming the group the person was asked about.

use bw_core::api::job::JobView;
use bw_core::api::remove::{RemoveResult, StateGroup};
use bw_core::api::select::{SkippedJob, Skips};
use bw_core::job::JobState;
use serde_json::json;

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
        let unmatched = Printed {
            errors: named.failures,
            ..Printed::default()
        };
        return Ok(unmatched.ended_by(unfinished(job)));
    }
    let is_asked = !(args.yes || named.jobs.is_empty());
    if is_asked && !ask(console, &named, args.trash)? {
        return Ok(declined(&named.failures));
    }
    let (removed, ended) = remove(&mut session, &named, args.trash).await?;
    let json = ctx.output.is_json.then(|| removal_json(&removed)).transpose()?;
    let mut report = report(named, &removed);
    if is_asked {
        report.told();
    }
    let printed = report.finish(json)?;
    Ok(match ended {
        Some(failure) => printed.ended_by(failure),
        None => printed,
    })
}

fn is_finished(job: &JobView) -> bool {
    job.state == JobState::Complete
}

fn unfinished(job: &JobView) -> Failure {
    Failure::new(exit::USAGE, format!("{} isn't finished", printed(job)))
        .hint("add --cancel to remove it and delete its partial data.")
}

/// Tells the references that named nothing, then asks about the jobs
/// they did name.
fn ask(console: &mut Console<'_>, named: &Named, is_trash: bool) -> Result<bool, Failure> {
    for failure in &named.failures {
        console.failure(failure);
    }
    confirm::proceed(console, false, &question(named, is_trash))
}

/// A "no": nothing removed, and the status of the references that failed.
fn declined(failures: &[Failure]) -> Printed {
    let code = match failures {
        [] => exit::SUCCESS,
        [first, rest @ ..] if rest.iter().all(|failure| failure.code == first.code) => first.code,
        _ => exit::FAILURE,
    };
    Printed {
        notice: Some("Nothing removed.".to_owned()),
        code,
        ..Printed::default()
    }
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

/// The engine's answers, one per group, as one result. A call that fails
/// after one was answered ends the command once what that one removed is
/// told: its failure comes with the result so far.
async fn remove(
    session: &mut Session,
    named: &Named,
    is_trash: bool,
) -> Result<(RemoveResult, Option<Failure>), Failure> {
    let mut total = empty();
    let mut is_answered = false;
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
        match call(session, params).await {
            Ok(part) => add(&mut total, part),
            Err(failure) if is_answered => return Ok((total, Some(failure))),
            Err(failure) => return Err(failure),
        }
        is_answered = true;
    }
    Ok((total, None))
}

fn empty() -> RemoveResult {
    RemoveResult {
        removed_count: 0,
        ids: Vec::new(),
        trashed_count: 0,
        skips: Skips::default(),
        data_kept: Vec::new(),
        data_kept_count: 0,
        undo: None,
    }
}

async fn call(session: &mut Session, params: serde_json::Value) -> Result<RemoveResult, Failure> {
    let answer = session.call("job.remove", params).await?;
    serde_json::from_value(answer)
        .map_err(|error| Failure::new(exit::FAILURE, format!("bad reply from engine: {error}")))
}

/// Counts add up and lists follow in call order; `undo` is the last call's
/// that has one, as each call joins the one before.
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

fn removal_json(removed: &RemoveResult) -> Result<String, Failure> {
    serde_json::to_string(removed).map_err(|error| {
        Failure::new(
            exit::FAILURE,
            format!("Bitwire can't write the removal as JSON: {error}"),
        )
    })
}

/// A line per removed job in the order given, with the length its id had
/// before it went; a job whose data stays is told as a failure.
fn report(named: Named, removed: &RemoveResult) -> Report {
    let Named { jobs, failures } = named;
    let mut report = Report::new(REMOVE, jobs.len() + failures.len(), failures);
    let skips: &[SkippedJob] = &removed.skips.skipped;
    for job in &jobs {
        match skips.iter().find(|skip| skip.id == job.id) {
            Some(skip) => report.skipped(&printed(job), Some(job), skip),
            None if removed.data_kept.iter().any(|kept| kept.id == job.id) => report.kept(job),
            None if removed.ids.contains(&job.id) => report.done(job, &printed(job)),
            None => {}
        }
    }
    report.changed(removed.removed_count);
    report
}
