//! Notifications through `UNUserNotificationCenter`, which needs the packaged
//! app: the center refuses a process that has no bundle (ARCHITECTURE §13).

use std::time::Duration;

use mac_usernotifications as center;
use mac_usernotifications::AuthorizationStatus;
use tauri::AppHandle;

use super::content::{Notification, Response};
use super::{Permission, answer};

/// How long the person has to activate a notification before it is taken off the screen and forgotten.
const STAYS: Duration = Duration::from_secs(24 * 60 * 60);

const DENIED: &str = "Notifications are turned off for Bitwire in System Settings.";

/// What the center's answer to "may Bitwire notify" comes to.
fn permission_of(status: AuthorizationStatus) -> Permission {
    match status {
        AuthorizationStatus::NotDetermined => Permission::Unknown,
        AuthorizationStatus::Denied => Permission::Denied,
        _ => Permission::Granted,
    }
}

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
        .timeout(STAYS);
    for action in &content.actions {
        request = request.action(center::Action::button(action.id, action.label));
    }
    let waiting = request.send().await.map_err(failed)?;
    let (app, id) = (app.clone(), notification.id.clone());
    tauri::async_runtime::spawn(async move {
        answer(&app, &id, response_of(waiting.response().await));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_person_who_was_not_asked_is_unknown_and_one_who_said_no_is_denied() {
        assert_eq!(
            permission_of(AuthorizationStatus::NotDetermined),
            Permission::Unknown
        );
        assert_eq!(permission_of(AuthorizationStatus::Denied), Permission::Denied);
    }

    #[test]
    fn every_kind_of_yes_is_granted() {
        for status in [
            AuthorizationStatus::Authorized,
            AuthorizationStatus::Provisional,
            AuthorizationStatus::Ephemeral,
        ] {
            assert_eq!(permission_of(status), Permission::Granted);
        }
    }
}
