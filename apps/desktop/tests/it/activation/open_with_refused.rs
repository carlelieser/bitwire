//! Where a start's files on another host are told, and a list's lines led by
//! a byte-order mark: the window the person is looking at hears the names,
//! and a mark never carries a network line past the rule.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bitwire_desktop::add::window::LABEL as ADD_WINDOW;
use bitwire_desktop::add::{Destination, Pending};
use bitwire_desktop::refusals::Refusals;
use bitwire_desktop::{on_first_start, on_second_start};
use tauri::test::MockRuntime;
use tauri::{Listener, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::fakes::{FakeActivator, LINK, START, app, app_without_windows, arguments};
use super::heard::{Captured, path};
use crate::clock::ManualClock;

const REFUSED: &str = r"\\server\share\links.txt";

fn heard_by(window: &WebviewWindow<MockRuntime>) -> Arc<AtomicUsize> {
    let count = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&count);
    window.listen("start-refused", move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
    });
    count
}

/// The dialog opens in its own window, so that window tells the person. The
/// mock runtime reports every window shown, so the main window is gone here,
/// which sends the dialog to its own window as a hidden one does.
#[test]
fn refused_files_with_something_to_open_are_told_in_the_add_dialogs_window() {
    let activator = Arc::new(FakeActivator::default());
    let app = app_without_windows(&activator, &Arc::new(ManualClock::new()));
    let add = WebviewWindowBuilder::new(&app, ADD_WINDOW, WebviewUrl::default())
        .build()
        .expect("add window");
    let add_heard = heard_by(&add);

    on_second_start(app.handle(), arguments(&[START, LINK, REFUSED]));

    assert_eq!(add_heard.load(Ordering::SeqCst), 1);
    assert_eq!(app.state::<Refusals>().take(), ["links.txt"]);
    assert_eq!(app.state::<Pending>().take(Destination::Standalone).text, LINK);
}

/// With the dialog on the main window, or nothing else to open, the main
/// window comes forward and tells them; the add window hears nothing.
#[test]
fn refused_files_are_told_in_the_main_window_when_it_shows_the_dialog_or_nothing() {
    for given in [[START, LINK, REFUSED].as_slice(), &[START, REFUSED]] {
        let activator = Arc::new(FakeActivator::default());
        let app = app(&activator);
        let main = app.get_webview_window("main").expect("main window");
        let add = WebviewWindowBuilder::new(&app, ADD_WINDOW, WebviewUrl::default())
            .build()
            .expect("add window");
        let (main_heard, add_heard) = (heard_by(&main), heard_by(&add));

        on_second_start(app.handle(), arguments(given));

        assert_eq!(
            (
                main_heard.load(Ordering::SeqCst),
                add_heard.load(Ordering::SeqCst)
            ),
            (1, 0),
            "{given:?}"
        );
    }
}

/// A running instance tells a file on another host whatever its type or its
/// depth under the host, and opens nothing for it (#541).
#[test]
fn a_second_start_tells_each_kind_of_file_on_another_host_and_opens_nothing() {
    for (given, name) in [
        ("file://otherhost/x.torrent", "x.torrent"),
        ("file://otherhost/a/b/links.txt", "links.txt"),
    ] {
        let activator = Arc::new(FakeActivator::default());
        let app = app(&activator);
        let main = app.get_webview_window("main").expect("main window");
        let heard = heard_by(&main);

        on_second_start(app.handle(), arguments(&[START, given]));

        assert_eq!(heard.load(Ordering::SeqCst), 1, "{given}");
        assert_eq!(app.state::<Refusals>().take(), [name], "{given}");
        assert_eq!(
            app.state::<Pending>().take(Destination::Sheet).text,
            "",
            "{given}"
        );
    }
}

/// A start before any window is made keeps the names for the first one.
#[test]
fn a_first_starts_names_wait_for_a_window_not_made_yet() {
    let activator = Arc::new(FakeActivator::default());
    let app = app_without_windows(&activator, &Arc::new(ManualClock::new()));

    on_first_start(app.handle(), &arguments(&[START, REFUSED]));

    assert_eq!(app.state::<Refusals>().take(), ["links.txt"]);
}

/// Notepad and PowerShell 5 start a UTF-8 file with a byte-order mark.
#[test]
fn a_list_is_read_without_its_byte_order_mark() {
    let folder = tempfile::tempdir().expect("folder");
    let list = folder.path().join("links.txt");
    std::fs::write(&list, format!("\u{feff}{LINK}\n")).expect("list");

    assert_eq!(
        bitwire_desktop::opened::read_list(&list),
        Some(format!("{LINK}\n"))
    );
}

/// The dialog trims a mark from each line, so the rule must too: the first
/// line's and one that leads a later line.
#[test]
fn a_network_line_led_by_a_byte_order_mark_is_left_out_and_counted() {
    let captured = Captured::start();
    let folder = tempfile::tempdir().expect("folder");
    let list = folder.path().join("links.txt");
    let lines = [r"\\server\share\one.iso", LINK, "\u{feff}//server/share/two.iso"];
    std::fs::write(&list, format!("\u{feff}{}", lines.join("\n"))).expect("list");
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    assert_eq!(app.state::<Pending>().take(Destination::Sheet).text, LINK);
    assert_eq!(
        captured.written(),
        "bitwire: left out of an opened list: 2 links to files not on this computer's own drives\n"
    );
}
