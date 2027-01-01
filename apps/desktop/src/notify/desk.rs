//! The port through which notifications reach the system and the rest of the shell.

use tauri::{AppHandle, Runtime, Wry};

use super::content::{Effect, Notification};
use super::{Permission, effect, platform, refused};
use crate::activation::Given;

const OFF: &str = "Notifications are turned off for Bitwire.";

pub trait Desk<R: Runtime>: Send + Sync {
    /// A refusal is told through the notifier.
    fn show(&self, app: &AppHandle<R>, notification: Notification);
    fn stop(&self, app: &AppHandle<R>);
    fn run(&self, app: &AppHandle<R>, effect: Effect, given: Given);
}

pub struct System;

impl Desk<Wry> for System {
    fn show(&self, app: &AppHandle, notification: Notification) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(cause) = show_or_refuse(&app, &notification).await {
                refused(&app, Some(&notification.id), &cause);
            }
        });
    }

    fn stop(&self, app: &AppHandle) {
        platform::stop(app);
    }

    fn run(&self, app: &AppHandle, effect: Effect, given: Given) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { effect::run(&app, &effect, given).await });
    }
}

/// Some systems accept a toast and drop it, so refuse up front when notifications are off.
async fn show_or_refuse(app: &AppHandle, notification: &Notification) -> Result<(), String> {
    let is_off =
        notification.kind.must_reach() && matches!(platform::permission(app).await, Ok(Permission::Denied));
    if is_off {
        return Err(OFF.to_owned());
    }
    platform::show(app, notification).await
}
