//! Where each browser looks: the folder whose presence says it is
//! installed, the manifest file, and, on Windows, the registry key.

use std::path::{Path, PathBuf};

use super::{Browser, Family, HOST_NAME};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Macos,
    Linux,
    Windows,
}

impl Platform {
    pub fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::Macos
        }
        #[cfg(target_os = "linux")]
        {
            Self::Linux
        }
        #[cfg(windows)]
        {
            Self::Windows
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
        {
            Self::Linux
        }
    }
}

/// The folders the places come from: `HOME`, `XDG_CONFIG_HOME`,
/// `%LOCALAPPDATA%`, `%APPDATA%`, and, on Windows, where manifest files
/// live (the CLI's data folder).
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub home: Option<PathBuf>,
    pub config_home: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub manifest_folder: Option<PathBuf>,
}

fn rooted(folder: &Option<PathBuf>, platform: Platform) -> Option<&Path> {
    folder.as_deref().filter(|folder| is_rooted(folder, platform))
}

fn is_rooted(folder: &Path, platform: Platform) -> bool {
    match platform {
        Platform::Windows => {
            let text = folder.to_string_lossy();
            text.starts_with('\\') || text.as_bytes().get(1) == Some(&b':')
        }
        Platform::Macos | Platform::Linux => folder.has_root(),
    }
}

fn config_root(places: &Places) -> Option<PathBuf> {
    rooted(&places.config_home, Platform::Linux)
        .map(Path::to_path_buf)
        .or_else(|| rooted(&places.home, Platform::Linux).map(|home| home.join(".config")))
}

fn support(places: &Places) -> Option<PathBuf> {
    rooted(&places.home, Platform::Macos).map(|home| home.join("Library/Application Support"))
}

/// The folder whose presence says the browser is installed here; `None`
/// when the place it lives in is unknown.
pub fn detection_path(browser: &Browser, platform: Platform, places: &Places) -> Option<PathBuf> {
    match platform {
        Platform::Macos => Some(match browser.family {
            Family::Chromium => support(places)?.join(browser.mac_app),
            Family::Firefox => support(places)?.join("Firefox"),
        }),
        Platform::Linux => Some(match browser.family {
            Family::Chromium => config_root(places)?.join(browser.linux_config),
            Family::Firefox => rooted(&places.home, Platform::Linux)?.join(".mozilla/firefox"),
        }),
        Platform::Windows => Some(match browser.family {
            Family::Chromium => rooted(&places.local_app_data, platform)?
                .join(browser.windows_vendor)
                .join("User Data"),
            Family::Firefox => rooted(&places.app_data, platform)?.join("Mozilla/Firefox"),
        }),
    }
}

/// The manifest file itself: in the browser's hosts folder on macOS and
/// Linux, in the manifest folder on Windows, where the registry points.
pub fn manifest_path(browser: &Browser, platform: Platform, places: &Places) -> Option<PathBuf> {
    match platform {
        Platform::Macos => Some(
            match browser.family {
                Family::Chromium => support(places)?
                    .join(browser.mac_app)
                    .join("NativeMessagingHosts"),
                Family::Firefox => support(places)?.join("Mozilla/NativeMessagingHosts"),
            }
            .join(HOST_NAME),
        ),
        Platform::Linux => Some(
            match browser.family {
                Family::Chromium => config_root(places)?
                    .join(browser.linux_config)
                    .join("NativeMessagingHosts"),
                Family::Firefox => {
                    rooted(&places.home, Platform::Linux)?.join(".mozilla/native-messaging-hosts")
                }
            }
            .join(HOST_NAME),
        ),
        Platform::Windows => Some(
            rooted(&places.manifest_folder, platform)?
                .join("native-hosts")
                .join(browser.name.to_lowercase())
                .join(HOST_NAME),
        ),
    }
}

/// The registry key holding the manifest's path, on Windows.
pub fn registry_key(browser: &Browser) -> String {
    match browser.family {
        Family::Chromium => format!(
            r"Software\{}\NativeMessagingHosts",
            browser.windows_vendor.replace('/', "\\")
        ),
        Family::Firefox => r"Software\Mozilla\NativeMessagingHosts".to_owned(),
    }
}
