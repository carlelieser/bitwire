//! What a start's tests hear from the shell: the events it sends a window
//! and the lines it writes.

use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::logged;
use tauri::test::MockRuntime;
use tauri::{App, Listener};

/// How many times the shell has sent `event` to any window.
pub(super) fn heard(app: &App<MockRuntime>, event: &str) -> Arc<AtomicUsize> {
    let count = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&count);
    app.listen_any(event, move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
    });
    count
}

pub(super) fn times(count: &AtomicUsize) -> usize {
    count.load(Ordering::SeqCst)
}

pub(super) fn path(path: &Path) -> String {
    path.display().to_string()
}

/// The lines the shell writes, once `logged` writes here.
#[derive(Clone, Default)]
pub(super) struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    pub(super) fn start() -> Self {
        let captured = Self::default();
        logged::write_to(Box::new(captured.clone()));
        captured
    }

    pub(super) fn written(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap_or_else(PoisonError::into_inner)).into_owned()
    }
}

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
