//! A tray icon that can't be built, as with no session bus on Linux, means
//! no tray for the run and ends no start (#728).

use std::sync::Arc;

use tauri::{AppHandle, Manager, Runtime};

use crate::first_showing::before_first_appearance;
use crate::logged::{self, Why};
use crate::tray_host::{SystemTrayHost, TrayHost};

/// App state, present only when the tray icon could not be built.
pub struct NoTrayIcon;

pub fn follow_host<R: Runtime>(
    app: &AppHandle<R>,
    built: tauri::Result<()>,
    host: impl FnOnce() -> Arc<dyn TrayHost>,
) -> Result<(), Box<dyn std::error::Error>> {
    let host = match built {
        Ok(()) => host(),
        Err(_) => {
            // Fixed words: the error's text can name the bus's address.
            logged::failed(
                "can't build the tray icon",
                Why::Said("there is no tray this run"),
            );
            app.manage(NoTrayIcon);
            Arc::new(SystemTrayHost::none())
        }
    };
    before_first_appearance(app, host);
    Ok(())
}
