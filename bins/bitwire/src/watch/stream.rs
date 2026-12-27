//! `watch --json`: the live view as NDJSON. The list as it stands comes
//! first, then each event as the engine sent it; an engine from before
//! events is asked for the list again every tick instead.

use std::time::Duration;

use bw_core::api::ErrorKind;
use bw_core::api::job::ListResult;
use bw_rpc_client::{ClientError, Event};
use serde::Serialize;
use serde_json::json;

use crate::connect::{Connect, Session};
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;

/// The job events a watch follows; the engine always adds `events.resync`.
const KINDS: [&str; 5] = [
    "job.added",
    "job.updated",
    "job.removed",
    "job.state",
    "job.progress",
];

/// How often an engine with no events is asked for the list again.
const TICK: Duration = Duration::from_millis(250);

/// What the stream woke on.
enum Heard {
    Event(Box<Event>),
    Tick,
    Cancelled,
}

/// What the stream carries between events: the list it last sent, whether to
/// hush, and whether the engine sends events at all.
struct Feed {
    listed: ListResult,
    quiet: bool,
    has_subscription: bool,
}

pub async fn run(ctx: Ctx<'_, impl Connect>, console: &mut Console<'_>) -> Result<Printed, Failure> {
    let mut interrupt = Interrupt::start();
    let mut session = ctx.connector.connect().await?;
    if interrupt.is_fired() {
        return Ok(cancelled());
    }
    let listed = list(&mut session).await?;
    emit(&listed, ctx.output.is_quiet, console)?;
    let subscription = match session.subscribe(&KINDS).await {
        Ok(subscribed) => Some(subscribed.subscription),
        // An engine from before events is asked for the list instead.
        Err(ClientError::Rpc(refused)) if refused.kind() == Some(ErrorKind::MethodNotFound) => None,
        Err(error) => return Err(error.into()),
    };
    let mut feed = Feed {
        listed,
        quiet: ctx.output.is_quiet,
        has_subscription: subscription.is_some(),
    };
    looped(&mut session, &mut feed, &mut interrupt, console).await
}

async fn looped(
    session: &mut Session,
    feed: &mut Feed,
    interrupt: &mut Interrupt,
    console: &mut Console<'_>,
) -> Result<Printed, Failure> {
    loop {
        let heard = tokio::select! {
            event = session.next_event(), if feed.has_subscription => Heard::Event(Box::new(event?)),
            _ = tokio::time::sleep(TICK), if !feed.has_subscription => Heard::Tick,
            _ = interrupt.received.recv() => Heard::Cancelled,
        };
        match heard {
            Heard::Cancelled => return Ok(cancelled()),
            Heard::Tick => refetch(session, feed, console).await?,
            Heard::Event(event) => stream_event(*event, session, feed, console).await?,
        }
    }
}

/// An engine with no events: send the list again once it changes.
async fn refetch(session: &mut Session, feed: &mut Feed, console: &mut Console<'_>) -> Result<(), Failure> {
    let next = list(session).await?;
    if same(&next, &feed.listed) {
        return Ok(());
    }
    feed.listed = next;
    emit(&feed.listed, feed.quiet, console)
}

/// One event as its own NDJSON line; a resync is the list read again.
async fn stream_event(
    event: Event,
    session: &mut Session,
    feed: &mut Feed,
    console: &mut Console<'_>,
) -> Result<(), Failure> {
    match event {
        Event::JobAdded(e) => line(&e, feed.quiet, console),
        Event::JobUpdated(e) => line(&e, feed.quiet, console),
        Event::JobRemoved(e) => line(&e, feed.quiet, console),
        Event::JobState(e) => line(&*e, feed.quiet, console),
        Event::JobProgress(e) => line(&e, feed.quiet, console),
        Event::Resync(_) => {
            feed.listed = list(session).await?;
            emit(&feed.listed, feed.quiet, console)
        }
    }
}

async fn list(session: &mut Session) -> Result<ListResult, Failure> {
    let params = json!({ "fields": "withPrefix" });
    Ok(session.call_as("job.list", params).await?)
}

fn same(next: &ListResult, held: &ListResult) -> bool {
    serde_json::to_value(next).is_ok_and(|next| serde_json::to_value(held).is_ok_and(|held| next == held))
}

fn emit(listed: &ListResult, quiet: bool, console: &mut Console<'_>) -> Result<(), Failure> {
    let document = serde_json::to_value(listed).expect("a list is plain JSON");
    write(&document.to_string(), quiet, console)
}

fn line<T: Serialize>(value: &T, quiet: bool, console: &mut Console<'_>) -> Result<(), Failure> {
    let document =
        serde_json::to_value(value).map_err(|error| Failure::new(exit::FAILURE, error.to_string()))?;
    write(&document.to_string(), quiet, console)
}

fn write(text: &str, quiet: bool, console: &mut Console<'_>) -> Result<(), Failure> {
    if quiet {
        return Ok(());
    }
    console.result(text).map_err(|error| Failure::unwritten(&error))
}

/// The stream as an interruption ends it: nothing more streamed, exit 130.
fn cancelled() -> Printed {
    Printed {
        code: exit::INTERRUPTED,
        ..Default::default()
    }
}

/// Ctrl-C, caught once and kept, so the stream can end on it.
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

    /// True when Ctrl-C came before anything was read.
    fn is_fired(&mut self) -> bool {
        matches!(self.received.try_recv(), Ok(()))
    }
}
