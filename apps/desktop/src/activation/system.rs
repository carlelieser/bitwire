//! The system's own way to bring a window forward.

use tauri::WebviewWindow;

use super::{Observed, WindowActivator};

pub struct System;

#[cfg(target_os = "linux")]
impl WindowActivator<tauri::Wry> for System {
    fn focus(&self, window: &WebviewWindow) -> tauri::Result<()> {
        window.set_focus()
    }

    fn present(&self, window: &WebviewWindow, token: Option<&str>) -> tauri::Result<()> {
        super::linux::present(window, token)
    }

    fn set_attention(&self, window: &WebviewWindow, is_wanted: bool) -> tauri::Result<()> {
        let request = is_wanted.then_some(tauri::UserAttentionType::Informational);
        window.request_user_attention(request)
    }

    fn observe(&self, window: &WebviewWindow) -> Option<Observed> {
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

    fn set_attention(&self, _window: &WebviewWindow, _is_wanted: bool) -> tauri::Result<()> {
        Ok(())
    }

    fn observe(&self, _window: &WebviewWindow) -> Option<Observed> {
        None
    }

    fn report(&self, line: &str) {
        eprintln!("bitwire: {line}");
    }
}
