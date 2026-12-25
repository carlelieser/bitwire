//! The engine link: find the engine, start it if absent (ARCHITECTURE §2),
//! and say hello. Errors are sentences the window shows as the cause on its
//! "couldn't start" screen.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bw_core::api::events::SubscribeParams;
use bw_core::api::job::{JobView, ListParams, MAX_PAGE};
use bw_core::api::{ClientInfo, Request};
use bw_rpc_client::start::{self as starting, Launcher, Turn, Wait};
use bw_rpc_client::{Client, ClientError, location, read_token};
use serde::Serialize;

use crate::call_failure::CallFailure;

mod clock;
mod distrust;
mod failure;
mod folders;
mod holder;
mod kept;
mod reach;
mod stop;

pub use bw_rpc_client::start::Pace;
pub use bw_rpc_client::start::Started;
pub use clock::TokioClock;
pub use failure::{Failure, Reason, Spawned};
pub use folders::Folders;
pub use kept::{Exit, Process, kept};
pub use reach::{Connect, Installed, Launch, Recorded, Spawn};
pub use stop::{EXIT_WITHIN, KILL_AFTER, Owned, Stopper, TERMINATE_AFTER, stop, stop_owned};

/// Between tries for an engine to stop listening.
const POLL: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub engine: String,
    pub api_version: u32,
    pub data_dir: PathBuf,
    /// The methods the engine serves this connection, as `api.hello` lists them.
    pub methods: Vec<String>,
}

pub fn data_dir() -> Option<PathBuf> {
    Folders::per_user().map(|folders| folders.data)
}

/// The engine binary installed beside this one; in a debug build, else the
/// one built with it, which a debug app bundle does not contain; else the
/// one on `PATH`.
pub fn engine_binary() -> PathBuf {
    let name = format!("bitwired{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(&name)));
    let built = option_env!("BITWIRE_PROFILE_DIR")
        .filter(|_| cfg!(debug_assertions))
        .map(|dir| Path::new(dir).join(&name));
    [beside, built]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

/// Connects to the engine for `folders`, starting `engine` if none listens.
pub async fn open(folders: &Folders, engine: &Path) -> Result<(Client, EngineInfo), Failure> {
    let (client, info, _) = open_owned(folders, engine).await?;
    Ok((client, info))
}

/// As [`open`], and the engine process too when this call started it.
pub async fn open_owned(
    folders: &Folders,
    engine: &Path,
) -> Result<(Client, EngineInfo, Option<Started>), Failure> {
    let installed = Installed {
        folders,
        engine,
        pace: Pace::default(),
    };
    open_through(&installed, &folders.data).await
}

/// As [`open_owned`], reaching the engine through `reach`. An engine that
/// closes the connection before it answers `api.hello` was on its way out
/// (ARCHITECTURE §2), so one is started as when none listens. So is one
/// whose client file is refused once the lock is seen free: no engine owns
/// that file, and the start replaces it (#565). While the lock is held,
/// the refusal stands.
pub async fn open_through(
    reach: &impl Launch,
    data_dir: &Path,
) -> Result<(Client, EngineInfo, Option<Started>), Failure> {
    match reach.connect().await {
        Ok(client) => match hello(data_dir, client).await {
            Ok((client, info)) => return Ok((client, info, None)),
            Err(Unwelcome::Gone(_)) => {}
            Err(failed) => return Err(String::from(failed).into()),
        },
        Err(error) => match distrust::distrusted(&error, data_dir) {
            Some(_) if distrust::is_left_file(&error) && !reach.is_lock_held() => {}
            Some(failure) => return Err(failure),
            None => {}
        },
    }
    let (client, process) = reach.start().await?;
    let (client, info) = hello(data_dir, client).await.map_err(String::from)?;
    Ok((client, info, process))
}

/// A second connection to a running engine that receives every event.
/// Calls and events use separate connections so a slow call never holds
/// events back.
pub async fn open_events(data_dir: &Path) -> Result<Client, String> {
    events_through(&Recorded(data_dir), data_dir).await
}

/// As [`open_events`], connecting through `reach`. An engine that closes
/// the connection before it answers `api.hello` is as unreachable as one
/// that does not listen.
pub async fn events_through(reach: &impl Connect, data_dir: &Path) -> Result<Client, String> {
    let unreachable =
        |error: &dyn std::fmt::Display| format!("Bitwire can't reach the engine for updates: {error}.");
    let client = reach.connect().await.map_err(|error| unreachable(&error))?;
    let (mut client, _) = hello(data_dir, client).await.map_err(|failed| match failed {
        Unwelcome::Gone(error) => unreachable(&error),
        failed @ Unwelcome::Failed(_) => failed.into(),
    })?;
    client
        .subscribe(&SubscribeParams::default())
        .await
        .map_err(|error| format!("The engine refused updates: {error}."))?;
    Ok(client)
}

/// Every job the engine knows, over a connection of its own; a failure as
/// the call met it, so a log line can name its kind.
pub async fn all_jobs(data_dir: &Path) -> Result<Vec<JobView>, CallFailure> {
    let client = location::connect(data_dir)
        .await
        .map_err(|error| CallFailure::from(ClientError::from(error)))?;
    let (mut client, _) = hello(data_dir, client).await?;
    let mut jobs = Vec::new();
    let mut params = ListParams {
        limit: Some(MAX_PAGE),
        ..ListParams::default()
    };
    loop {
        let page = client.job_list(&params).await.map_err(CallFailure::from)?;
        jobs.extend(page.jobs);
        params.cursor = page.next_cursor;
        if params.cursor.is_none() {
            return Ok(jobs);
        }
    }
}

/// Passes each notification to `deliver` until the connection closes.
pub async fn forward(mut events: Client, deliver: impl Fn(Request)) {
    while let Ok(notification) = events.notification().await {
        deliver(notification);
    }
}

/// Why `api.hello` opened no session.
enum Unwelcome {
    /// The connection closed or broke before the engine answered.
    Gone(ClientError),
    /// The sentence the window shows as the cause.
    Failed(String),
}

/// A connection the engine closed is as a call's; one that opened no
/// session, for want of a token or the engine's welcome, is not connected.
impl From<Unwelcome> for CallFailure {
    fn from(failed: Unwelcome) -> Self {
        match failed {
            Unwelcome::Gone(error) => Self::from(error),
            Unwelcome::Failed(_) => Self::NotConnected,
        }
    }
}

impl From<Unwelcome> for String {
    fn from(failed: Unwelcome) -> Self {
        match failed {
            Unwelcome::Gone(error) => format!("The engine closed the connection: {error}."),
            Unwelcome::Failed(cause) => cause,
        }
    }
}

async fn hello(data_dir: &Path, mut client: Client) -> Result<(Client, EngineInfo), Unwelcome> {
    let token = read_token(data_dir).map_err(|error| {
        let distrusted = distrust::distrusted(&error, data_dir).map(String::from);
        Unwelcome::Failed(
            distrusted.unwrap_or_else(|| format!("Bitwire can't read the engine's access token: {error}.")),
        )
    })?;
    let me = ClientInfo {
        name: "bitwire-desktop".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    };
    let hello = client.hello(&token, me).await.map_err(|error| match error {
        ClientError::Io(_) | ClientError::NotSent(_) => Unwelcome::Gone(error),
        refused => Unwelcome::Failed(format!("The engine refused the connection: {refused}.")),
    })?;
    let info = EngineInfo {
        engine: hello.engine,
        api_version: hello.version,
        data_dir: data_dir.to_owned(),
        methods: hello.methods,
    };
    Ok((client, info))
}

fn spawn(folders: &Folders, engine: &Path) -> Result<Spawned, String> {
    let launcher = Launcher {
        program: engine,
        data: &folders.data,
        config: &folders.config,
    };
    let started = launcher
        .spawn()
        .map_err(|error| format!("Bitwire can't start the engine: {error}."))?;
    Ok(Spawned::new(started))
}

/// Waits for the engine to listen where it records it does, reading the
/// record again at each try: the engine started rewrites it, as it does a
/// client file it finds refused, so one is waited out while that engine
/// runs. Each try first follows the engine started, as the CLI's does, and
/// the tries and the pause before a start again are the CLI's ([`Wait`]).
async fn start<S: Spawn + ?Sized>(
    installed: &Installed<'_, S>,
) -> Result<(Client, Option<Started>), Failure> {
    let Installed {
        folders,
        engine,
        pace,
    } = installed;
    let mut process = Some(engine.spawn(folders)?);
    let mut tries = Wait::new(*pace);
    while let Some(turn) = tries.next().await {
        process = match process {
            Some(running) => follow(running, folders, &mut tries)?,
            None if turn == Turn::StartAgain => Some(engine.spawn(folders)?),
            None => None,
        };
        match location::connect(&folders.data).await {
            Ok(client) => return Ok((client, process.and_then(|running| still_running(running.process)))),
            Err(error) if process.is_some() && distrust::is_left_file(&error) => {}
            Err(error) => distrust::distrusted(&error, &folders.data).map_or(Ok(()), Err)?,
        }
    }
    if let Some(running) = process {
        running.process.reap();
    }
    Err("The engine didn't start listening in time.".to_owned().into())
}

/// The engine started while it runs; none once it found the data folder
/// held, when the pause before a start again begins.
fn follow(mut running: Spawned, folders: &Folders, tries: &mut Wait) -> Result<Option<Spawned>, Failure> {
    match running.process.try_wait() {
        Ok(None) => Ok(Some(running)),
        Ok(Some(status)) if starting::is_started_again(status.code()) => {
            tries.pause();
            Ok(None)
        }
        Ok(Some(status)) => Err(running.failure(status, folders)),
        Err(error) => Err(format!("Bitwire lost track of the engine: {error}.").into()),
    }
}

/// The process, unless it already left: then another engine answered.
fn still_running(mut process: Started) -> Option<Started> {
    matches!(process.try_wait(), Ok(None)).then_some(process)
}
