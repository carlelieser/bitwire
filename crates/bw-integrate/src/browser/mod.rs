//! Browser native-messaging registration: the manifest each browser reads
//! to find `bitwire.nmhost`, written and repaired over small ports of files
//! and registry values, so the rules are tested on every system with fakes.

mod files;
mod paths;
#[cfg(windows)]
mod windows;

pub use files::SystemFiles;
pub use paths::{Places, Platform, detection_path, manifest_path, registry_key};
#[cfg(windows)]
pub use windows::SystemHostRegistry;

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

pub const HOST_NAME: &str = "bitwire.nmhost";

/// The extension ids, as in `apps/extension/extension-ids.toml`.
pub const CHROMIUM_ID: &str = "ddidigbhgbhojngjhfgjbeamahpablfc";
pub const FIREFOX_ID: &str = "bitwire@io.github.carlelieser";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Chromium,
    Firefox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Browser {
    pub name: &'static str,
    pub family: Family,
    /// Under `~/Library/Application Support`, on macOS.
    pub mac_app: &'static str,
    /// Under the config folder, on Linux.
    pub linux_config: &'static str,
    /// Under `%LOCALAPPDATA%`, and the registry vendor, on Windows.
    pub windows_vendor: &'static str,
}

pub const BROWSERS: &[Browser] = &[
    Browser {
        name: "Chrome",
        family: Family::Chromium,
        mac_app: "Google/Chrome",
        linux_config: "google-chrome",
        windows_vendor: "Google/Chrome",
    },
    Browser {
        name: "Chromium",
        family: Family::Chromium,
        mac_app: "Chromium",
        linux_config: "chromium",
        windows_vendor: "Chromium",
    },
    Browser {
        name: "Edge",
        family: Family::Chromium,
        mac_app: "Microsoft Edge",
        linux_config: "microsoft-edge",
        windows_vendor: "Microsoft/Edge",
    },
    Browser {
        name: "Brave",
        family: Family::Chromium,
        mac_app: "BraveSoftware/Brave-Browser",
        linux_config: "brave",
        windows_vendor: "BraveSoftware/Brave-Browser",
    },
    Browser {
        name: "Firefox",
        family: Family::Firefox,
        mac_app: "Mozilla",
        linux_config: "",
        windows_vendor: "Mozilla",
    },
];

#[derive(Clone, Debug)]
pub struct HostConfig {
    pub program: PathBuf,
    pub chromium_id: &'static str,
    pub firefox_id: &'static str,
}

impl HostConfig {
    pub fn standard(program: PathBuf) -> Self {
        Self {
            program,
            chromium_id: CHROMIUM_ID,
            firefox_id: FIREFOX_ID,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    Read,
    Write,
    Register,
}

/// A refusal writes nothing, except a Windows registry pointer set after
/// its manifest file, which the next run repairs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BrowserError {
    Unavailable,
    UnwritablePath,
    Failed { operation: Operation, reason: String },
}

impl BrowserError {
    pub(crate) fn failed(operation: Operation, reason: &dyn std::fmt::Display) -> Self {
        Self::Failed {
            operation,
            reason: reason.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Repair {
    Missing,
    Stale,
    Invalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum Outcome {
    Connected,
    Repaired(Repair),
}

pub trait ManifestFiles: Send + Sync {
    fn read(&self, file: &Path) -> io::Result<Option<String>>;
    fn write(&self, file: &Path, contents: &str) -> io::Result<()>;
}

pub trait HostRegistry: Send + Sync {
    fn text(&self, key: &str, name: &str) -> io::Result<Option<OsString>>;
    fn set_text(&self, key: &str, name: &str, data: &OsStr) -> io::Result<()>;
}

fn origins(config: &HostConfig, family: Family) -> Vec<String> {
    match family {
        Family::Chromium => vec![format!("chrome-extension://{}/", config.chromium_id)],
        Family::Firefox => vec![format!("moz-extension://{}", config.firefox_id)],
    }
}

pub fn manifest_text(config: &HostConfig, browser: &Browser) -> Result<String, BrowserError> {
    if !config.program.is_absolute() {
        return Err(BrowserError::UnwritablePath);
    }
    let document = serde_json::json!({
        "name": HOST_NAME,
        "description": "Bitwire native messaging host",
        "path": config.program.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": origins(config, browser.family),
    });
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&document).expect("a manifest is plain JSON")
    ))
}

fn is_current(text: &str, config: &HostConfig, browser: &Browser) -> bool {
    let Ok(document) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let is_text = |key: &str, wanted: &str| document.get(key).and_then(Value::as_str) == Some(wanted);
    let allowed = document
        .get("allowed_origins")
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(Value::as_str).collect::<Vec<_>>());
    let is_a_host_manifest = is_text("name", HOST_NAME) && is_text("type", "stdio");
    let is_this_hosts = is_text("path", &config.program.to_string_lossy())
        && allowed.is_some_and(|allowed| allowed == origins(config, browser.family));
    is_a_host_manifest && is_this_hosts
}

fn register_file<F: ManifestFiles>(
    files: &F,
    path: &Path,
    expected: &str,
    config: &HostConfig,
    browser: &Browser,
    exists: &dyn Fn(&Path) -> io::Result<bool>,
) -> Result<Outcome, BrowserError> {
    let current = files
        .read(path)
        .map_err(|error| BrowserError::failed(Operation::Read, &error))?;
    let Some(current) = current else {
        files
            .write(path, expected)
            .map_err(|error| BrowserError::failed(Operation::Write, &error))?;
        return Ok(Outcome::Repaired(Repair::Missing));
    };
    let is_kept = is_current(&current, config, browser) && !matches!(exists(&config.program), Ok(false));
    if is_kept {
        return Ok(Outcome::Connected);
    }
    files
        .write(path, expected)
        .map_err(|error| BrowserError::failed(Operation::Write, &error))?;
    let repair = if serde_json::from_str::<Value>(&current).is_ok() {
        Repair::Stale
    } else {
        Repair::Invalid
    };
    Ok(Outcome::Repaired(repair))
}

/// macOS and Linux: the manifest file is in the browser's hosts folder.
pub struct FileRegistration<F> {
    files: F,
    platform: Platform,
    places: Places,
    config: HostConfig,
}

impl<F: ManifestFiles> FileRegistration<F> {
    pub fn new(files: F, platform: Platform, places: Places, config: HostConfig) -> Self {
        Self {
            files,
            platform,
            places,
            config,
        }
    }

    pub fn ensure(
        &self,
        browser: &Browser,
        exists: &dyn Fn(&Path) -> io::Result<bool>,
    ) -> Result<Outcome, BrowserError> {
        let path = manifest_path(browser, self.platform, &self.places).ok_or(BrowserError::Unavailable)?;
        let expected = manifest_text(&self.config, browser)?;
        register_file(&self.files, &path, &expected, &self.config, browser, exists)
    }
}

/// Windows: the manifest file in the manifest folder, named by the registry.
pub struct RegistryRegistration<F, R> {
    files: F,
    registry: R,
    places: Places,
    config: HostConfig,
}

impl<F: ManifestFiles, R: HostRegistry> RegistryRegistration<F, R> {
    pub fn new(files: F, registry: R, places: Places, config: HostConfig) -> Self {
        Self {
            files,
            registry,
            places,
            config,
        }
    }

    pub fn ensure(
        &self,
        browser: &Browser,
        exists: &dyn Fn(&Path) -> io::Result<bool>,
    ) -> Result<Outcome, BrowserError> {
        let path =
            manifest_path(browser, Platform::Windows, &self.places).ok_or(BrowserError::Unavailable)?;
        let expected = manifest_text(&self.config, browser)?;
        let registered = self
            .registry
            .text(&registry_key(browser), HOST_NAME)
            .map_err(|error| BrowserError::failed(Operation::Read, &error))?;
        let outcome = register_file(&self.files, &path, &expected, &self.config, browser, exists)?;
        if registered.as_deref() == Some(path.as_os_str()) {
            return Ok(outcome);
        }
        self.registry
            .set_text(&registry_key(browser), HOST_NAME, path.as_os_str())
            .map_err(|error| BrowserError::failed(Operation::Register, &error))?;
        Ok(if outcome == Outcome::Connected {
            Outcome::Repaired(Repair::Stale)
        } else {
            outcome
        })
    }
}
