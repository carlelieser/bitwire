//! Finding a newer release in its channel's feed, downloading it, and
//! keeping it until it is installed. Every package must carry a signature by
//! the project's key that names its version (ARCHITECTURE §15 "Updates").

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use bw_core::api::settings::UpdateChannel;
use bw_rpc_client::location::CheckedFolder;
use serde_json::Value;
use tauri::{AppHandle, Runtime, Url};
use tauri_plugin_updater::{Error, Update, Updater, UpdaterExt};

use super::progress::{Meter, Progress};

/// Stands for the channel in the configured feed address.
const CHANNEL: &str = "{{channel}}";
/// How long the server may stay silent.
const SILENCE: Duration = Duration::from_secs(30);
/// The feed entry of the kept package, written last: without it there is none.
const RELEASE_FILE: &str = "release.json";
const PACKAGE_FILE: &str = "package";
/// The folder of the kept package, in the data folder.
pub const FOLDER: &str = "updates";

/// A downloaded release whose signature checks out.
pub struct Package {
    update: Update,
    bytes: Vec<u8>,
}

/// Whether this build has a key to check updates with; without one it can't
/// update.
pub fn is_configured<R: Runtime>(app: &AppHandle<R>) -> bool {
    config(app)["pubkey"].as_str().is_some_and(|key| !key.is_empty())
}

/// The release `channel` offers, if it is newer than this app.
pub async fn find<R: Runtime>(app: &AppHandle<R>, channel: UpdateChannel) -> Result<Option<Update>, String> {
    updater(app, channel)
        .map_err(|error| explain(&error))?
        .check()
        .await
        .map_err(|error| explain(&error))
}

/// Downloads the package, telling `report` as it comes.
pub async fn download(update: Update, mut report: impl FnMut(Progress)) -> Result<Package, String> {
    let mut meter = Meter::default();
    let bytes = update
        .download(
            |chunk, total| {
                if let Some(progress) = meter.add(chunk, total) {
                    report(progress);
                }
            },
            || (),
        )
        .await
        .map_err(|error| explain(&error))?;
    Ok(Package { update, bytes })
}

impl Package {
    pub fn version(&self) -> &str {
        &self.update.version
    }

    /// Keeps the package in [`FOLDER`] of the data folder `data_dir`, in
    /// place of any other, once the data folder passes the shell's own
    /// check, and only through its checked handle (ARCHITECTURE §9.1,
    /// #489). The data folder is the engine's to make: when it is not there
    /// yet, or does not pass, nothing is kept.
    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        let data = CheckedFolder::open(data_dir)?;
        discard(&data_dir.join(FOLDER))?;
        let folder = data.folder(FOLDER)?;
        write_new(&folder, PACKAGE_FILE, &self.bytes)?;
        write_new(&folder, RELEASE_FILE, self.update.raw_json.to_string().as_bytes())
    }

    /// The package kept in `folder`; `None` when there is none, or it is
    /// damaged, or it is no newer than this app.
    pub fn restore<R: Runtime>(app: &AppHandle<R>, folder: &Path) -> Option<Self> {
        let release = std::fs::read(folder.join(RELEASE_FILE)).ok()?;
        let release = serde_json::from_slice(&release).ok()?;
        let bytes = std::fs::read(folder.join(PACKAGE_FILE)).ok()?;
        // Any channel will do: a kept release is not looked up again.
        let updater = updater(app, UpdateChannel::Stable).ok()?;
        let update = updater.restore_update(release).ok()??;
        update.verify(&bytes).ok()?;
        Some(Self { update, bytes })
    }

    /// Replaces the installed app. On Windows the installer takes over and
    /// this process ends; elsewhere the new version runs from the next start.
    pub fn install(&self) -> Result<(), String> {
        self.update.install(&self.bytes).map_err(|error| explain(&error))
    }
}

/// A new file `name` in `folder` holding `bytes`; refused when anything has
/// its name.
fn write_new(folder: &CheckedFolder, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    folder.create_new(name)?.write_all(bytes)
}

/// Removes the package kept in `folder`, if any.
pub fn discard(folder: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn config<R: Runtime>(app: &AppHandle<R>) -> &Value {
    app.config().plugins.0.get("updater").unwrap_or(&Value::Null)
}

fn updater<R: Runtime>(app: &AppHandle<R>, channel: UpdateChannel) -> Result<Updater, Error> {
    let name = match channel {
        UpdateChannel::Stable => "stable",
        UpdateChannel::Beta => "beta",
    };
    let feeds = config(app)["endpoints"].as_array().into_iter().flatten();
    let feeds: Vec<Url> = feeds
        .filter_map(Value::as_str)
        .map(|feed| Url::parse(&feed.replace(CHANNEL, name)))
        .collect::<Result<_, _>>()?;
    app.updater_builder()
        .endpoints(feeds)?
        .configure_client(|client| client.connect_timeout(SILENCE).read_timeout(SILENCE))
        .build()
}

fn explain(error: &Error) -> String {
    match error {
        Error::Reqwest(_) | Error::Network(_) | Error::ReleaseNotFound => {
            "Bitwire can't reach the update server. Try again later.".into()
        }
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => {
            "The update was refused because its signature doesn't match. Nothing was installed.".into()
        }
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => {
            "The latest release has no package for this system.".into()
        }
        other => format!("The update failed: {other}."),
    }
}
