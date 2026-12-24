//! The system's own way to bring a window forward.

use tauri::WebviewWindow;

use super::{Observed, WindowActivator};

pub struct System;

/// GTK's own calls, on the main thread.
#[cfg(target_os = "linux")]
impl WindowActivator<tauri::Wry> for System {
    fn focus(&self, window: &WebviewWindow) -> tauri::Result<()> {
        window.set_focus()
    }

    fn present(&self, window: &WebviewWindow, token: Option<&str>) -> tauri::Result<()> {
        super::linux::present(window, token)
    }

    fn is_active(&self, window: &WebviewWindow) -> bool {
        super::linux::is_active(window)
    }

    fn set_attention(&self, window: &WebviewWindow, is_wanted: bool) -> tauri::Result<()> {
        super::linux::set_urgency_hint(window, is_wanted)
    }

    fn observe(&self, window: &WebviewWindow) -> Observed {
        super::linux::observe(window)
    }

    fn report(&self, line: &str) {
        eprintln!("bitwire: {line}");
    }
}

/// Focus is not guarded here: the window takes it, and asks for nothing.
#[cfg(not(target_os = "linux"))]
impl WindowActivator<tauri::Wry> for System {
    fn focus(&self, window: &WebviewWindow) -> tauri::Result<()> {
        window.set_focus()
    }

    fn present(&self, window: &WebviewWindow, _token: Option<&str>) -> tauri::Result<()> {
        window.set_focus()
    }

    fn is_active(&self, window: &WebviewWindow) -> bool {
        window.is_focused().unwrap_or(false)
    }

    fn set_attention(&self, _window: &WebviewWindow, _is_wanted: bool) -> tauri::Result<()> {
        Ok(())
    }

    fn observe(&self, _window: &WebviewWindow) -> Observed {
        Observed::Unknown
    }

    fn report(&self, line: &str) {
        eprintln!("bitwire: {line}");
    }
}
