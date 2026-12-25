//! Launch at login (FEATURES F-5.1 *Startup*, ARCHITECTURE §10.1): the
//! system's login item. The Settings view reads it through the
//! `system_view` command each time the view is built; nothing keeps a copy.

use bw_integrate::login_item::{LoginItemError, LoginItemPort, LoginItemState, Names, Refreshed};
use serde::Serialize;
use tauri::{AppHandle, Runtime};

/// The Settings view's `system` part: what the system itself holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemView {
    pub launch_at_login: LaunchAtLogin,
}

/// The login item's state, `{ state }`, or why it could not be read,
/// `{ kind, … }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum LaunchAtLogin {
    Read { state: LoginItemState },
    Refused(LoginItemError),
}

impl SystemView {
    /// Builds the view from the system's item, read now.
    pub fn read(item: &dyn LoginItemPort) -> Self {
        let launch_at_login = match item.status() {
            Ok(state) => LaunchAtLogin::Read { state },
            Err(error) => LaunchAtLogin::Refused(error),
        };
        Self { launch_at_login }
    }
}

/// The Settings view's `system` part, read from the system each time.
#[tauri::command(async)]
pub fn system_view(app: AppHandle) -> SystemView {
    SystemView::read(&system(&app))
}

/// Writes or removes the login item, then reads it back. A refusal, such as
/// an AppImage whose path the system did not give, writes nothing.
#[tauri::command(async)]
pub fn set_launch_at_login(app: AppHandle, is_on: bool) -> Result<LoginItemState, LoginItemError> {
    system(&app).set(is_on)
}

/// Opens the system's Login Items settings: macOS only, and not before the
/// launch agent's binding lands.
#[tauri::command(async)]
pub fn open_login_items(app: AppHandle) -> Result<(), LoginItemError> {
    system(&app).open_settings()
}

/// The names this build's item goes by: a debug build has its own, so it
/// never takes over the installed app's item.
pub fn names(product: &str) -> Names {
    Names::of(product, cfg!(debug_assertions))
}

/// At start, rewrites an item that is on only when the program it names is
/// gone: `fs::exists` answers `Ok(false)`, never on an error. Its line
/// names no path.
pub fn refresh_at_start<R: Runtime>(app: &AppHandle<R>) {
    let item = system(app);
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(line) = refresh_line(&item.refresh(&|program| std::fs::exists(program))) {
            crate::logged::said(line);
        }
    });
}

/// The line a start's refresh writes, when there is something to say: a
/// fixed text, so no path and no system's words reach the log (F-7.3).
pub fn refresh_line(refreshed: &Result<Refreshed, LoginItemError>) -> Option<&'static str> {
    match refreshed {
        Ok(Refreshed::Kept) | Err(LoginItemError::Unavailable) => None,
        Ok(Refreshed::Rewritten) => Some("info login_item.refresh outcome=rewritten"),
        Ok(Refreshed::OtherCopy) => Some("info login_item.refresh outcome=other_copy"),
        Err(error) => Some(failed_line(error)),
    }
}

fn failed_line(error: &LoginItemError) -> &'static str {
    match error {
        LoginItemError::AppImageUnknown => "warn login_item.refresh outcome=failed kind=app_image_unknown",
        LoginItemError::UnwritablePath => "warn login_item.refresh outcome=failed kind=unwritable_path",
        LoginItemError::Unavailable => "warn login_item.refresh outcome=failed kind=unavailable",
        LoginItemError::KeptOff => "warn login_item.refresh outcome=failed kind=kept_off",
        LoginItemError::Failed { .. } => "warn login_item.refresh outcome=failed kind=failed",
    }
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

/// Not yet: the launch agent's binding waits on its lock entries (a later
/// change), so this build reads and writes no item, and says so.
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

/// What this build's item shows and starts.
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

/// The bundler's mark on an AppImage build.
#[cfg(target_os = "linux")]
fn is_packaged_appimage() -> bool {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    bundle_type() == Some(BundleType::AppImage)
}

#[cfg(windows)]
fn is_packaged_appimage() -> bool {
    false
}
