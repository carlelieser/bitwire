//! Notifications through `UNUserNotificationCenter`, which needs the packaged
//! app: the center refuses a process that has no bundle (ARCHITECTURE §13).

use std::time::Duration;

use mac_usernotifications as center;
use mac_usernotifications::AuthorizationStatus;

use tauri::AppHandle;

use super::{Notification, Permission, Response};

/// How long the person has to activate a notification before it is taken off the screen and forgotten.
const STAYS: Duration = Duration::from_secs(24 * 60 * 60);

pub struct Waiting(center::NotificationHandle);

impl Waiting {
    pub async fn response(self) -> Response {
        match self.0.response().await {
            Ok(response) if response.is_default_action() => Response::Default,
            Ok(response) if response.is_dismiss_action() || response.is_timed_out() => Response::Closed,
            Ok(response) => Response::Action(response.action_identifier),
            Err(_) => Response::Closed,
        }
    }
}

/// What the center's answer to "may Bitwire notify" comes to.
pub fn permission_of(status: AuthorizationStatus) -> Permission {
    match status {
        AuthorizationStatus::NotDetermined => Permission::Unknown,
        AuthorizationStatus::Denied => Permission::Denied,
        _ => Permission::Granted,
    }
}

pub async fn permission() -> Result<Permission, String> {
    let settings = center::get_notification_settings().await.map_err(failed)?;
    Ok(permission_of(settings.authorization_status))
}

/// Asks the person on the first notification, and refuses when they said no.
async fn ensure_allowed() -> Result<(), String> {
    if permission().await? == Permission::Unknown && !center::request_auth().await.map_err(failed)? {
        return Err(DENIED.to_owned());
    }
    match permission().await? {
        Permission::Denied => Err(DENIED.to_owned()),
        _ => Ok(()),
    }
}

const DENIED: &str = "Notifications are turned off for Bitwire in System Settings.";

pub async fn show(_app: &AppHandle, notification: &Notification) -> Result<Waiting, String> {
    ensure_allowed().await?;
    let mut request = center::Notification::new()
        .title(&notification.title)
        .message(&notification.body)
        .default_sound()
        .timeout(STAYS);
    for action in &notification.actions {
        request = request.action(center::Action::button(&action.id, &action.label));
    }
    request.send().await.map(Waiting).map_err(failed)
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
