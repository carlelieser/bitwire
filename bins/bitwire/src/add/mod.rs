mod combine;
mod duplicates;
mod header;
mod lines;
mod read;
pub(crate) mod send;
mod split;

use bw_core::api::add::AddResult;
use serde_json::json;

use crate::cli::{AddArgs, Duplicate};
use crate::connect::{Connect, Session};
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::folder;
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
    let directory = args.dir.as_deref().map(folder::directory).transpose()?;
    let mut session = ctx.connector.connect().await?;
    let mut options = json!({});
    if let Some(name) = &args.queue {
        options["queue"] = json!(queues::id_named(&mut session, name).await?);
    }
    if let Some(directory) = directory {
        options["directory"] = json!(directory);
    }
    if !args.header.is_empty() {
        options["headers"] = json!(header::options(&args.header)?);
    }
    if let Some(user) = &args.user {
        options["userAgent"] = json!(user);
    }
    if args.paused {
        options["start"] = json!("paused");
    }
    if args.private {
        options["private"] = json!(true);
    }
    let duplicate = on_duplicate(args, &mut session, console).await?;
    let shared = json!({ "options": options, "onDuplicate": duplicate });
    let sent = send::all(&mut session, ctx.connector, (rows, shared)).await;
    let show = Show {
        is_json: ctx.output.is_json,
        home: &console.home(),
    };
    printed(&mut session, sent, show).await
}

/// `--checksum` and `--name` are one file's.
fn rows(args: &AddArgs, console: &mut Console<'_>) -> Result<Rows, Failure> {
    let is_several = args.links.len() > 1;
    if args.checksum.is_some() && is_several {
        return Err(Failure::refused("--checksum is one file's, so it takes one link")
            .hint("add each link with its own checksum in a command of its own."));
    }
    if args.name.is_some() && is_several {
        return Err(Failure::refused("--name is one file's, so it takes one link")
            .hint("add each link with its own name in a command of its own."));
    }
    let keys = console.add_keys(args.links.len())?;
    let rows = args.links.iter().zip(keys).map(|(link, key)| {
        let mut row = json!({ "input": link, "key": key });
        if let Some(checksum) = &args.checksum {
            row["checksum"] = json!(checksum);
        }
        if let Some(name) = &args.name {
            row["name"] = json!(name);
        }
        (link.clone(), row)
    });
    Ok(rows.collect())
}

/// The duplicate question's choices, in `Console::choose`'s order.
const CHOICES: [&str; 3] = ["skip", "add again", "replace"];
const ANSWERS: [Duplicate; 3] = [Duplicate::Skip, Duplicate::Add, Duplicate::Replace];

/// What the call does with a link a download has: `--on-duplicate` when it
/// is given, else the question on a terminal when the probe finds one, else
/// skip. A probe that fails leaves skip standing; see `duplicates`.
async fn on_duplicate(
    args: &AddArgs,
    session: &mut Session,
    console: &mut Console<'_>,
) -> Result<&'static str, Failure> {
    if let Some(choice) = args.on_duplicate {
        return Ok(word(choice));
    }
    if !console.can_ask() {
        return Ok(word(Duplicate::Skip));
    }
    let found = duplicates::found(session, &args.links).await.unwrap_or(0);
    if found == 0 {
        return Ok(word(Duplicate::Skip));
    }
    let question = duplicates::question(found, args.links.len());
    let asked = console
        .choose(&question, &CHOICES)
        .map_err(|error| Failure::unwritten(&error))?;
    Ok(word(ANSWERS[asked]))
}

fn word(choice: Duplicate) -> &'static str {
    match choice {
        Duplicate::Skip => "skip",
        Duplicate::Add => "add",
        Duplicate::Replace => "replace",
    }
}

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
