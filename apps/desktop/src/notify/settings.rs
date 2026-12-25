//! The system's own notification settings.

use tauri::AppHandle;

/// Opens the system's notification settings; says why when it can't.
pub fn open(app: &AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return open_url(
        app,
        "x-apple.systempreferences:com.apple.Notifications-Settings.extension",
    );
    #[cfg(windows)]
    return open_url(app, "ms-settings:notifications");
    #[cfg(target_os = "linux")]
    return open_in_desktop(app);
}

#[cfg(any(target_os = "macos", windows))]
fn open_url(app: &AppHandle, url: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| format!("Bitwire can't open the system settings: {error}."))
}

/// The settings programs of the common desktops, with what to ask each.
#[cfg(target_os = "linux")]
const PROGRAMS: [(&str, &[&str]); 2] = [
    ("gnome-control-center", &["notifications"]),
    ("systemsettings", &["kcm_notifications"]),
];

/// The first program there is; a thread collects its exit, whenever the person closes it.
/// Its terminal is not the shell's to share: it reads nothing, and what it
/// writes goes nowhere.
#[cfg(target_os = "linux")]
fn open_in_desktop(_app: &AppHandle) -> Result<(), String> {
    use std::process::{Command, Stdio};
    for (program, arguments) in PROGRAMS {
        let spawned = Command::new(program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = spawned else {
            continue;
        };
        std::thread::spawn(move || drop(child.wait()));
        return Ok(());
    }
    Err("This desktop has no notification settings Bitwire knows how to open.".to_owned())
}
