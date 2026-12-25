//! The per-user registry values Windows needs to show Bitwire's toasts and
//! hand their activations back, written at every start as the Windows App SDK
//! does for unpackaged apps, so a build that was never installed works too.
//! An elevated Bitwire registers no activator (ARCHITECTURE §13).

use std::ffi::{OsStr, OsString};

pub const ACTIVATED_ARGUMENT: &str = "-ToastActivated";

pub const ICON_FILE: &str = "notification.png";

/// Release and debug builds may both be on one machine.
const RELEASE_ACTIVATOR: &str = "{8675D4F4-422C-4FB9-A72A-A421E8C084B0}";
const DEBUG_ACTIVATOR: &str = "{277362F7-1A40-4297-BA32-0763DF0FC922}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    ActionCenter,
    /// Windows would start the executable unelevated for an Action Center
    /// activation, a second Bitwire beside the elevated one.
    ScreenOnly,
}

pub fn reach_of(is_elevated: bool) -> Reach {
    if is_elevated {
        Reach::ScreenOnly
    } else {
        Reach::ActionCenter
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub app_id: String,
    /// The class id, braced.
    pub activator: &'static str,
}

/// Distinct from the installers' shortcut, whose AppUserModelID is the bundle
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

/// Paths stay as the system gave them, since a Windows path need not be valid UTF-16.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub display_name: String,
    pub icon: OsString,
    pub executable: OsString,
}

/// An empty name is the key's default value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub key: String,
    pub name: &'static str,
    pub data: OsString,
}

fn server_command(executable: &OsStr) -> OsString {
    let mut command = OsString::from("\"");
    command.push(executable);
    command.push(format!("\" {ACTIVATED_ARGUMENT}"));
    command
}

/// The installers remove it.
pub fn app_key(identity: &Identity) -> String {
    format!(r"Software\Classes\AppUserModelId\{}", identity.app_id)
}

/// The installers remove it.
pub fn class_key(identity: &Identity) -> String {
    format!(r"Software\Classes\CLSID\{}", identity.activator)
}

const CUSTOM_ACTIVATOR: &str = "CustomActivator";

pub fn values(identity: &Identity, app: &App, reach: Reach) -> Vec<Value> {
    let app_key = app_key(identity);
    let value = |key: &str, name, data: OsString| Value {
        key: key.to_owned(),
        name,
        data,
    };
    let mut values = vec![
        value(&app_key, "DisplayName", app.display_name.clone().into()),
        value(&app_key, "IconUri", app.icon.clone()),
    ];
    if reach == Reach::ActionCenter {
        let server_key = format!(r"{}\LocalServer32", class_key(identity));
        values.push(value(&app_key, CUSTOM_ACTIVATOR, identity.activator.into()));
        values.push(value(&server_key, "", server_command(&app.executable)));
    }
    values
}

/// An elevated run takes away the activator an unelevated one named.
pub fn removed(identity: &Identity, reach: Reach) -> Vec<(String, &'static str)> {
    match reach {
        Reach::ActionCenter => Vec::new(),
        Reach::ScreenOnly => vec![(app_key(identity), CUSTOM_ACTIVATOR)],
    }
}
