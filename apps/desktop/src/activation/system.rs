//! The system's own way to bring a window forward.

use tauri::WebviewWindow;

use super::{Line, Observed, WindowActivator};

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

    fn report(&self, line: &Line) {
        crate::logged::window_line(line);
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

    /// Nothing is asked here, so the line says `has_urgency_hint=false`.
    fn ask_for_attention(&self, _window: &WebviewWindow) -> tauri::Result<bool> {
        Ok(false)
    }

    fn stop_asking_for_attention(&self, _window: &WebviewWindow) -> tauri::Result<()> {
        Ok(())
    }

    fn observe(&self, _window: &WebviewWindow) -> Observed {
        Observed::Unknown
    }

    fn report(&self, line: &Line) {
        crate::logged::window_line(line);
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};
    use std::sync::{Arc, Mutex, PoisonError};

    use super::super::report::attention_line;
    use super::{System, WindowActivator};
    use crate::activation::Trigger;

    /// What the shell's sink was given.
    #[derive(Clone, Default)]
    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl Write for Captured {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let mut written = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            written.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// The system's window lines go where every other line of the shell
    /// goes, whole (#296).
    #[test]
    fn a_window_line_of_the_system_reaches_the_shells_sink_whole() {
        let captured = Captured::default();
        crate::logged::write_to(Box::new(captured.clone()));

        WindowActivator::<tauri::Wry>::report(&System, &attention_line("main", Trigger::Tray));

        let written = captured.0.lock().unwrap_or_else(PoisonError::into_inner).clone();
        assert_eq!(
            String::from_utf8_lossy(&written),
            "bitwire: info window.attention window=main trigger=tray reason=no_focus_after_500ms\n"
        );
    }
}
