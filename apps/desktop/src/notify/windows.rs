//! Windows toasts through `tauri-winrt-notification`, the backend of
//! `notify-rust`, used directly so that every toast reports to one place
//! instead of holding a thread until it is answered (ARCHITECTURE §13).
//!
//! The library listens to the toast's own `Activated` event and registers no
//! COM activator, which Windows needs to hand over an activation from the
//! Action Center, so the buttons and the click work while the toast is on
//! the screen.

use tauri::AppHandle;
use tauri_winrt_notification::{Toast, ToastDismissalReason};
use windows::UI::Notifications::{NotificationSetting, ToastNotificationManager};
use windows::core::HSTRING;

use super::content::{Notification, Response};
use super::{Permission, answer};

/// The id the installer gives the Start menu shortcut, which toasts need
/// to show; a build that was not installed shows under PowerShell's.
fn app_id(app: &AppHandle) -> String {
    if cfg!(debug_assertions) {
        Toast::POWERSHELL_APP_ID.to_owned()
    } else {
        app.config().identifier.clone()
    }
}

pub async fn permission(app: &AppHandle) -> Result<Permission, String> {
    let id = HSTRING::from(app_id(app));
    let setting = ToastNotificationManager::CreateToastNotifierWithId(&id)
        .and_then(|notifier| notifier.Setting())
        .map_err(|error| format!("Bitwire can't ask whether it may notify: {error}."))?;
    Ok(if setting == NotificationSetting::Enabled {
        Permission::Granted
    } else {
        Permission::Denied
    })
}

pub async fn show(app: &AppHandle, notification: &Notification) -> Result<(), String> {
    let (app, notification) = (app.clone(), notification.clone());
    let shown = tauri::async_runtime::spawn_blocking(move || toast_of(&app, &notification).show()).await;
    shown
        .map_err(|error| format!("Bitwire can't show a notification: {error}."))?
        .map_err(|error| format!("Bitwire can't show a notification: {error:?}."))
}

fn toast_of(app: &AppHandle, notification: &Notification) -> Toast {
    let content = &notification.content;
    let mut toast = Toast::new(&app_id(app))
        .title(&content.title)
        .text1(&content.body);
    for action in &content.actions {
        toast = toast.add_button(action.label, action.id);
    }
    let (activated, dismissed) = (app.clone(), app.clone());
    let (id, closed_id) = (notification.id.clone(), notification.id.clone());
    toast
        .on_activated(move |action| {
            let response = action.map_or(Response::Default, Response::Action);
            answer(&activated, &id, response);
            Ok(())
        })
        .on_dismissed(move |reason| {
            if let Some(response) = dismissal(reason) {
                answer(&dismissed, &closed_id, response);
            }
            Ok(())
        })
}

/// A toast that timed out moved to the Action Center and is kept, as far as
/// the notifier keeps any, in case Windows still reports its activation; any
/// other dismissal is final.
fn dismissal(reason: Option<ToastDismissalReason>) -> Option<Response> {
    (reason != Some(ToastDismissalReason::TimedOut)).then_some(Response::Closed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toast_that_timed_out_is_still_waiting_and_any_other_is_closed() {
        assert_eq!(dismissal(Some(ToastDismissalReason::TimedOut)), None);
        for reason in [
            Some(ToastDismissalReason::UserCanceled),
            Some(ToastDismissalReason::ApplicationHidden),
            None,
        ] {
            assert_eq!(dismissal(reason), Some(Response::Closed));
        }
    }
}
