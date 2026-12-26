//! One subcommand per `queue.*` method, each naming its queue by name, in
//! either case, as everywhere.

mod args;
mod rows;

use std::path::Path;

use bw_core::api::queue::{QueueListResult, QueueView};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::confirm;
use crate::connect::Connect;
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::folder;
use crate::home::Home;
use crate::output::Ctx;
use crate::queues;

pub use self::args::QueueCommand;
use self::args::{QueueArgs, QueueCreateArgs, QueueMoveArgs, QueueRmArgs, QueueSetArgs};

/// `queue.pause` and `queue.resume`: the method, and the word the line
/// starts with.
struct Change {
    method: &'static str,
    done: &'static str,
}

const PAUSE: Change = Change {
    method: "queue.pause",
    done: "Paused",
};
const RESUME: Change = Change {
    method: "queue.resume",
    done: "Resumed",
};

pub async fn run(
    command: Option<&QueueCommand>,
    ctx: Ctx<'_, impl Connect>,
    console: &mut Console<'_>,
) -> Result<Printed, Failure> {
    match command {
        None | Some(QueueCommand::Ls) => ls(ctx, console).await,
        Some(QueueCommand::Create(args)) => create(args, ctx).await,
        Some(QueueCommand::Set(args)) => set(args, ctx, console).await,
        Some(QueueCommand::Rm(args)) => rm(args, ctx, console).await,
        Some(QueueCommand::Move(args)) => move_queue(args, ctx).await,
        Some(QueueCommand::Pause(args)) => changed(PAUSE, args, ctx).await,
        Some(QueueCommand::Resume(args)) => changed(RESUME, args, ctx).await,
    }
}

async fn ls(ctx: Ctx<'_, impl Connect>, console: &mut Console<'_>) -> Result<Printed, Failure> {
    let mut session = ctx.connector.connect().await?;
    let answer = session.call("queue.list", Value::Null).await?;
    if ctx.output.is_json {
        return Ok(answer.to_string().into());
    }
    let listed: QueueListResult = decoded(&answer)?;
    Ok(rows::table(&listed.queues, &console.home())
        .render(ctx.output.layout)
        .into())
}

async fn create(args: &QueueCreateArgs, ctx: Ctx<'_, impl Connect>) -> Result<Printed, Failure> {
    let directory = args.dir.as_deref().map(folder::directory).transpose()?;
    let mut session = ctx.connector.connect().await?;
    let mut params = json!({ "name": args.name, "maxActive": args.at_once });
    if let Some(directory) = directory {
        params["directory"] = json!(directory);
    }
    let answer = session.call("queue.create", params).await?;
    if ctx.output.is_json {
        return Ok(answer.to_string().into());
    }
    let queue = decoded::<QueueView>(&answer)?;
    Ok(format!("Created {}", queue.name).into())
}

async fn set(
    args: &QueueSetArgs,
    ctx: Ctx<'_, impl Connect>,
    console: &mut Console<'_>,
) -> Result<Printed, Failure> {
    let directory = given_folder(args)?;
    let mut session = ctx.connector.connect().await?;
    let queues = queues::list(&mut session).await?;
    let found = queues::find(&queues, &args.name)?;
    let params = changes(args, found, &directory);
    let answer = session.call("queue.update", params).await?;
    if ctx.output.is_json {
        return Ok(answer.to_string().into());
    }
    let after = decoded::<QueueView>(&answer)?;
    let shown = shown_folder(&directory, &console.home());
    let mut told = Vec::new();
    told.extend(renamed(args, &found.name, &after.name));
    told.extend(counted(args, &after.name));
    told.extend(folded(args, &after.name, shown.as_deref()));
    Ok(told.join("\n").into())
}

/// `--dir` left out keeps the folder, `--dir ''` clears it, and a folder
/// given is read as the engine takes it.
fn given_folder(args: &QueueSetArgs) -> Result<Option<Option<String>>, Failure> {
    match &args.dir {
        None => Ok(None),
        Some(dir) if dir.is_empty() => Ok(Some(None)),
        Some(dir) => Ok(Some(Some(folder::directory(Path::new(dir))?))),
    }
}

fn changes(args: &QueueSetArgs, found: &QueueView, directory: &Option<Option<String>>) -> Value {
    let mut params = json!({ "id": found.id });
    if let Some(name) = &args.new_name {
        params["name"] = json!(name);
    }
    if let Some(count) = args.at_once {
        params["maxActive"] = json!(count);
    }
    match directory {
        Some(Some(folder)) => {
            params["directory"] = json!(folder);
        }
        Some(None) => {
            params["directory"] = json!(null);
        }
        None => {}
    }
    params
}

fn renamed(args: &QueueSetArgs, before: &str, after: &str) -> Option<String> {
    args.new_name
        .as_ref()
        .map(|_| format!("Renamed {before} to {after}"))
}

fn counted(args: &QueueSetArgs, name: &str) -> Option<String> {
    args.at_once.map(|count| format!("Set {name} to {count} at once"))
}

fn folded(args: &QueueSetArgs, name: &str, folder: Option<&str>) -> Option<String> {
    args.dir.as_ref()?;
    Some(format!(
        "Set {name}'s folder to {}",
        folder.unwrap_or("the default one")
    ))
}

/// The folder a line shows: `~`-written when given, `None` when cleared.
fn shown_folder(directory: &Option<Option<String>>, home: &Home) -> Option<String> {
    match directory {
        Some(Some(folder)) => Some(home.shown(folder)),
        _ => None,
    }
}

async fn rm(
    args: &QueueRmArgs,
    ctx: Ctx<'_, impl Connect>,
    console: &mut Console<'_>,
) -> Result<Printed, Failure> {
    confirm::require(console, args.yes, "delete a queue")?;
    let mut session = ctx.connector.connect().await?;
    let queues = queues::list(&mut session).await?;
    let found = queues::find(&queues, &args.name)?;
    if found.is_default {
        return Err(Failure::refused("the default queue cannot be removed"));
    }
    if !args.yes && !ask(console, found, &queues)? {
        return Ok(declined());
    }
    let answer = session.call("queue.remove", json!({ "id": found.id })).await?;
    if ctx.output.is_json {
        return Ok(answer.to_string().into());
    }
    Ok(format!("Deleted {}", found.name).into())
}

fn ask(console: &mut Console<'_>, found: &QueueView, queues: &[QueueView]) -> Result<bool, Failure> {
    let default = queues.iter().find(|queue| queue.is_default);
    let name = default.map_or_else(|| "Default".to_owned(), |queue| queue.name.clone());
    let question = format!(
        "Delete queue {}? Its downloads move to the {name} queue.",
        found.name
    );
    confirm::proceed(console, false, &question)
}

fn declined() -> Printed {
    Printed {
        notice: Some("Nothing deleted.".to_owned()),
        ..Printed::default()
    }
}

async fn move_queue(args: &QueueMoveArgs, ctx: Ctx<'_, impl Connect>) -> Result<Printed, Failure> {
    let mut session = ctx.connector.connect().await?;
    let queues = queues::list(&mut session).await?;
    let found = queues::find(&queues, &args.name)?;
    let params = placement(args, found, &queues)?;
    let answer = session.call("queue.move", params).await?;
    if ctx.output.is_json {
        return Ok(answer.to_string().into());
    }
    Ok(format!("Moved {}", found.name).into())
}

/// One place is given, as the group requires; the engine refuses what the
/// order cannot hold, such as a queue before the default one.
fn placement(args: &QueueMoveArgs, found: &QueueView, queues: &[QueueView]) -> Result<Value, Failure> {
    let mut params = json!({ "id": found.id });
    if let Some(name) = &args.before {
        let placed = queues::find(queues, name)?;
        params["before"] = json!(placed.id);
    }
    if args.first {
        params["to"] = json!("top");
    }
    if args.last {
        params["to"] = json!("bottom");
    }
    Ok(params)
}

async fn changed(change: Change, args: &QueueArgs, ctx: Ctx<'_, impl Connect>) -> Result<Printed, Failure> {
    let mut session = ctx.connector.connect().await?;
    let id = queues::id_named(&mut session, &args.name).await?;
    let answer = session.call(change.method, json!({ "id": id })).await?;
    if ctx.output.is_json {
        return Ok(answer.to_string().into());
    }
    let queue = decoded::<QueueView>(&answer)?;
    Ok(format!("{} {}", change.done, queue.name).into())
}

fn decoded<T: DeserializeOwned>(answer: &Value) -> Result<T, Failure> {
    serde_json::from_value(answer.clone())
        .map_err(|error| Failure::new(exit::FAILURE, format!("bad reply from engine: {error}")))
}
