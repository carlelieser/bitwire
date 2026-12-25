//! Launch at login (ARCHITECTURE §10.1): the system's login item, read each
//! time the Settings view is built; nothing keeps a copy.

use bw_integrate::login_item::{LoginItemError, LoginItemPort, LoginItemState, Names, Refreshed};
use serde::Serialize;
use tauri::{AppHandle, Runtime};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemView {
    pub launch_at_login: LaunchAtLogin,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum LaunchAtLogin {
    Read { state: LoginItemState },
    Refused(LoginItemError),
}

impl SystemView {
    pub fn read(item: &dyn LoginItemPort) -> Self {
        let launch_at_login = match item.status() {
            Ok(state) => LaunchAtLogin::Read { state },
            Err(error) => LaunchAtLogin::Refused(error),
        };
        Self { launch_at_login }
    }
}

#[tauri::command(async)]
pub fn system_view(app: AppHandle) -> SystemView {
    SystemView::read(&system(&app))
}

/// A refusal, such as an AppImage whose path the system did not give, writes nothing.
#[tauri::command(async)]
pub fn set_launch_at_login(app: AppHandle, is_on: bool) -> Result<LoginItemState, LoginItemError> {
    system(&app).set(is_on)
}

/// macOS only.
#[tauri::command(async)]
pub fn open_login_items(app: AppHandle) -> Result<(), LoginItemError> {
    system(&app).open_settings()
}

/// A debug build has its own names, so it never takes over the installed app's item.
pub fn names(product: &str) -> Names {
    Names::of(product, cfg!(debug_assertions))
}

/// Rewrites an item only when its program is gone (`fs::exists` is `Ok(false)`),
/// never on an error.
pub fn refresh_at_start<R: Runtime>(app: &AppHandle<R>) {
    let item = system(app);
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(line) = refresh_line(&item.refresh(&|program| std::fs::exists(program))) {
            crate::logged::said(line);
        }
    });
}

/// Fixed text, so no path and no system's words reach the log.
pub fn refresh_line(refreshed: &Result<Refreshed, LoginItemError>) -> Option<&'static str> {
    let line = match refreshed {
        Ok(Refreshed::Kept) | Err(LoginItemError::Unavailable) => return None,
        Ok(Refreshed::Rewritten) => "info login_item.refresh outcome=rewritten",
        Ok(Refreshed::OtherCopy) => "info login_item.refresh outcome=other_copy",
        Err(LoginItemError::AppImageUnknown) => {
            "warn login_item.refresh outcome=failed kind=app_image_unknown"
        }
        Err(LoginItemError::UnwritablePath) => "warn login_item.refresh outcome=failed kind=unwritable_path",
        Err(LoginItemError::KeptOff) => "warn login_item.refresh outcome=failed kind=kept_off",
        Err(LoginItemError::Failed { .. }) => "warn login_item.refresh outcome=failed kind=failed",
    };
    Some(line)
}

#[cfg(target_os = "linux")]
fn system<R: Runtime>(app: &AppHandle<R>) -> impl LoginItemPort + 'static {
    use bw_integrate::login_item::{SystemFiles, XdgAutostart, autostart_folder};
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let folder = autostart_folder(std::env::var_os("XDG_CONFIG_HOME"), home);
    XdgAutostart::new(SystemFiles, folder, app_of(app))
}

#[cfg(windows)]
fn system<R: Runtime>(app: &AppHandle<R>) -> impl LoginItemPort + 'static {
    use bw_integrate::login_item::{RunKey, SystemRunValues};
    RunKey::new(SystemRunValues, app_of(app))
}

/// The launch agent's binding is not in place yet, so no item is read or written.
#[cfg(target_os = "macos")]
fn system<R: Runtime>(_app: &AppHandle<R>) -> impl LoginItemPort + 'static {
    NoItem
}

#[cfg(target_os = "macos")]
struct NoItem;

#[cfg(target_os = "macos")]
impl LoginItemPort for NoItem {
    fn status(&self) -> Result<LoginItemState, LoginItemError> {
        Err(LoginItemError::Unavailable)
    }

    fn set(&self, _is_on: bool) -> Result<LoginItemState, LoginItemError> {
        Err(LoginItemError::Unavailable)
    }

    fn refresh(
        &self,
        _exists: &dyn Fn(&std::path::Path) -> std::io::Result<bool>,
    ) -> Result<Refreshed, LoginItemError> {
        Err(LoginItemError::Unavailable)
    }

    fn open_settings(&self) -> Result<(), LoginItemError> {
        Err(LoginItemError::Unavailable)
    }
}

#[cfg(not(target_os = "macos"))]
fn app_of<R: Runtime>(app: &AppHandle<R>) -> bw_integrate::login_item::App {
    use bw_integrate::login_item::{App, Running, is_runnable, program};
    let executable = std::env::current_exe().map_err(|error| error.to_string());
    let running = Running {
        is_packaged_appimage: is_packaged_appimage(),
        appimage: std::env::var_os("APPIMAGE"),
        temp: std::env::temp_dir(),
        executable,
        is_runnable,
    };
    App {
        names: names(&app.package_info().name),
        program: program(running),
    }
}

#[cfg(target_os = "linux")]
fn is_packaged_appimage() -> bool {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    bundle_type() == Some(BundleType::AppImage)
}

#[cfg(windows)]
fn is_packaged_appimage() -> bool {
    false
}
