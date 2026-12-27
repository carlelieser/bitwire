//! `integrate browser`: registration lives in `bw-integrate`; this reads
//! the places from the environment and the host's program from beside
//! this one.

use std::path::PathBuf;

#[cfg(not(windows))]
use bw_integrate::browser::FileRegistration;
use bw_integrate::browser::{
    BROWSERS, Browser, BrowserError, HostConfig, Outcome, Places, Platform, Repair, SystemFiles,
    detection_path,
};

use crate::cli::GlobalArgs;
use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;

pub fn run(global: &GlobalArgs, is_json: bool) -> Result<Printed, Failure> {
    let places = places(global)?;
    let config = config()?;
    let platform = Platform::current();
    let mut lines = Vec::new();
    let mut documents = Vec::new();
    let mut errors = Vec::new();
    for browser in detected(&places, platform) {
        match ensure(&browser, platform, &places, &config) {
            Ok(outcome) => {
                lines.push(line(&browser, outcome));
                documents.push(document(&browser, outcome));
            }
            Err(error) => errors.push(failure_of(&error, &browser)),
        }
    }
    let mut printed = Printed::default();
    if is_json {
        printed.out = serde_json::to_string(&documents).expect("a browser list is plain JSON");
    } else {
        printed.out = lines.join("\n");
        if printed.out.is_empty() && errors.is_empty() {
            printed.notice = Some("No browsers detected.".to_owned());
        }
    }
    printed.errors = errors;
    if !printed.errors.is_empty() {
        printed.code = exit::FAILURE;
    }
    Ok(printed)
}

fn places(global: &GlobalArgs) -> Result<Places, Failure> {
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
    Ok(Places {
        home: folder("HOME").or_else(|| folder("USERPROFILE")),
        config_home: folder("XDG_CONFIG_HOME"),
        local_app_data: folder("LOCALAPPDATA"),
        app_data: folder("APPDATA"),
        manifest_folder: manifest_folder(global)?,
    })
}

/// On Windows the manifest files live in the data folder, where the
/// registry points; elsewhere the manifest is in the browser's own folder.
#[cfg(windows)]
fn manifest_folder(global: &GlobalArgs) -> Result<Option<PathBuf>, Failure> {
    crate::connect::LocalEngine::new(global).data_folder().map(Some)
}

#[cfg(not(windows))]
fn manifest_folder(_global: &GlobalArgs) -> Result<Option<PathBuf>, Failure> {
    Ok(None)
}

fn config() -> Result<HostConfig, Failure> {
    let name = format!("bitwire-nmhost{}", std::env::consts::EXE_SUFFIX);
    let program = std::env::current_exe()
        .map(|exe| exe.with_file_name(name))
        .map_err(|error| {
            Failure::new(
                exit::FAILURE,
                format!("Bitwire can't find its own program: {error}"),
            )
        })?;
    Ok(HostConfig::standard(program))
}

fn detected(places: &Places, platform: Platform) -> Vec<Browser> {
    BROWSERS
        .iter()
        .copied()
        .filter(|browser| {
            detection_path(browser, platform, places)
                .is_some_and(|path| std::fs::exists(&path).unwrap_or(false))
        })
        .collect()
}

#[cfg(not(windows))]
fn ensure(
    browser: &Browser,
    platform: Platform,
    places: &Places,
    config: &HostConfig,
) -> Result<Outcome, BrowserError> {
    FileRegistration::new(SystemFiles, platform, places.clone(), config.clone()).ensure(browser, &exists)
}

#[cfg(windows)]
fn ensure(
    browser: &Browser,
    _platform: Platform,
    places: &Places,
    config: &HostConfig,
) -> Result<Outcome, BrowserError> {
    bw_integrate::browser::RegistryRegistration::new(
        SystemFiles,
        bw_integrate::browser::SystemHostRegistry,
        places.clone(),
        config.clone(),
    )
    .ensure(browser, &exists)
}

fn exists(path: &std::path::Path) -> std::io::Result<bool> {
    std::fs::exists(path)
}

fn line(browser: &Browser, outcome: Outcome) -> String {
    match outcome {
        Outcome::Connected => format!("✓ {}  connected", browser.name),
        Outcome::Repaired(repair) => {
            let reason = match repair {
                Repair::Missing => "native host missing",
                Repair::Stale => "native host stale",
                Repair::Invalid => "native host invalid",
            };
            format!("✗ {}  {reason}, repaired", browser.name)
        }
    }
}

fn document(browser: &Browser, outcome: Outcome) -> serde_json::Value {
    let mut entry = serde_json::json!({ "browser": browser.name });
    match outcome {
        Outcome::Connected => {
            entry["status"] = serde_json::json!("connected");
        }
        Outcome::Repaired(repair) => {
            entry["status"] = serde_json::json!("repaired");
            entry["reason"] = serde_json::json!(match repair {
                Repair::Missing => "missing",
                Repair::Stale => "stale",
                Repair::Invalid => "invalid",
            });
        }
    }
    entry
}

fn failure_of(error: &BrowserError, browser: &Browser) -> Failure {
    let message = match error {
        BrowserError::Unavailable => format!(
            "Bitwire can't register the native-messaging host for {}.",
            browser.name
        ),
        BrowserError::UnwritablePath => "Bitwire can't name its native-messaging host.".to_owned(),
        BrowserError::Failed { operation, reason } => {
            let what = match operation {
                bw_integrate::browser::Operation::Read => "read",
                bw_integrate::browser::Operation::Write => "write",
                bw_integrate::browser::Operation::Register => "register",
            };
            format!(
                "Bitwire couldn't {what} the {} registration: {reason}",
                browser.name
            )
        }
    };
    Failure::new(exit::FAILURE, message)
}
