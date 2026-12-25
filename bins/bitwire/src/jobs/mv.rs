//! `mv`: to another queue, to the first or last place of a queue, or just
//! before another download.

use serde_json::{Value, json};

use super::control::{Change, apply};
use super::{MOVE, resolve_all};
use crate::cli::MvArgs;
use crate::connect::{Connect, Session};
use crate::console::Printed;
use crate::failure::Failure;
use crate::output::Ctx;
use crate::queues;
use crate::reference::resolve;

pub async fn run(args: &MvArgs, ctx: Ctx<'_, impl Connect>) -> Result<Printed, Failure> {
    let mut session = ctx.connector.connect().await?;
    let extra = place(&mut session, args).await?;
    let named = resolve_all(&mut session, &args.jobs).await?;
    let change = Change {
        verb: MOVE,
        extra,
        is_json: ctx.output.is_json,
    };
    apply(&mut session, named, change).await
}

/// What `job.move` is told besides the ids.
async fn place(session: &mut Session, args: &MvArgs) -> Result<Value, Failure> {
    let mut place = json!({});
    if let Some(name) = &args.queue {
        place["queue"] = json!(queues::id_named(session, name).await?);
    }
    if let Some(job) = &args.before {
        place["before"] = json!(resolve(session, job).await?);
    }
    if args.first {
        place["to"] = json!("top");
    }
    if args.last {
        place["to"] = json!("bottom");
    }
    Ok(place)
}
