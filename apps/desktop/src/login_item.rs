//! Launch at login (FEATURES F-5.1 *Startup*, ARCHITECTURE §10.1): the
//! system's login item, which the windows read each time they show it and
//! set through these commands. The item is the truth; nothing keeps a copy.

use bw_integrate::login_item::{LoginItemError, LoginItemPort, LoginItemState};
use tauri::{AppHandle, Runtime};

/// Whether the system starts Bitwire at login.
#[tauri::command(async)]
pub fn launch_at_login(app: AppHandle) -> Result<LoginItemState, LoginItemError> {
    system(&app).state()
}

/// Writes or removes the login item, then reads it back. A refusal, such as
/// an AppImage whose path the system did not give, writes nothing.
#[tauri::command(async)]
pub fn set_launch_at_login(app: AppHandle, is_on: bool) -> Result<LoginItemState, LoginItemError> {
    system(&app).set(is_on)
}

#[cfg(target_os = "linux")]
fn system<R: Runtime>(app: &AppHandle<R>) -> impl LoginItemPort {
    use bw_integrate::login_item::{SystemFiles, XdgAutostart, autostart_folder};
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let folder = autostart_folder(std::env::var_os("XDG_CONFIG_HOME"), home);
    XdgAutostart::new(SystemFiles, folder, app_of(app))
}

#[cfg(windows)]
fn system<R: Runtime>(app: &AppHandle<R>) -> impl LoginItemPort {
    use bw_integrate::login_item::{RunKey, SystemRunValues};
    RunKey::new(SystemRunValues, app_of(app))
}

/// Not yet: `SMAppService.mainApp`'s binding waits on its lock entry, so
/// this build reads and writes no item, and says so.
#[cfg(target_os = "macos")]
fn system<R: Runtime>(_app: &AppHandle<R>) -> impl LoginItemPort {
    NoItem
}

#[cfg(target_os = "macos")]
struct NoItem;

#[cfg(target_os = "macos")]
impl LoginItemPort for NoItem {
    fn state(&self) -> Result<LoginItemState, LoginItemError> {
        Err(LoginItemError::Unavailable)
    }

    fn set(&self, _is_on: bool) -> Result<LoginItemState, LoginItemError> {
        Err(LoginItemError::Unavailable)
    }
}

#[cfg(not(target_os = "macos"))]
fn app_of<R: Runtime>(app: &AppHandle<R>) -> bw_integrate::login_item::App {
    bw_integrate::login_item::App {
        name: app.package_info().name.clone(),
        program: bw_integrate::login_item::program(running()),
    }
}

/// Whether this is an AppImage: its package says so, or the program lies in
/// an AppImage's mount. `$APPIMAGE` alone decides nothing, since a program an
/// AppImage started inherits it.
#[cfg(target_os = "linux")]
fn running() -> bw_integrate::login_item::Running {
    use bw_integrate::login_item::{Running, in_appimage_mount};
    use tauri::utils::{config::BundleType, platform::bundle_type};
    let executable = std::env::current_exe();
    let is_packaged = bundle_type() == Some(BundleType::AppImage);
    let is_mounted = executable
        .as_deref()
        .is_ok_and(|executable| in_appimage_mount(executable, &std::env::temp_dir()));
    Running {
        is_appimage: is_packaged || is_mounted,
        appimage: std::env::var_os("APPIMAGE"),
        executable: executable.map_err(|error| error.to_string()),
    }
}

#[cfg(windows)]
fn running() -> bw_integrate::login_item::Running {
    bw_integrate::login_item::Running {
        is_appimage: false,
        appimage: None,
        executable: std::env::current_exe().map_err(|error| error.to_string()),
    }
}
