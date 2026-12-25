//! What a start's arguments never do: open the dialog with nothing to put
//! in it, wait on a pipe, read a device, read past 1 MiB in all, or leave a
//! new add window without the start's token.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use bitwire_desktop::activation::with_token;
use bitwire_desktop::add::{Destination, Pending};
use bitwire_desktop::on_second_start;
use tauri::test::MockRuntime;
use tauri::{App, Listener, Manager};

use super::fakes::{FakeActivator, LINK, START, app, app_without_windows, arguments, presented};

/// How many times the shell has told a window to open the add dialog.
fn add_requests(app: &App<MockRuntime>) -> Arc<AtomicUsize> {
    let count = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&count);
    app.listen_any("add-download", move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
    });
    count
}

#[test]
fn a_start_with_nothing_to_open_opens_no_dialog() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let requests = add_requests(&app);

    on_second_start(app.handle(), arguments(&[START]));
    on_second_start(app.handle(), arguments(&[START, "notes.txt", "--hidden"]));
    assert_eq!(requests.load(Ordering::SeqCst), 0);
    on_second_start(app.handle(), arguments(&[START, LINK]));
    assert_eq!(requests.load(Ordering::SeqCst), 1);
}

/// The main window is gone, so the dialog gets a window of its own.
#[test]
fn a_new_add_window_comes_forward_with_the_starts_token() {
    let activator = Arc::new(FakeActivator::default());
    let app = app_without_windows(&activator);

    on_second_start(
        app.handle(),
        with_token(arguments(&[START, LINK]), Some("launcher-token")),
    );

    assert_eq!(activator.told(), [presented("add", Some("launcher-token"))]);
    let waiting = app.state::<Pending>().take(Destination::Standalone);
    assert_eq!(waiting.text, LINK);
}
