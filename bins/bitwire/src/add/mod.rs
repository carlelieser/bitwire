//! `bitwire add`: the links named, each row with its own add key, sent in
//! as many `job.add` calls as they need, and a line for each download it
//! added or skipped (FEATURES F-5.2, ARCHITECTURE §10.2).

mod combine;
mod lines;
mod read;
mod send;
mod split;

use std::path::Path;

use bw_core::api::add::AddResult;
use serde_json::json;

use crate::cli::{AddArgs, Duplicate};
use crate::connect::{Connect, Session};
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::home::Home;
use crate::output::Ctx;
use crate::queues;

use self::lines::Told;
use self::send::{Answered, Rows, Sent};

pub async fn run(
    args: &AddArgs,
    ctx: Ctx<'_, impl Connect>,
    console: &mut Console<'_>,
) -> Result<Printed, Failure> {
    let rows = rows(args, console)?;
    let directory = args.dir.as_deref().map(directory).transpose()?;
    let mut session = ctx.connector.connect().await?;
    let mut options = json!({});
    if let Some(name) = &args.queue {
        options["queue"] = json!(queues::id_named(&mut session, name).await?);
    }
    if let Some(directory) = directory {
        options["directory"] = json!(directory);
    }
    let shared = json!({ "options": options, "onDuplicate": on_duplicate(args.on_duplicate) });
    let sent = send::all(&mut session, ctx.connector, (rows, shared)).await;
    let show = Show {
        is_json: ctx.output.is_json,
        home: &console.home(),
    };
    printed(&mut session, sent, show).await
}

/// One row per link, each with its key; `--checksum` is one file's.
fn rows(args: &AddArgs, console: &mut Console<'_>) -> Result<Rows, Failure> {
    if args.checksum.is_some() && args.links.len() > 1 {
        return Err(Failure::refused("--checksum is one file's, so it takes one link")
            .hint("add each link with its own checksum in a command of its own."));
    }
    let keys = console.add_keys(args.links.len())?;
    let rows = args.links.iter().zip(keys).map(|(link, key)| {
        let mut row = json!({ "input": link, "key": key });
        if let Some(checksum) = &args.checksum {
            row["checksum"] = json!(checksum);
        }
        (link.clone(), row)
    });
    Ok(rows.collect())
}

/// The folder as the engine takes it: absolute, from where the command runs.
fn directory(path: &Path) -> Result<String, Failure> {
    let absolute = std::path::absolute(path).map_err(|error| {
        Failure::refused(format!(
            "Bitwire can't read the folder {}: {error}",
            path.display()
        ))
    })?;
    absolute.to_str().map(str::to_owned).ok_or_else(|| {
        Failure::refused(format!(
            "Bitwire can't send the folder {}: its name is not UTF-8",
            absolute.display()
        ))
    })
}

/// Off a terminal `--on-duplicate` decides, and skip when it is left out.
fn on_duplicate(choice: Option<Duplicate>) -> &'static str {
    match choice.unwrap_or(Duplicate::Skip) {
        Duplicate::Skip => "skip",
        Duplicate::Add => "add",
        Duplicate::Replace => "replace",
    }
}

/// How the result is written.
struct Show<'a> {
    is_json: bool,
    home: &'a Home,
}

/// What the calls printed and ended as. With one link, its failure is the
/// command's own; with several, each failed link is an `error:` line, a
/// call that failed outright comes after the lines of those before it, and
/// the summary follows.
async fn printed(session: &mut Session, sent: Sent, show: Show<'_>) -> Result<Printed, Failure> {
    let Sent {
        answers,
        mut failures,
        ended,
        total,
    } = sent;
    let ended = match ended {
        Some(failure) if answers.is_empty() && failures.is_empty() => return Err(failure),
        other => other,
    };
    if total == 1 && !failures.is_empty() {
        return Err(failures.remove(0));
    }
    let results = answers
        .iter()
        .map(|answered| combine::decoded(&answered.answer))
        .collect::<Result<Vec<_>, _>>()?;
    let told = told(session, (&answers, &results), &show).await?;
    let mut notes = told.notes;
    if !failures.is_empty() || ended.is_some() {
        notes.push(summary(&results, total));
    }
    Ok(report(told.out, notes, (failures, ended)))
}

/// The result: what `--json` prints, or the lines.
async fn told(
    session: &mut Session,
    (answers, results): (&[Answered], &[AddResult]),
    show: &Show<'_>,
) -> Result<Told, Failure> {
    if show.is_json {
        return Ok(Told {
            out: combine::document(answers)?,
            notes: Vec::new(),
        });
    }
    Ok(lines::of(session, results, show.home).await)
}

fn report(out: String, notes: Vec<String>, (failures, ended): (Vec<Failure>, Option<Failure>)) -> Printed {
    let printed = Printed {
        out,
        code: if failures.is_empty() {
            exit::SUCCESS
        } else {
            exit::FAILURE
        },
        errors: failures,
        notice: (!notes.is_empty()).then(|| notes.join("\n")),
        ended: None,
    };
    match ended {
        Some(failure) => printed.ended_by(failure),
        None => printed,
    }
}

/// `Added 1 of 3 (1 already in downloads).`
fn summary(results: &[AddResult], total: usize) -> String {
    let added: u64 = results.iter().map(made).sum();
    let skipped: u64 = results.iter().map(|result| result.skipped_count).sum();
    let apart = if skipped > 0 {
        format!(" ({skipped} already in downloads)")
    } else {
        String::new()
    };
    format!("Added {added} of {total}{apart}.")
}

/// The downloads a call made, counting those a row sent again found made.
/// An engine from before `addedCount` listed every one in `jobs`.
fn made(result: &AddResult) -> u64 {
    let is_before_counts = result.added_count == 0 && result.ids.is_empty();
    let added = if is_before_counts {
        u64::try_from(result.jobs.len()).unwrap_or(u64::MAX)
    } else {
        result.added_count
    };
    added + u64::try_from(result.same_add.len()).unwrap_or(u64::MAX)
}
