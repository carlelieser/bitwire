//! Updates of the app and the engine as one: looked for in the background,
//! downloaded ahead, and installed when the user asks or on the next start
//! (ARCHITECTURE §15 "Updates").

mod kept;
pub mod progress;
pub mod release;

pub use kept::{Installation, Kept, KeptPackage, Taken};

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use bw_core::api::settings::UpdateChannel;
use bw_private::CheckedFolder;
use progress::Progress;
use release::Package;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use crate::{link, session};

/// The [`Status`], told to every window when it changes.
const UPDATE_STATUS: &str = "update-status";
/// How often to see whether a check is due.
const TICK: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);
/// What a kept update that failed its check is called.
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
    /// Downloaded; installs when asked, or on the next start.
    Ready {
        version: String,
    },
    Failed {
        cause: String,
    },
}

#[derive(Default)]
pub struct Updates {
    status: Mutex<Status>,
    last: Mutex<Option<Check>>,
    /// Held by the one check or install that may run.
    turn: tokio::sync::Mutex<()>,
}

/// A finished check.
#[derive(Clone, Copy, Debug)]
pub struct Check {
    pub at: Instant,
    pub channel: UpdateChannel,
    pub has_failed: bool,
}

/// Whether to look again: never looked, looked elsewhere, or long ago.
pub fn is_due(last: Option<Check>, channel: UpdateChannel, now: Instant) -> bool {
    last.is_none_or(|last| {
        let wait = if last.has_failed { RETRY_AFTER } else { CHECK_EVERY };
        last.channel != channel || now.duration_since(last.at) >= wait
    })
}

/// Checks by itself while `update.check` is on, until the app ends.
pub fn start(app: &AppHandle) {
    if !release::is_configured(app) {
        set(app, Status::Unavailable);
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(TICK).await;
            // Without an engine there are no settings to go by; the next
            // tick asks again.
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

/// **Check now**; what it finds shows in the status.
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

/// **Restart to update**. Comes back only when the update failed.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    install(&app, &KeptPackage).await
}

/// **Restart to update** with the update `kept` keeps.
pub async fn install<R: Runtime>(app: &AppHandle<R>, kept: &impl Kept<R>) -> Result<(), String> {
    let updates = app.state::<Updates>();
    let _turn = updates.turn.lock().await;
    match session::update_from(app, kept).await {
        Installation::Installed => Ok(()),
        Installation::NothingKept => {
            forget_ready(app);
            Ok(())
        }
        Installation::Damaged => Err(failed(app, DAMAGED.into())),
        Installation::Failed(cause) => Err(failed(app, cause)),
    }
}

/// Nothing is ready when nothing was kept, so **Restart to update** gives
/// way to **Check now**; any other status is still true and stays.
fn forget_ready<R: Runtime>(app: &AppHandle<R>) {
    let is_ready = matches!(*lock(&app.state::<Updates>().status), Status::Ready { .. });
    if is_ready {
        set(app, Status::Idle);
    }
}

/// Installs the update kept from an earlier check beside the engine's data
/// in `data_dir`, then starts the app again. Returns when there was none,
/// or it failed. The engine must have no session with this app.
pub async fn install_kept<R: Runtime>(app: &AppHandle<R>, data_dir: &Path) -> Result<(), String> {
    match take_kept(app, data_dir)? {
        Some(package) => {
            link::stop(data_dir).await.map_err(|cause| failed(app, cause))?;
            install_taken(app, package).await
        }
        None => Ok(()),
    }
}

/// Takes the update kept from an earlier check beside the engine's data in
/// `data_dir` out of its folder; `None` when there is none, or it is
/// damaged, or it is no newer than this app. Nothing is stopped. In a data
/// folder that is not there yet, or does not pass the shell's own check,
/// nothing is read or removed (A-160 S-1).
pub fn take_kept<R: Runtime>(app: &AppHandle<R>, data_dir: &Path) -> Result<Option<Package>, String> {
    Ok(match take_checked(app, data_dir)? {
        Taken::Package(package) => Some(package),
        Taken::Nothing | Taken::Damaged => None,
    })
}

/// As [`take_kept`], telling an update that was kept and failed its check
/// from none kept.
pub fn take_checked<R: Runtime>(app: &AppHandle<R>, data_dir: &Path) -> Result<Taken<Package>, String> {
    let Ok(data) = CheckedFolder::open(data_dir) else {
        return Ok(Taken::Nothing);
    };
    let is_kept = release::is_kept(&data);
    let package = Package::restore(app, &data);
    // One try only: a package that fails must not do so on every start.
    release::discard(&data).map_err(|error| cannot_keep(&error))?;
    Ok(match package {
        Some(package) => Taken::Package(package),
        None if is_kept => Taken::Damaged,
        None => Taken::Nothing,
    })
}

/// Installs `package`, then starts the app again; returns only when it
/// failed. The engine must have stopped first, so its files can change and
/// its jobs resume from their checkpoints.
pub async fn install_taken<R: Runtime>(app: &AppHandle<R>, package: Package) -> Result<(), String> {
    // It unpacks, and may wait for the user to allow it.
    let installed = tauri::async_runtime::spawn_blocking(move || package.install())
        .await
        .map_err(|error| format!("The update failed: {error}."))
        .and_then(|unpacked| unpacked);
    installed.map_err(|cause| failed(app, cause))?;
    app.restart()
}

/// Shows that the install failed for `cause`, and gives `cause` back.
pub fn failed<R: Runtime>(app: &AppHandle<R>, cause: String) -> String {
    set(app, Status::Failed { cause: cause.clone() });
    cause
}

async fn check(app: &AppHandle, channel: UpdateChannel) {
    let updates = app.state::<Updates>();
    // Another check or an install has the answer soon.
    let Ok(_turn) = updates.turn.try_lock() else {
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
            Ok(Some(version)) => Status::Ready { version },
            Ok(None) => Status::UpToDate,
            Err(cause) => Status::Failed { cause },
        },
    );
}

/// Leaves the channel's newer release, if it has one, ready to install, and
/// returns its version.
async fn fetch(app: &AppHandle, channel: UpdateChannel) -> Result<Option<String>, String> {
    let data_dir = link::data_dir().ok_or("Bitwire can't find a folder for its data.")?;
    // Nothing is read or removed in a data folder that does not pass the
    // shell's own check (A-160 S-1).
    let data =
        CheckedFolder::open(&data_dir).map_err(|refusal| cannot_keep(&std::io::Error::from(refusal)))?;
    let Some(update) = release::find(app, channel).await? else {
        // A kept one was withdrawn, or is from the other channel.
        release::discard(&data).map_err(|error| cannot_keep(&error))?;
        return Ok(None);
    };
    let version = update.version.clone();
    if Package::restore(app, &data).is_some_and(|kept| kept.version() == version) {
        return Ok(Some(version));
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
    package.save(&data_dir).map_err(|error| cannot_keep(&error))?;
    Ok(Some(version))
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

/// Shows `status` in every window, and keeps it for those that open later.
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
