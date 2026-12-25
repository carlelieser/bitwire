//! The shell's own lines, as its shipped sites write them (FEATURES F-7.3):
//! what failed and why by kind, never a notification's text, which names a
//! job, nor the system's cause, which can quote it.

use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::activation::{System, WindowActivator};
use bitwire_desktop::notify::content::Switches;
use bitwire_desktop::notify::wording::AddedJob;
use bitwire_desktop::{logged, notify, tray};
use tokio::sync::Notify;

use super::support::{FakeDesk, app};

const SENTINEL: &str = "S3NT1NEL";

/// The lines the shell writes, once `logged` writes here, and a signal
/// each write gives.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>, Arc<Notify>);

impl Captured {
    fn start() -> Self {
        let captured = Self::default();
        logged::write_to(Box::new(captured.clone()));
        captured
    }

    fn lines(&self) -> Vec<String> {
        let bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Once a whole line is written.
    async fn line_written(&self) {
        while !self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&b'\n')
        {
            self.1.notified().await;
        }
    }
}

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        self.1.notify_one();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_refused_notification_is_logged_without_its_cause_or_the_job() {
    let captured = Captured::start();
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    notify::apply_switches(app.handle(), Switches::default());
    desk.refuse_with(&format!("Notifications are off; {SENTINEL}.iso was not shown."));
    let job = AddedJob {
        id: format!("id-{SENTINEL}"),
        name: format!("{SENTINEL}.iso"),
    };

    notify::announce_added(app.handle(), &[job], None);

    let lines = captured.lines();
    assert!(!lines.is_empty(), "nothing was logged");
    for line in &lines {
        assert!(!line.contains(SENTINEL), "a line leaks: {line}");
        assert!(
            line.starts_with("bitwire: a notification was refused ("),
            "{line}"
        );
    }
}

#[test]
fn the_shells_line_for_a_callback_that_panics_names_what_it_is_not_its_message() {
    let captured = Captured::start();

    notify::unwind::contained("a notification callback", || panic!("{SENTINEL}.iso"));

    assert_eq!(
        captured.lines(),
        ["bitwire: a notification callback (it panicked; the system is answered all the same)"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tray_logs_the_step_it_cannot_take_never_the_sentence_why() {
    let captured = Captured::start();
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    // No engine listens: its record names an endpoint no one answers.
    let data_dir = dir.path().join(SENTINEL);
    std::fs::create_dir(&data_dir).expect("data folder");
    let app = app(&desk, &data_dir);

    let following = tokio::spawn(tray::follow(app.handle().clone(), data_dir));
    captured.line_written().await;
    following.abort();

    let lines = captured.lines();
    assert!(!lines.is_empty(), "nothing was logged");
    for line in &lines {
        assert!(!line.contains(SENTINEL), "a line leaks: {line}");
        assert_eq!(
            line,
            "bitwire: the tray can't open the engine's updates (the engine did not answer)"
        );
    }
}

/// The system's window lines go where every other line of the shell goes,
/// whole (#296).
#[test]
fn a_window_line_of_the_system_reaches_the_shells_sink_whole() {
    let captured = Captured::start();
    let line = "info window.attention window=main trigger=tray reason=no_focus_after_500ms";

    WindowActivator::<tauri::Wry>::report(&System, line);

    assert_eq!(captured.lines(), [format!("bitwire: {line}")]);
}
