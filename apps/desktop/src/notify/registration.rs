//! What Windows needs to show Bitwire's toasts and to hand their
//! activations to it, from the screen or the Action Center. The shell
//! writes it for the current user at every start, as the Windows App SDK
//! does for unpackaged apps: an AppUserModelID of its own with a display
//! name, an icon and a COM activator, and the activator's local server,
//! which is this executable. Nothing here comes from an installer or a
//! Start menu shortcut, so a build that was never installed works the same.

use std::ffi::{OsStr, OsString};

/// What Windows passes the executable when it starts it for an activation;
/// the shell starts as usual and hears the activation through its activator.
pub const ACTIVATED_ARGUMENT: &str = "-ToastActivated";

/// The activators of release and debug builds, which may both be on one machine.
const RELEASE_ACTIVATOR: &str = "{8675D4F4-422C-4FB9-A72A-A421E8C084B0}";
const DEBUG_ACTIVATOR: &str = "{277362F7-1A40-4297-BA32-0763DF0FC922}";

/// Under which name Bitwire's toasts show, and the COM class that hears them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub app_id: String,
    /// The class id, braced.
    pub activator: &'static str,
}

/// Apart from the installers' shortcut, whose AppUserModelID is the bundle
/// identifier and which names no activator.
pub fn identity(identifier: &str, is_debug: bool) -> Identity {
    if is_debug {
        Identity {
            app_id: format!("{identifier}.notifications.debug"),
            activator: DEBUG_ACTIVATOR,
        }
    } else {
        Identity {
            app_id: format!("{identifier}.notifications"),
            activator: RELEASE_ACTIVATOR,
        }
    }
}

/// What the toasts show of the app, and the program that answers them. The
/// paths stay as the system gave them, since a Windows path need not be UTF-16 that Rust can hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub display_name: String,
    pub icon: OsString,
    pub executable: OsString,
}

/// A string value under the current user's key; an empty name is the key's default value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub key: String,
    pub name: &'static str,
    pub data: OsString,
}

/// `"{executable}" -ToastActivated`.
fn server_command(executable: &OsStr) -> OsString {
    let mut command = OsString::from("\"");
    command.push(executable);
    command.push(format!("\" {ACTIVATED_ARGUMENT}"));
    command
}

pub fn values(identity: &Identity, app: &App) -> Vec<Value> {
    let app_key = format!(r"Software\Classes\AppUserModelId\{}", identity.app_id);
    let server_key = format!(r"Software\Classes\CLSID\{}\LocalServer32", identity.activator);
    let value = |key: &str, name, data: OsString| Value {
        key: key.to_owned(),
        name,
        data,
    };
    vec![
        value(&app_key, "DisplayName", app.display_name.clone().into()),
        value(&app_key, "IconUri", app.icon.clone()),
        value(&app_key, "CustomActivator", identity.activator.into()),
        value(&server_key, "", server_command(&app.executable)),
    ]
}
