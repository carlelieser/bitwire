//! Notifications on Windows (toasts) and Linux (D-Bus), through `notify-rust`
//! (ARCHITECTURE §13).

use notify_rust::Notification as Toast;

use tauri::AppHandle;

use super::{Notification, Permission, Response};

pub struct Waiting(notify_rust::NotificationHandle);

/// Neither system tells an app whether it may notify, so the answer is yes.
#[allow(clippy::unused_async)]
pub async fn permission() -> Result<Permission, String> {
    Ok(Permission::Granted)
}

pub async fn show(app: &AppHandle, notification: &Notification) -> Result<Waiting, String> {
    let identifier = app.config().identifier.clone();
    let notification = notification.clone();
    let shown =
        tauri::async_runtime::spawn_blocking(move || toast_of(&notification, &identifier).show()).await;
    shown
        .map_err(|error| format!("Bitwire can't show a notification: {error}."))?
        .map(Waiting)
        .map_err(|error| format!("Bitwire can't show a notification: {error}."))
}

/// The toast with its buttons; a click on the notification itself is a button named `default` where the system has no other word for it.
fn toast_of(notification: &Notification, _identifier: &str) -> Toast {
    let mut toast = Toast::new();
    toast.summary(&notification.title).body(&notification.body);
    #[cfg(target_os = "linux")]
    toast.action("default", "default");
    for action in &notification.actions {
        toast.action(&action.id, &action.label);
    }
    // An unpackaged build has no app id of its own to show under.
    #[cfg(windows)]
    if !cfg!(debug_assertions) {
        toast.app_id(_identifier);
    }
    toast
}

impl Waiting {
    /// Waits on a thread of its own, since the handle blocks until the person acts.
    pub async fn response(self) -> Response {
        tauri::async_runtime::spawn_blocking(move || wait(self.0))
            .await
            .unwrap_or(Response::Closed)
    }
}

#[cfg(target_os = "linux")]
fn wait(handle: notify_rust::NotificationHandle) -> Response {
    let mut response = Response::Closed;
    handle.wait_for_action(|action| {
        response = match action {
            "default" => Response::Default,
            "__closed" => Response::Closed,
            other => Response::Action(other.to_owned()),
        };
    });
    response
}

#[cfg(windows)]
fn wait(handle: notify_rust::NotificationHandle) -> Response {
    use notify_rust::NotificationResponse;
    let mut response = Response::Closed;
    let heard = handle.wait_for_response(|heard: &NotificationResponse| {
        response = match heard {
            NotificationResponse::Default => Response::Default,
            NotificationResponse::Action(id) => Response::Action(id.clone()),
            _ => Response::Closed,
        };
    });
    if heard.is_err() {
        return Response::Closed;
    }
    response
}
