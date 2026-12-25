//! `bitwire limit`: the speed limits, and setting or clearing one
//! (FEATURES F-5.2). The engine's own limit goes through
//! `engine.setLimits`, a queue's through `queue.update`.

use bw_core::api::queue::QueueView;
use bw_core::bandwidth::RATES;
use bw_core::units::parse_size;
use serde_json::{Value, json};

use crate::cli::LimitArgs;
use crate::connect::{Connect, Session};
use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;
use crate::queues;
use crate::table::{Align, Cell, Column, Table};
use crate::units::{Unread, iec, parse_rate};

/// Bytes per second, or `None` for no limit.
type Limit = Option<u64>;

pub async fn run(args: &LimitArgs, ctx: Ctx<'_, impl Connect>) -> Result<Printed, Failure> {
    let wanted = args.rate.as_deref().map(parse).transpose()?;
    let mut session = ctx.connector.connect().await?;
    let queue = match &args.queue {
        Some(name) => Some(queues::id_named(&mut session, name).await?),
        None => None,
    };
    match wanted {
        Some(limit) => set(&mut session, queue, limit, ctx.output.is_json).await,
        None => show(&mut session, queue, ctx).await,
    }
}

fn parse(text: &str) -> Result<Limit, Failure> {
    if text.eq_ignore_ascii_case("off") {
        return Ok(None);
    }
    match parse_rate(text) {
        Ok(0) => Err(
            Failure::new(exit::USAGE, "a limit of 0 would stop every download")
                .hint("use 'bitwire limit off' to remove the limit, or 'bitwire pause' to stop downloads."),
        ),
        Ok(bytes) if bytes <= *RATES.end() => Ok(Some(bytes)),
        Ok(_) | Err(Unread::TooLarge) => Err(out_of_range(text)),
        Err(Unread::Bits { fix }) => {
            Err(not_a_speed(text).hint(format!("Bitwire's speeds are in bytes: use {fix}, or off.")))
        }
        Err(Unread::BelowOneByte) => Err(Failure::new(exit::USAGE, format!("'{text}' is below 1 B/s"))
            .hint("give at least 1 B/s, or off to remove the limit.")),
        Err(Unread::NotASpeed) => {
            Err(not_a_speed(text).hint("give a number with a unit per second, such as 5M or 512Ki, or off."))
        }
    }
}

fn not_a_speed(text: &str) -> Failure {
    Failure::new(exit::USAGE, format!("'{text}' is not a speed"))
}

/// More than any limit can be (`bw_core::bandwidth::RATES`).
fn out_of_range(text: &str) -> Failure {
    let most = RATES.end() / 1_000_000_000;
    Failure::new(exit::USAGE, format!("'{text}' is out of range"))
        .hint(format!("give a speed of at most {most} GB/s, or off."))
}

fn speed(limit: Limit) -> String {
    limit.map_or_else(|| "unlimited".to_owned(), |bytes| format!("{}/s", iec(bytes)))
}

async fn set(
    session: &mut Session,
    queue: Option<String>,
    limit: Limit,
    is_json: bool,
) -> Result<Printed, Failure> {
    let (method, params) = match &queue {
        Some(id) => ("queue.update", json!({ "id": id, "downloadLimit": limit })),
        None => ("engine.setLimits", json!({ "download": limit })),
    };
    let answer = session.call(method, params).await?;
    if is_json {
        return Ok(answer.to_string().into());
    }
    let of = match &queue {
        Some(_) => format!(" of queue {}", answer["name"].as_str().unwrap_or_default()),
        None => String::new(),
    };
    Ok(match limit {
        Some(_) => format!("Limit{of} set to {}", speed(limit)),
        None => format!("Limit{of} removed"),
    }
    .into())
}

async fn show(
    session: &mut Session,
    queue: Option<String>,
    ctx: Ctx<'_, impl Connect>,
) -> Result<Printed, Failure> {
    let listed = queues::list(session).await?;
    let queues: Vec<&QueueView> = listed
        .iter()
        .filter(|each| queue.as_ref().is_none_or(|id| *id == each.id))
        .collect();
    let download = match queue {
        Some(_) => None,
        None => Some(engine_limit(session).await?),
    };
    if ctx.output.is_json {
        return Ok(document(download, &queues).to_string().into());
    }
    let columns = ["LIMIT", "SPEED"].map(|title| Column {
        title,
        align: Align::Left,
    });
    let mut table = Table::new(columns.into(), 0);
    if let Some(download) = download {
        table.push(vec![Cell::plain("all downloads"), Cell::plain(speed(download))]);
    }
    for each in &queues {
        let name = format!("queue {}", each.name);
        table.push(vec![Cell::plain(name), Cell::plain(speed(each.download_limit))]);
    }
    Ok(table.render(ctx.output.layout).into())
}

/// The engine's limit, from the setting that holds it.
async fn engine_limit(session: &mut Session) -> Result<Limit, Failure> {
    let settings = session.call("settings.get", Value::Null).await?;
    Ok(settings["limits.download"].as_str().and_then(parse_size))
}

/// The CLI's own document: the engine's limit, `null` for none, and the
/// queues as `queue.list` gives them (`api/cli/limit.json`). With
/// `--queue`, only that queue, and no engine limit.
fn document(download: Option<Limit>, queues: &[&QueueView]) -> Value {
    match download {
        Some(download) => json!({ "download": download, "queues": queues }),
        None => json!({ "queues": queues }),
    }
}
