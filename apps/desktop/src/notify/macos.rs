//! Notifications through `UNUserNotificationCenter`, which needs the packaged
//! app: the center refuses a process that has no bundle (ARCHITECTURE §13).

use mac_usernotifications as center;
use mac_usernotifications::AuthorizationStatus;
use tauri::AppHandle;

use super::content::{Answer, Notification, Response};
use super::notifier::ANSWERABLE;
use super::{Permission, answer};

const DENIED: &str = "Notifications are turned off for Bitwire in System Settings.";

/// What the center's answer to "may Bitwire notify" comes to.
pub fn permission_of(status: AuthorizationStatus) -> Permission {
    match status {
        AuthorizationStatus::NotDetermined => Permission::Unknown,
        AuthorizationStatus::Denied => Permission::Denied,
        _ => Permission::Granted,
    }
}

/// Nothing to ready: the system knows the app from its bundle or its bus name.
pub fn start(_app: &AppHandle) {}

pub fn stop(_app: &AppHandle) {}

pub async fn permission(_app: &AppHandle) -> Result<Permission, String> {
    let settings = center::get_notification_settings().await.map_err(failed)?;
    Ok(permission_of(settings.authorization_status))
}

/// Asks the person on the first notification, and refuses when they said no.
async fn ensure_allowed(app: &AppHandle) -> Result<(), String> {
    if permission(app).await? == Permission::Unknown && !center::request_auth().await.map_err(failed)? {
        return Err(DENIED.to_owned());
    }
    match permission(app).await? {
        Permission::Denied => Err(DENIED.to_owned()),
        _ => Ok(()),
    }
}

/// Shows it; the answer comes later, on a task that only waits.
pub async fn show(app: &AppHandle, notification: &Notification) -> Result<(), String> {
    ensure_allowed(app).await?;
    let content = &notification.content;
    let mut request = center::Notification::new()
        .title(&content.title)
        .message(&content.body)
        .default_sound()
        .timeout(ANSWERABLE);
    for action in &content.actions {
        request = request.action(center::Action::button(action.id, action.label));
    }
    let waiting = request.send().await.map_err(failed)?;
    let (app, id) = (app.clone(), notification.id.clone());
    tauri::async_runtime::spawn(async move {
        answer(&app, &Answer::in_run(id, response_of(waiting.response().await)));
    });
    Ok(())
}

fn response_of(heard: Result<center::NotificationResponse, center::Error>) -> Response {
    match heard {
        Ok(response) if response.is_default_action() => Response::Default,
        Ok(response) if response.is_dismiss_action() || response.is_timed_out() => Response::Closed,
        Ok(response) => Response::Action(response.action_identifier),
        Err(_) => Response::Closed,
    }
}

fn failed(error: center::Error) -> String {
    format!("Bitwire can't show a notification: {error}.")
}
