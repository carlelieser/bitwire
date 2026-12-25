//! Says what went wrong in something the person did outside a window, such
//! as from the tray menu or a notification.

use tauri::{AppHandle, Runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::activation::{Activation, Trigger};
use crate::window;

/// Shows `cause` over the main window, since a message of its own would
/// look like the system's; `trigger` asked for what failed.
pub fn show<R: Runtime>(app: &AppHandle<R>, cause: &str, trigger: Trigger) {
    window::show(app, &Activation::by(trigger));
    let message = app
        .dialog()
        .message(cause)
        .title("Bitwire")
        .kind(MessageDialogKind::Error);
    let message = match window::main(app) {
        Some(window) => message.parent(&window),
        None => message,
    };
    message.show(|_| ());
}
