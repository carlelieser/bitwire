//! `bitwire add`: one `job.add` for the links named, each row with its own
//! add key, and a line for each download it added or skipped (FEATURES
//! F-5.2, ARCHITECTURE §10.2).

mod lines;
mod send;

use std::path::Path;

use bw_core::api::add::AddResult;
use serde_json::{Value, json};

use crate::cli::{AddArgs, Duplicate};
use crate::connect::{Connect, Session};
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;
use crate::queues;

use self::send::{Rows, Sent};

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
    let sent = send::all(&mut session, ctx.connector, (rows, shared)).await?;
    printed(&mut session, sent, ctx.output.is_json).await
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

async fn printed(session: &mut Session, sent: Sent, is_json: bool) -> Result<Printed, Failure> {
    let Sent {
        answer,
        failures,
        total,
    } = sent;
    let out = match &answer {
        None => String::new(),
        Some(answer) if is_json => answer.to_string(),
        Some(answer) => lines::of(session, &decoded(answer)?).await?,
    };
    if failures.is_empty() {
        return Ok(out.into());
    }
    if total == 1 {
        return Err(failures.into_iter().next().expect("a failure"));
    }
    let added = answer
        .as_ref()
        .map_or(Ok(0), |answer| decoded(answer).map(|result| added(&result)))?;
    Ok(Printed {
        out,
        errors: failures,
        notice: Some(format!("Added {added} of {total}.")),
        code: exit::FAILURE,
        ended: None,
    })
}

fn decoded(answer: &Value) -> Result<AddResult, Failure> {
    serde_json::from_value(answer.clone())
        .map_err(|error| Failure::new(exit::FAILURE, format!("bad reply from engine: {error}")))
}

/// The downloads this add made, counting those a resent row found made.
fn added(result: &AddResult) -> usize {
    result.ids.len() + result.same_add.len()
}
