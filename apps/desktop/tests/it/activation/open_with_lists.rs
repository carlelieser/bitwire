//! A start's lists: a pipe with no writer is not waited on, and a list's
//! lines on another host are left out and counted.

use std::sync::Arc;

use bitwire_desktop::add::{Destination, Pending};
use bitwire_desktop::on_second_start;
use tauri::Manager;

use super::fakes::{FakeActivator, LINK, START, app};
use super::heard::{Captured, path};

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
        "bitwire: left out of the start's arguments, past 1 MiB or on another host: 4\n"
    );
}
