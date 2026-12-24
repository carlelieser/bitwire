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

    fn ask_for_attention(&self, window: &WebviewWindow) -> tauri::Result<bool> {
        super::linux::ask_for_attention(window)
    }

    fn stop_asking_for_attention(&self, window: &WebviewWindow) -> tauri::Result<()> {
        super::linux::stop_asking_for_attention(window)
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

    /// Nothing to set here; `true` for a window without focus, as the line
    /// reports it.
    fn ask_for_attention(&self, window: &WebviewWindow) -> tauri::Result<bool> {
        Ok(!window.is_focused().unwrap_or(false))
    }

    fn stop_asking_for_attention(&self, _window: &WebviewWindow) -> tauri::Result<()> {
        Ok(())
    }

    fn observe(&self, _window: &WebviewWindow) -> Observed {
        Observed::Unknown
    }

    fn report(&self, line: &str) {
        eprintln!("bitwire: {line}");
    }
}
