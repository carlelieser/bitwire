//! The engine link: find the engine, start it if absent (ARCHITECTURE §2),
//! and say hello. Errors are sentences the window shows as the cause on its
//! "couldn't start" screen.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use bw_core::api::events::SubscribeParams;
use bw_core::api::job::{JobView, ListParams, MAX_PAGE};
use bw_core::api::{ClientInfo, Request};
use bw_core::paths::{self, Endpoint};
use bw_rpc_client::{Client, ClientError, read_token};
use serde::Serialize;

/// How long a freshly started engine may take to listen.
const START_TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(100);
/// How long an engine asked to stop may take to save its work; one this shell
/// started is killed after that.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(10);
/// Between tries while another engine still holds the data folder.
const RESPAWN: Duration = Duration::from_millis(500);
/// `bitwired` exits with this when another engine holds the data folder.
const ALREADY_RUNNING: i32 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub engine: String,
    pub api_version: u32,
    pub data_dir: PathBuf,
}

/// `BITWIRE_DATA_DIR` overrides the per-user location, as `bitwired --data-dir` does.
pub fn data_dir() -> Option<PathBuf> {
    match std::env::var_os("BITWIRE_DATA_DIR") {
        Some(dir) => Some(PathBuf::from(dir)),
        None => dirs::data_local_dir().map(|base| paths::data_dir(&base)),
    }
}

/// The engine binary installed beside this one, else the one on `PATH`.
pub fn engine_binary() -> PathBuf {
    let name = format!("bitwired{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(&name)))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

/// Connects to the engine for `data_dir`, starting `engine` if none listens.
pub async fn open(data_dir: &Path, engine: &Path) -> Result<(Client, EngineInfo), String> {
    let (client, info, _) = open_owned(data_dir, engine).await?;
    Ok((client, info))
}

/// As [`open`], and the engine process too when this call started it.
pub async fn open_owned(
    data_dir: &Path,
    engine: &Path,
) -> Result<(Client, EngineInfo, Option<Child>), String> {
    let endpoint = endpoint(data_dir);
    let (client, process) = match Client::connect(&endpoint).await {
        Ok(client) => (client, None),
        Err(_) => start(data_dir, &endpoint, engine).await?,
    };
    let (client, info) = hello(data_dir, client).await?;
    Ok((client, info, process))
}

/// Stops the engine for `data_dir`, if one listens, and waits until it no
/// longer does.
pub async fn stop(data_dir: &Path) -> Result<(), String> {
    stop_owned(data_dir, None, STOP_TIMEOUT).await
}

/// As [`stop`]. An engine process this shell started that is still running
/// after `grace` is killed, listening or not.
pub async fn stop_owned(data_dir: &Path, process: Option<&mut Child>, grace: Duration) -> Result<(), String> {
    let endpoint = endpoint(data_dir);
    let asked = ask_to_stop(data_dir, &endpoint).await;
    let Some(process) = process else {
        asked?;
        return wait_until_unreachable(&endpoint, grace).await;
    };
    // A refusal or silence is what a stuck engine does; the kill answers it.
    wait_or_kill(process, grace).await?;
    wait_until_unreachable(&endpoint, grace).await
}

async fn ask_to_stop(data_dir: &Path, endpoint: &Endpoint) -> Result<(), String> {
    let Ok(client) = Client::connect(endpoint).await else {
        return Ok(());
    };
    let (mut client, _) = hello(data_dir, client).await?;
    client
        .engine_shutdown()
        .await
        .map_err(|error| format!("The engine refused to stop: {error}."))
}

async fn wait_until_unreachable(endpoint: &Endpoint, grace: Duration) -> Result<(), String> {
    let deadline = Instant::now() + grace;
    while Client::connect(endpoint).await.is_ok() {
        if Instant::now() > deadline {
            return Err("The engine didn't stop in time.".into());
        }
        tokio::time::sleep(POLL).await;
    }
    Ok(())
}

async fn wait_or_kill(process: &mut Child, grace: Duration) -> Result<(), String> {
    let lost = |error: std::io::Error| format!("Bitwire lost track of the engine: {error}.");
    let deadline = Instant::now() + grace;
    while Instant::now() <= deadline {
        if process.try_wait().map_err(lost)?.is_some() {
            return Ok(());
        }
        tokio::time::sleep(POLL).await;
    }
    process.kill().map_err(lost)?;
    process.wait().map(drop).map_err(lost)
}

/// A second connection to a running engine that receives every event.
/// Calls and events use separate connections so a slow call never holds
/// events back.
pub async fn open_events(data_dir: &Path) -> Result<Client, String> {
    let client = Client::connect(&endpoint(data_dir))
        .await
        .map_err(|error| format!("Bitwire can't reach the engine for updates: {error}."))?;
    let (mut client, _) = hello(data_dir, client).await?;
    client
        .subscribe(&SubscribeParams::default())
        .await
        .map_err(|error| format!("The engine refused updates: {error}."))?;
    Ok(client)
}

/// Every job the engine knows, over a connection of its own.
pub async fn all_jobs(data_dir: &Path) -> Result<Vec<JobView>, String> {
    let refused = |error: ClientError| format!("Bitwire can't read the downloads: {error}.");
    let client = Client::connect(&endpoint(data_dir))
        .await
        .map_err(|error| refused(error.into()))?;
    let (mut client, _) = hello(data_dir, client).await?;
    let mut jobs = Vec::new();
    let mut params = ListParams {
        limit: Some(MAX_PAGE),
        ..ListParams::default()
    };
    loop {
        let page = client.job_list(&params).await.map_err(refused)?;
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

fn endpoint(data_dir: &Path) -> Endpoint {
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    paths::endpoint(data_dir, runtime_dir.as_deref())
}

async fn hello(data_dir: &Path, mut client: Client) -> Result<(Client, EngineInfo), String> {
    let token = read_token(data_dir)
        .map_err(|error| format!("Bitwire can't read the engine's access token: {error}."))?;
    let me = ClientInfo {
        name: "bitwire-desktop".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    };
    let hello = client
        .hello(&token, me)
        .await
        .map_err(|error| format!("The engine refused the connection: {error}."))?;
    let info = EngineInfo {
        engine: hello.engine,
        api_version: hello.version,
        data_dir: data_dir.to_owned(),
    };
    Ok((client, info))
}

fn spawn(data_dir: &Path, engine: &Path) -> Result<Child, String> {
    let mut command = Command::new(engine);
    command
        .arg("--data-dir")
        .arg(data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_console(&mut command);
    command
        .spawn()
        .map_err(|error| format!("Bitwire can't start the engine at {}: {error}.", engine.display()))
}

async fn start(
    data_dir: &Path,
    endpoint: &Endpoint,
    engine: &Path,
) -> Result<(Client, Option<Child>), String> {
    let mut child = spawn(data_dir, engine)?;
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if let Ok(client) = Client::connect(endpoint).await {
            return Ok((client, still_running(child)));
        }
        match child.try_wait() {
            // Another engine has the data folder: either one that is still
            // starting, or one on its way out. Only a new try can tell.
            Ok(Some(status)) if status.code() == Some(ALREADY_RUNNING) => {
                tokio::time::sleep(RESPAWN).await;
                child = spawn(data_dir, engine)?;
            }
            Ok(Some(status)) => {
                return Err(format!("The engine stopped while starting ({status})."));
            }
            Err(error) => return Err(format!("Bitwire lost track of the engine: {error}.")),
            _ => tokio::time::sleep(POLL).await,
        }
    }
    Err("The engine didn't start listening in time.".into())
}

/// The process, unless it already left: then another engine answered.
fn still_running(mut process: Child) -> Option<Child> {
    matches!(process.try_wait(), Ok(None)).then_some(process)
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_command: &mut Command) {}
