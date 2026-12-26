//! `get`: a download added and followed until it is done or fails, its
//! progress on one line, and the command ending with the job's own status.
//! An engine with no events to subscribe to is asked for the job's view
//! every 5 s instead.

mod add;
mod line;
mod report;
mod watch;

use bw_core::api::ErrorKind;
use bw_core::api::job::{JobState, JobView};
use bw_rpc_client::ClientError;
use serde_json::json;

use crate::cli::GetArgs;
use crate::connect::{Connect, Session};
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;

use self::add::added;
use self::report::Place;
use self::watch::Watch;

/// The event kinds a download is followed by.
const KINDS: [&str; 2] = ["job.progress", "job.state"];

pub async fn run(
    args: &GetArgs,
    ctx: Ctx<'_, impl Connect>,
    console: &mut Console<'_>,
) -> Result<Printed, Failure> {
    let mut interrupt = Interrupt::start();
    let mut session = ctx.connector.connect().await?;
    if interrupt.is_fired() {
        return Ok(cancelled(ctx.output.is_json));
    }
    let id = added(&mut session, ctx.connector, args, console).await?;
    let home = console.home();
    let subscription = match session.subscribe(&KINDS).await {
        Ok(subscribed) => Some(subscribed.subscription),
        // An engine from before events is asked for the job's view instead.
        Err(ClientError::Rpc(refused)) if refused.kind() == Some(ErrorKind::MethodNotFound) => None,
        Err(error) => return Err(error.into()),
    };
    let view = view_of(&mut session, &id).await?;
    let mut watch = Watch {
        session: &mut session,
        id,
        subscription,
        output: ctx.output,
        place: Place::new(args.output.as_deref(), &home),
        keep_partial: args.keep_partial,
        view,
        rate: 0,
        drawn: false,
    };
    if is_over(watch.view.state) {
        return watch.ended(console).await;
    }
    watch.redraw(console)?;
    watch.looped(interrupt, console).await
}

/// The command as an interruption ends it.
fn cancelled(is_json: bool) -> Printed {
    Printed {
        code: exit::INTERRUPTED,
        out: if is_json {
            String::new()
        } else {
            "Cancelled.".to_owned()
        },
        ..Default::default()
    }
}

fn is_over(state: JobState) -> bool {
    matches!(state, JobState::Complete | JobState::Failed)
}

async fn view_of(session: &mut Session, id: &str) -> Result<JobView, Failure> {
    let params = json!({ "id": id });
    Ok(session.call_as("job.get", params).await?)
}

/// Ctrl-C, caught once and kept, so the command can cancel its download.
/// It is caught from the first poll, before anything is added.
struct Interrupt {
    received: tokio::sync::mpsc::Receiver<()>,
}

impl Interrupt {
    fn start() -> Self {
        let (sender, received) = tokio::sync::mpsc::channel(1);
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                let _ = sender.send(()).await;
            }
        });
        Self { received }
    }

    /// True when Ctrl-C came before the download was added.
    fn is_fired(&mut self) -> bool {
        matches!(self.received.try_recv(), Ok(()))
    }
}
