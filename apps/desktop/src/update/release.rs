//! Finding, downloading and keeping a release. Every package must carry a
//! signature by the project's key that names its version (ARCHITECTURE §15).

use std::io::{ErrorKind, Write};
use std::path::Path;
use std::time::Duration;

use bw_core::api::settings::UpdateChannel;
use bw_private::CheckedFolder;
use serde_json::Value;
use tauri::{AppHandle, Runtime, Url};
use tauri_plugin_updater::{Error, Update, Updater, UpdaterExt};

use super::progress::{Meter, Progress};

/// Stands for the channel in the configured feed address.
const CHANNEL: &str = "{{channel}}";
const SILENCE: Duration = Duration::from_secs(30);
/// Written last: without it there is no kept package.
const RELEASE_FILE: &str = "release.json";
const PACKAGE_FILE: &str = "package";
pub const FOLDER: &str = "updates";

pub struct Package {
    update: Update,
    bytes: Vec<u8>,
}

pub fn is_configured<R: Runtime>(app: &AppHandle<R>) -> bool {
    config(app)["pubkey"].as_str().is_some_and(|key| !key.is_empty())
}

/// Where the update check goes: direct, or through the manual proxy the
/// engine resolved for the feed.
#[derive(Clone)]
pub enum ProxyChoice {
    Direct,
    Through(Url),
}

pub async fn find<R: Runtime>(
    app: &AppHandle<R>,
    channel: UpdateChannel,
    proxy: ProxyChoice,
) -> Result<Option<Update>, String> {
    updater(app, channel, proxy)
        .map_err(|error| explain(&error))?
        .check()
        .await
        .map_err(|error| explain(&error))
}

/// The feed URL for a channel, before the check asks the engine for a proxy.
pub fn feed_url<R: Runtime>(app: &AppHandle<R>, channel: UpdateChannel) -> Result<Url, String> {
    let name = match channel {
        UpdateChannel::Stable => "stable",
        UpdateChannel::Beta => "beta",
    };
    let feed = config(app)["endpoints"]
        .as_array()
        .and_then(|endpoints| endpoints.first())
        .and_then(Value::as_str)
        .ok_or_else(|| "Bitwire can't check for updates: no update feed is configured.".to_owned())?;
    Url::parse(&feed.replace(CHANNEL, name))
        .map_err(|_| "Bitwire can't check for updates: the update feed address is not valid.".to_owned())
}

/// Builds a proxy URL from the engine's answer, percent-encoding credentials.
pub fn proxy_url(
    kind: &str,
    host: &str,
    port: u16,
    user: Option<&str>,
    password: Option<&str>,
) -> Result<Url, String> {
    let scheme = match kind {
        "http" => "http",
        "https" => "https",
        "socks5" => "socks5",
        other => {
            return Err(format!(
                "Bitwire can't check for updates: unknown proxy type {other}."
            ));
        }
    };
    let mut url = Url::parse(&format!("{scheme}://{host}:{port}"))
        .map_err(|_| "Bitwire can't check for updates: the proxy address is not valid.".to_owned())?;
    if let Some(user) = user {
        let _ = url.set_username(user);
        if let Some(password) = password {
            let _ = url.set_password(Some(password));
        }
    }
    Ok(url)
}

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

    pub fn notes(&self) -> Option<String> {
        self.update.body.clone()
    }

    /// Only through the checked handle; the data folder is the engine's to
    /// make, so a missing or failing one keeps nothing (ARCHITECTURE §9.1, #489).
    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        let data = CheckedFolder::open(data_dir)?;
        discard(&data)?;
        let folder = data.folder(FOLDER)?;
        write_new(&folder, PACKAGE_FILE, &self.bytes)?;
        write_new(&folder, RELEASE_FILE, self.update.raw_json.to_string().as_bytes())
    }

    /// A link, pipe or device in place of a file is never read.
    pub fn restore<R: Runtime>(app: &AppHandle<R>, data: &CheckedFolder) -> Result<Self, NotRestored> {
        let (release, bytes) = read_kept(data).ok_or(NotRestored::Unusable)?;
        // Any channel will do: a kept release is not looked up again.
        let updater =
            updater(app, UpdateChannel::Stable, ProxyChoice::Direct).map_err(|_| NotRestored::Unusable)?;
        let update = updater
            .restore_update(release)
            .map_err(|_| NotRestored::Unusable)?;
        let update = update.ok_or(NotRestored::NotNewer)?;
        update.verify(&bytes).map_err(|_| NotRestored::Unusable)?;
        Ok(Self { update, bytes })
    }

    /// On Windows the installer takes over and this process ends.
    pub fn install(&self) -> Result<(), String> {
        self.update.install(&self.bytes).map_err(|error| explain(&error))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum NotRestored {
    /// None is kept, or the one kept fails its check.
    Unusable,
    NotNewer,
}

fn read_kept(data: &CheckedFolder) -> Option<(Value, Vec<u8>)> {
    let folder = data.open_folder(FOLDER).ok()?;
    let release = serde_json::from_slice(&folder.read(RELEASE_FILE).ok()?).ok()?;
    let bytes = folder.read(PACKAGE_FILE).ok()?;
    Some((release, bytes))
}

fn write_new(folder: &CheckedFolder, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    folder.create_new(name)?.write_all(bytes)
}

/// True for any state of the entry, even a damaged one or something else in its place.
pub fn is_kept(data: &CheckedFolder) -> bool {
    let Ok(folder) = data.open_folder(FOLDER) else {
        return false;
    };
    match folder.read(RELEASE_FILE) {
        Err(error) => error.kind() != ErrorKind::NotFound,
        Ok(_) => true,
    }
}

/// Nothing but a file or folder of the user's is removed and no link is
/// followed; anything else is refused and left.
pub fn discard(data: &CheckedFolder) -> std::io::Result<()> {
    let folder = match data.open_folder(FOLDER) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        opened => opened?,
    };
    for name in [RELEASE_FILE, PACKAGE_FILE] {
        match folder.remove_file(name) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    // Let go first: on Windows the folder is held so nobody removes it.
    drop(folder);
    data.remove_dir(FOLDER)
}

fn config<R: Runtime>(app: &AppHandle<R>) -> &Value {
    app.config().plugins.0.get("updater").unwrap_or(&Value::Null)
}

fn updater<R: Runtime>(
    app: &AppHandle<R>,
    channel: UpdateChannel,
    proxy: ProxyChoice,
) -> Result<Updater, Error> {
    let name = match channel {
        UpdateChannel::Stable => "stable",
        UpdateChannel::Beta => "beta",
    };
    let feeds = config(app)["endpoints"].as_array().into_iter().flatten();
    let feeds: Vec<Url> = feeds
        .filter_map(Value::as_str)
        .map(|feed| Url::parse(&feed.replace(CHANNEL, name)))
        .collect::<Result<_, _>>()?;
    let builder = app
        .updater_builder()
        .endpoints(feeds)?
        .configure_client(|client| client.connect_timeout(SILENCE).read_timeout(SILENCE));
    match proxy {
        ProxyChoice::Through(url) => builder.proxy(url).build(),
        ProxyChoice::Direct => builder.no_proxy().build(),
    }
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

#[cfg(test)]
mod tests {
    use super::proxy_url;

    #[test]
    fn proxy_url_encodes_credentials_and_refuses_unknown_kinds() {
        assert_eq!(
            proxy_url("http", "proxy.example", 8080, Some("user"), Some("p@ss"))
                .unwrap()
                .as_str(),
            "http://user:p%40ss@proxy.example:8080/"
        );
        assert_eq!(
            proxy_url("socks5", "127.0.0.1", 1080, None, None)
                .unwrap()
                .as_str(),
            "socks5://127.0.0.1:1080"
        );
        assert!(proxy_url("ftp", "proxy.example", 21, None, None).is_err());
    }
}
