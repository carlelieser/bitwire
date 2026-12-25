//! A start's lists and files on another host: a pipe with no writer is not
//! waited on, a list's lines on another host are left out and counted, and
//! a file on another host opens nothing and is named for the main window.

use std::sync::Arc;

use bitwire_desktop::add::{Destination, Pending, Waiting};
use bitwire_desktop::refusals::Refusals;
use bitwire_desktop::{on_first_start, on_second_start};
use tauri::Manager;

use super::fakes::{FakeActivator, LINK, START, app, arguments};
use super::heard::{Captured, heard, path, times};

/// The open that waits for a writer never returns here, so the bound only
/// ends a failing run; a passing one answers at once.
#[cfg(unix)]
#[test]
fn a_list_name_that_is_a_pipe_with_no_writer_is_not_waited_on() {
    use std::sync::mpsc;
    use std::time::Duration;

    let folder = tempfile::tempdir().expect("folder");
    let list = folder.path().join("links.txt");
    let name = std::ffi::CString::new(path(&list)).expect("name");
    #[allow(unsafe_code, reason = "mkfifo through libc")]
    // SAFETY: `name` is a NUL-terminated path that outlives the call.
    let made = unsafe { libc::mkfifo(name.as_ptr(), 0o600) };
    assert_eq!(made, 0, "{}", std::io::Error::last_os_error());
    let (sent, read) = mpsc::channel();

    std::thread::spawn(move || drop(sent.send(bitwire_desktop::opened::read_list(&list))));

    assert_eq!(read.recv_timeout(Duration::from_secs(30)), Ok(None));
}

#[test]
fn a_lists_lines_on_another_host_are_left_out_and_counted() {
    let captured = Captured::start();
    let folder = tempfile::tempdir().expect("folder");
    let list = folder.path().join("links.txt");
    let lines = [
        LINK,
        r"\\server\share\one.iso",
        "//server/share/two.iso",
        "file://server/share/three.iso",
        r"  \\?\UNC\server\share\four.iso",
    ];
    std::fs::write(&list, lines.join("\n")).expect("list");
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    assert_eq!(app.state::<Pending>().take(Destination::Sheet).text, LINK);
    assert_eq!(
        captured.written(),
        "bitwire: left out of an opened list: 4 links to files not on this computer's own drives\n"
    );
}

/// Only each file's own name goes to the window, and nothing to a log line.
#[test]
fn a_file_on_another_host_opens_nothing_and_is_named_for_the_main_window() {
    let captured = Captured::start();
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let (refused, requests) = (heard(&app, "start-refused"), heard(&app, "add-download"));

    on_second_start(
        app.handle(),
        arguments(&[
            START,
            r"\\server\share\links.txt",
            "file://host/share/notes.iso",
            r"\\server\share",
        ]),
    );

    assert_eq!(app.state::<Refusals>().take(), ["links.txt", "notes.iso"]);
    assert_eq!((times(&refused), times(&requests)), (1, 0));
    assert_eq!(
        app.state::<Pending>().take(Destination::Sheet),
        Waiting::default()
    );
    assert_eq!(captured.written(), "");
}

/// A first start's names wait for the main window's page, which takes them
/// as it starts; a link given with them still waits for the dialog.
#[test]
fn a_first_starts_files_on_another_host_wait_for_the_main_window() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_first_start(
        app.handle(),
        &arguments(&[START, LINK, r"\\server\share\links.txt"]),
    );

    assert_eq!(app.state::<Refusals>().take(), ["links.txt"]);
    assert_eq!(app.state::<Pending>().take(Destination::Sheet).text, LINK);
}
