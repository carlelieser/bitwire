//! `bitwire show`: one download in sections, or the `job.get` answer
//! (FEATURES F-5.2).

mod log;
mod sections;

use bw_core::api::job::JobView;
use serde_json::{Value, json};

use self::log::Extent;
use crate::cli::ShowArgs;
use crate::connect::{Connect, Session};
use crate::console::Printed;
use crate::failure::Failure;
use crate::output::Output;
use crate::prefix::short_ids;
use crate::queues;
use crate::reference::resolve;

/// What the sections read besides the job's own fields.
const INCLUDE: [&str; 3] = ["connections", "request", "log"];

pub async fn run(args: &ShowArgs, output: Output, connector: &impl Connect) -> Result<Printed, Failure> {
    let mut session = connector.connect().await?;
    let id = resolve(&mut session, &args.job).await?;
    let answer = session
        .call("job.get", json!({ "id": id, "include": INCLUDE }))
        .await?;
    if output.is_json {
        return Ok(answer.to_string().into());
    }
    let job = decode(answer)?;
    let extent = if args.log { Extent::Full } else { Extent::Tail };
    let text = sections::text(&job, &context(&mut session, &job).await?, extent);
    Ok(text.into())
}

fn decode(answer: Value) -> Result<JobView, Failure> {
    serde_json::from_value(answer)
        .map_err(|error| Failure::new(crate::exit::FAILURE, format!("bad reply from engine: {error}")))
}

/// The names the sections print beside what the job holds.
async fn context(session: &mut Session, job: &JobView) -> Result<sections::Context, Failure> {
    let queue = queues::names(session)
        .await?
        .into_iter()
        .find(|(id, _)| *id == job.queue)
        .map_or_else(|| job.queue.clone(), |(_, name)| name);
    let id = short_ids(session, std::slice::from_ref(&job.id)).await?.remove(0);
    Ok(sections::Context { id, queue })
}
