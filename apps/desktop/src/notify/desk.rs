//! What notifications ask of the system and of the rest of the shell: the
//! port through which the shell's own paths reach them, on any runtime.

use tauri::{AppHandle, Runtime, Wry};

use super::content::{Effect, Notification};
use super::{effect, platform, refused};

pub trait Desk<R: Runtime>: Send + Sync {
    /// Shows it; a refusal is told through the notifier.
    fn show(&self, app: &AppHandle<R>, notification: Notification);
    /// Bitwire quits: the system drops what no later run can answer.
    fn stop(&self, app: &AppHandle<R>);
    /// Does what an answered notification asked.
    fn run(&self, app: &AppHandle<R>, effect: Effect);
}

/// The system's notifications, and the shell's windows.
pub struct System;

impl Desk<Wry> for System {
    fn show(&self, app: &AppHandle, notification: Notification) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(cause) = platform::show(&app, &notification).await {
                refused(&app, Some(&notification.id), &cause);
            }
        });
    }

    fn stop(&self, app: &AppHandle) {
        platform::stop(app);
    }

    fn run(&self, app: &AppHandle, effect: Effect) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { effect::run(&app, &effect).await });
    }
}
