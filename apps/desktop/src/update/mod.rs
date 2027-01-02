//! Updates of the app and the engine as one: looked for in the background,
//! downloaded ahead, and installed when the user asks or on the next start
//! (ARCHITECTURE §15 "Updates").

mod kept;
pub mod progress;
pub mod release;

pub use kept::{Installation, Kept, KeptPackage, Taken, install_kept, install_taken, take_checked};

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use bw_core::api::settings::UpdateChannel;
use bw_private::CheckedFolder;
use progress::Progress;
use release::Package;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use crate::{link, session};
use release::ProxyChoice;
use serde_json::{Value, json};

const UPDATE_STATUS: &str = "update-status";
const TICK: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);
const DAMAGED: &str = "The downloaded update was damaged. Check again.";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Status {
    #[default]
    Idle,
    /// This build has no key to check updates with.
    Unavailable,
    Checking,
    UpToDate,
    Downloading {
        version: String,
        received: u64,
        /// Unknown when the server did not say.
        total: Option<u64>,
    },
    Ready {
        version: String,
        notes: Option<String>,
        release_url: String,
    },
    Failed {
        cause: String,
    },
}

#[derive(Default)]
pub struct Updates {
    status: Mutex<Status>,
    last: Mutex<Option<Check>>,
    /// Taken before the session lock, so neither waits on the other (#461).
    turn: tokio::sync::Mutex<()>,
}

pub type Turn<'a> = tokio::sync::MutexGuard<'a, ()>;

impl Updates {
    pub fn try_turn(&self) -> Option<Turn<'_>> {
        self.turn.try_lock().ok()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Check {
    pub at: Instant,
    pub channel: UpdateChannel,
    pub has_failed: bool,
}

pub fn is_due(last: Option<Check>, channel: UpdateChannel, now: Instant) -> bool {
    last.is_none_or(|last| {
        let wait = if last.has_failed { RETRY_AFTER } else { CHECK_EVERY };
        last.channel != channel || now.duration_since(last.at) >= wait
    })
}

pub fn start(app: &AppHandle) {
    if !release::is_configured(app) {
        set(app, Status::Unavailable);
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(TICK).await;
            // Without an engine there are no settings; the next tick asks again.
            let Ok(settings) = session::settings(&app).await else {
                continue;
            };
            let last = *lock(&app.state::<Updates>().last);
            if settings.update.check && is_due(last, settings.update.channel, Instant::now()) {
                check(&app, settings.update.channel).await;
            }
        }
    });
}

#[tauri::command]
pub fn update_status(updates: State<'_, Updates>) -> Status {
    lock(&updates.status).clone()
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<(), String> {
    if release::is_configured(&app) {
        let settings = session::settings(&app)
            .await
            .map_err(|failure| failure.to_string())?;
        check(&app, settings.update.channel).await;
    }
    Ok(())
}

/// Comes back only when the update failed.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    install(&app, &KeptPackage).await
}

pub async fn install<R: Runtime>(app: &AppHandle<R>, kept: &impl Kept<R>) -> Result<(), String> {
    let updates = app.state::<Updates>();
    // Turn first, then the session in `update_from`.
    let _turn = updates.turn.lock().await;
    match session::update_from(app, kept).await {
        Installation::Installed => Ok(()),
        Installation::NothingKept | Installation::NotNewer => {
            forget_ready(app);
            Ok(())
        }
        Installation::Damaged => Err(failed(app, DAMAGED.into())),
        Installation::Failed(cause) => Err(failed(app, cause)),
    }
}

/// Only Ready is dropped; any other status is still true, Failed above all.
fn forget_ready<R: Runtime>(app: &AppHandle<R>) {
    let is_ready = matches!(*lock(&app.state::<Updates>().status), Status::Ready { .. });
    if is_ready {
        set(app, Status::Idle);
    }
}

pub fn failed<R: Runtime>(app: &AppHandle<R>, cause: String) -> String {
    set(app, Status::Failed { cause: cause.clone() });
    cause
}

async fn check(app: &AppHandle, channel: UpdateChannel) {
    let updates = app.state::<Updates>();
    // Never the session lock here; another check or install has the answer soon.
    let Some(_turn) = updates.try_turn() else {
        return;
    };
    set(app, Status::Checking);
    let found = fetch(app, channel).await;
    *lock(&updates.last) = Some(Check {
        at: Instant::now(),
        channel,
        has_failed: found.is_err(),
    });
    set(
        app,
        match found {
            Ok(Some(Found { version, notes })) => Status::Ready {
                release_url: format!("{}/releases/tag/v{version}", env!("CARGO_PKG_REPOSITORY")),
                notes: notes.filter(|notes| !notes.trim().is_empty()),
                version,
            },
            Ok(None) => Status::UpToDate,
            Err(cause) => Status::Failed { cause },
        },
    );
}

/// Asks the engine which proxy applies to the feed, so the check and the
/// download follow Bitwire's proxy setting (#322).
async fn resolve_proxy(app: &AppHandle, feed: &url::Url) -> Result<ProxyChoice, String> {
    let answer = session::request(app, "proxy.resolveFor", json!({ "url": feed.as_str() }))
        .await
        .map_err(|failure| failure.to_string())?;
    match answer.get("kind").and_then(Value::as_str) {
        Some("direct") => Ok(ProxyChoice::Direct),
        Some("manual") => {
            let kind = answer["type"]
                .as_str()
                .ok_or("Bitwire can't check for updates through the proxy: the engine gave no proxy type.")?;
            let host = answer["host"]
                .as_str()
                .ok_or("Bitwire can't check for updates through the proxy: the engine gave no proxy host.")?;
            let port = answer["port"]
                .as_u64()
                .and_then(|port| u16::try_from(port).ok())
                .ok_or("Bitwire can't check for updates through the proxy: the engine gave no proxy port.")?;
            let user = answer.get("user").and_then(Value::as_str);
            let password = answer.get("password").and_then(Value::as_str);
            release::proxy_url(kind, host, port, user, password).map(ProxyChoice::Through)
        }
        Some("unusable") => Err("Bitwire can't check for updates through the proxy: it isn't set up.".into()),
        _ => Err(
            "Bitwire can't check for updates through the proxy: the engine gave an unknown answer.".into(),
        ),
    }
}

pub struct Found {
    pub version: String,
    pub notes: Option<String>,
}

async fn fetch(app: &AppHandle, channel: UpdateChannel) -> Result<Option<Found>, String> {
    let data_dir = link::data_dir().ok_or("Bitwire can't find a folder for its data.")?;
    // Nothing is read or removed in a data folder that does not pass the
    // shell's own check.
    let data =
        CheckedFolder::open(&data_dir).map_err(|refusal| cannot_keep(&std::io::Error::from(refusal)))?;
    let feed = release::feed_url(app, channel)?;
    let proxy = resolve_proxy(app, &feed).await?;
    let Some(update) = release::find(app, channel, proxy).await? else {
        // A kept one was withdrawn, or is from the other channel.
        release::discard(&data).map_err(|error| cannot_keep(&error))?;
        return Ok(None);
    };
    let version = update.version.clone();
    if let Ok(kept) = Package::restore(app, &data) {
        if kept.version() == version {
            return Ok(Some(Found {
                notes: kept.notes(),
                version,
            }));
        }
    }
    drop(data);
    downloading(
        app,
        &version,
        Progress {
            received: 0,
            total: None,
        },
    );
    let package = release::download(update, |progress| downloading(app, &version, progress)).await?;
    let notes = package.notes();
    package.save(&data_dir).map_err(|error| cannot_keep(&error))?;
    Ok(Some(Found { notes, version }))
}

fn downloading(app: &AppHandle, version: &str, progress: Progress) {
    let Progress { received, total } = progress;
    let version = version.to_owned();
    set(
        app,
        Status::Downloading {
            version,
            received,
            total,
        },
    );
}

fn cannot_keep(error: &std::io::Error) -> String {
    format!("Bitwire can't store the update: {error}.")
}

pub fn set<R: Runtime>(app: &AppHandle<R>, status: Status) {
    lock(&app.state::<Updates>().status).clone_from(&status);
    // An emit fails only when no window is left to hear it.
    drop(app.emit(UPDATE_STATUS, status));
}

/// Nothing leaves these values half changed, so a panic elsewhere while they
/// were held is no reason to stop.
fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}
