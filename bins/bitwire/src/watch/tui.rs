//! The watch TUI: a full-screen view on a terminal. It reads the list and
//! the limit once, follows the engine's events for live rates and states,
//! refreshes at 4 Hz, and reaches out again when the engine goes away.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bw_core::api::ErrorKind;
use bw_core::api::job::{JobView, ListResult};
use bw_core::units::parse_size;
use bw_rpc_client::{ClientError, Event};
use crossterm::event::{self, KeyEvent};
use serde_json::{Value, json};
use tokio::sync::mpsc::Receiver;

use crate::connect::{Connect, Session};
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;
use crate::watch::{Pending, Watch, keys, screen};

/// The job events a watch follows; the engine always adds `events.resync`.
const KINDS: [&str; 5] = [
    "job.added",
    "job.updated",
    "job.removed",
    "job.state",
    "job.progress",
];

/// The screen refreshes this often, and a listless engine is asked again.
const TICK: Duration = Duration::from_millis(250);

/// How long the key reader waits between checks for its stop flag.
const POLL: Duration = Duration::from_millis(100);

/// What the view woke on.
enum Woke {
    Event(Box<Result<Event, ClientError>>),
    Tick,
    Key(Option<KeyEvent>),
}

/// What a key's action ended in, as far as the loop is concerned.
enum Reaction {
    Continue,
    Quit,
    Interrupt,
}

/// The engine connection and the state drawn from it.
struct View {
    session: Session,
    watch: Watch,
    subscription: Option<u64>,
    is_color: bool,
}

impl View {
    async fn open(ctx: &Ctx<'_, impl Connect>) -> Result<Self, Failure> {
        let mut session = ctx.connector.connect().await?;
        let watch = Watch::new(list(&mut session).await?, limit(&mut session).await?);
        let subscription = follow(&mut session).await;
        let is_color = ctx.output.layout.is_color;
        Ok(Self {
            session,
            watch,
            subscription,
            is_color,
        })
    }

    /// Draw and redraw until a key ends the view; the exit code it ends on.
    async fn run(
        &mut self,
        ctx: &Ctx<'_, impl Connect>,
        keys: &mut Receiver<KeyEvent>,
        console: &mut Console<'_>,
    ) -> Result<u8, Failure> {
        let mut dirty = true;
        let mut code = exit::SUCCESS;
        loop {
            let woke = tokio::select! {
                event = self.session.next_event(), if self.subscription.is_some() && !self.watch.disconnected => Woke::Event(Box::new(event)),
                _ = tokio::time::sleep(TICK) => Woke::Tick,
                key = keys.recv() => Woke::Key(key),
            };
            match woke {
                Woke::Event(result) => {
                    hear(*result, &mut self.watch);
                    dirty = true;
                }
                Woke::Tick => {
                    dirty |= tend(ctx, &mut self.session, &mut self.subscription, &mut self.watch).await?;
                }
                Woke::Key(None) => break,
                Woke::Key(Some(key)) => match respond(&mut self.watch, &mut self.session, key).await {
                    Reaction::Quit => {
                        code = exit::SUCCESS;
                        break;
                    }
                    Reaction::Interrupt => {
                        code = exit::INTERRUPTED;
                        break;
                    }
                    Reaction::Continue => dirty = true,
                },
            }
            if dirty {
                draw(&self.watch, self.is_color, console);
                dirty = false;
            }
        }
        Ok(code)
    }
}

pub async fn run(ctx: Ctx<'_, impl Connect>, console: &mut Console<'_>) -> Result<Printed, Failure> {
    enter(console)?;
    let outcome = looped(ctx, console).await;
    leave(console);
    outcome
}

async fn looped(ctx: Ctx<'_, impl Connect>, console: &mut Console<'_>) -> Result<Printed, Failure> {
    let mut view = View::open(&ctx).await?;
    let (mut keys, stop) = key_reader();
    let code = view.run(&ctx, &mut keys, console).await?;
    stop.store(true, Ordering::Relaxed);
    Ok(Printed {
        code,
        ..Default::default()
    })
}

/// An event's word on the state: its rates and views, or the engine away.
fn hear(result: Result<Event, ClientError>, watch: &mut Watch) {
    match result {
        Ok(event) => watch.apply(&event),
        Err(_) => watch.disconnected = true,
    }
}

/// A key's action: end on quit or interrupt, else reshape and maybe act.
async fn respond(watch: &mut Watch, session: &mut Session, key: KeyEvent) -> Reaction {
    match keys::action_of(&key, watch.mode) {
        keys::Action::Quit => Reaction::Quit,
        keys::Action::Interrupt => Reaction::Interrupt,
        action => {
            if let Some(pending) = watch.press(action) {
                act(session, pending).await;
            }
            Reaction::Continue
        }
    }
}

/// One tick: reach out again when the engine is away, or ask for the list
/// again when it sends no events. True when the screen should redraw.
async fn tend(
    ctx: &Ctx<'_, impl Connect>,
    session: &mut Session,
    subscription: &mut Option<u64>,
    watch: &mut Watch,
) -> Result<bool, Failure> {
    if watch.disconnected {
        return reach(ctx, session, subscription, watch).await;
    }
    if subscription.is_none() {
        watch.set_jobs(list(session).await?);
        return Ok(true);
    }
    Ok(false)
}

/// Try the engine again after it went away; stay away on a refusal.
async fn reach(
    ctx: &Ctx<'_, impl Connect>,
    session: &mut Session,
    subscription: &mut Option<u64>,
    watch: &mut Watch,
) -> Result<bool, Failure> {
    let Ok(reached) = ctx.connector.connect().await else {
        return Ok(false);
    };
    *session = reached;
    watch.set_jobs(list(session).await?);
    watch.limit = limit(session).await?;
    *subscription = follow(session).await;
    watch.disconnected = false;
    Ok(true)
}

/// The engine call a key asked for. Its answer is the engine's state, which
/// the next draw shows; a refusal leaves the job as it was.
async fn act(session: &mut Session, pending: Pending) {
    let params = json!({ "ids": [pending.id()] });
    let _ = session.call(pending.method(), params).await;
}

fn draw(watch: &Watch, is_color: bool, console: &mut Console<'_>) {
    let (columns, _) = crossterm::terminal::size().unwrap_or((80, 24));
    let lines = screen::render(watch, usize::from(columns), is_color);
    let frame = format!("\x1b[2J\x1b[H{}\n\x1b[H", lines.join("\n"));
    let _ = console.progress(&frame);
}

/// The list as the engine holds it, every job.
async fn list(session: &mut Session) -> Result<Vec<JobView>, Failure> {
    let params = json!({ "fields": "withPrefix" });
    let listed: ListResult = session.call_as("job.list", params).await?;
    Ok(listed.jobs)
}

/// The global download limit, for the header.
async fn limit(session: &mut Session) -> Result<Option<u64>, Failure> {
    let settings = session.call("settings.get", Value::Null).await?;
    Ok(settings["limits.download"].as_str().and_then(parse_size))
}

/// Follow the job events; an engine from before events follows none.
async fn follow(session: &mut Session) -> Option<u64> {
    match session.subscribe(&KINDS).await {
        Ok(subscribed) => Some(subscribed.subscription),
        Err(ClientError::Rpc(refused)) if refused.kind() == Some(ErrorKind::MethodNotFound) => None,
        Err(_) => None,
    }
}

/// A thread reading the terminal's keys, so the view can await them beside
/// the engine's events. It ends when told to, or when its end is closed.
fn key_reader() -> (Receiver<KeyEvent>, Arc<AtomicBool>) {
    let (sender, receiver) = tokio::sync::mpsc::channel::<KeyEvent>(64);
    let stop = Arc::new(AtomicBool::new(false));
    let watching = Arc::clone(&stop);
    std::thread::spawn(move || {
        while !watching.load(Ordering::Relaxed) {
            if !event::poll(POLL).unwrap_or(false) {
                continue;
            }
            match event::read() {
                Ok(event::Event::Key(key)) => {
                    if sender.blocking_send(key).is_err() {
                        break;
                    }
                }
                // Mouse, focus, and resize change nothing the view acts on.
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });
    (receiver, stop)
}

/// Raw mode and the alternate screen, so the view owns the terminal and the
/// person's shell comes back when it ends.
fn enter(console: &mut Console<'_>) -> Result<(), Failure> {
    crossterm::terminal::enable_raw_mode().map_err(|error| {
        Failure::new(
            exit::FAILURE,
            format!("the terminal can't take raw input: {error}"),
        )
    })?;
    console
        .progress("\x1b[?1049h\x1b[?25l")
        .map_err(|error| Failure::unwritten(&error))
}

/// The shell as it was: the cursor and the screen back, raw mode off.
fn leave(console: &mut Console<'_>) {
    let _ = console.progress("\x1b[?25h\x1b[?1049l");
    let _ = crossterm::terminal::disable_raw_mode();
}
