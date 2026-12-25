//! What a start's arguments never do: open the dialog with nothing to put
//! in it, wait on a pipe, read a device, read past 1 MiB in all, or leave a
//! new add window without the start's token.

use std::io::{self, Write};
use std::sync::Arc;

use bitwire_desktop::activation::with_token;
use bitwire_desktop::add::{Destination, Pending};
use bitwire_desktop::on_second_start;
use tauri::Manager;

use crate::clock::ManualClock;

use super::fakes::{FakeActivator, LINK, START, app, app_without_windows, arguments, presented};
use super::heard::{Captured, heard, path, times};

#[test]
fn a_start_with_nothing_to_open_opens_no_dialog() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let requests = heard(&app, "add-download");

    on_second_start(app.handle(), arguments(&[START]));
    on_second_start(app.handle(), arguments(&[START, "notes.txt", "--hidden"]));
    assert_eq!(times(&requests), 0);
    on_second_start(app.handle(), arguments(&[START, LINK]));
    assert_eq!(times(&requests), 1);
}

/// The main window is gone, so the dialog gets a window of its own.
#[test]
fn a_new_add_window_comes_forward_with_the_starts_token() {
    let activator = Arc::new(FakeActivator::default());
    let app = app_without_windows(&activator, &Arc::new(ManualClock::new()));

    on_second_start(
        app.handle(),
        with_token(arguments(&[START, LINK]), Some("launcher-token")),
    );

    assert_eq!(activator.told(), [presented("add", Some("launcher-token"))]);
    let waiting = app.state::<Pending>().take(Destination::Standalone);
    assert_eq!(waiting.text, LINK);
}

/// A device read as a list would be 1 MiB of NULs.
#[cfg(unix)]
#[test]
fn a_list_name_that_is_a_device_goes_in_as_its_path() {
    let folder = tempfile::tempdir().expect("folder");
    let list = folder.path().join("zeros.txt");
    std::os::unix::fs::symlink("/dev/zero", &list).expect("link");
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    let waiting = app.state::<Pending>().take(Destination::Sheet);
    assert_eq!(waiting.text, path(&list));
}

/// A writer, which would end an open that waits, sends a link: a start that
/// waited on the pipe would read it, so the test fails at once, never hangs.
#[cfg(unix)]
#[test]
fn a_list_name_that_is_a_pipe_goes_in_as_its_path_without_waiting() {
    let folder = tempfile::tempdir().expect("folder");
    let list = folder.path().join("links.txt");
    let name = std::ffi::CString::new(path(&list)).expect("name");
    #[allow(unsafe_code, reason = "mkfifo through libc")]
    // SAFETY: `name` is a NUL-terminated path that outlives the call.
    let made = unsafe { libc::mkfifo(name.as_ptr(), 0o600) };
    assert_eq!(made, 0, "{}", io::Error::last_os_error());
    let writer = list.clone();
    std::thread::spawn(move || {
        if let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).open(writer) {
            drop(pipe.write_all(b"https://a.example/piped.iso\n"));
        }
    });
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    let waiting = app.state::<Pending>().take(Destination::Sheet);
    assert_eq!(waiting.text, path(&list));
}

/// Two lists of 600 KiB pass 1 MiB: the second and the link after it are
/// left out, and one line counts them without naming them.
#[test]
fn a_start_reads_1_mib_in_all_and_counts_what_it_leaves_out() {
    let captured = Captured::start();
    let folder = tempfile::tempdir().expect("folder");
    let line = "https://a.example/listed.iso\n";
    let lists = [folder.path().join("one.txt"), folder.path().join("two.txt")];
    for list in &lists {
        std::fs::write(list, line.repeat(600 * 1024 / line.len())).expect("list");
    }
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(
        app.handle(),
        vec![
            START.to_owned(),
            path(&lists[0]),
            path(&lists[1]),
            LINK.to_owned(),
        ],
    );

    let text = app.state::<Pending>().take(Destination::Sheet).text;
    assert_eq!(text.lines().count(), 600 * 1024 / line.len());
    assert!(!text.contains(LINK));
    assert_eq!(
        captured.written(),
        "bitwire: left out of the start's arguments, past 1 MiB or on another host: 2\n"
    );
}
