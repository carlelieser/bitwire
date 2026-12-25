//! What a hidden start's arguments open: a link or file shows the window,
//! `--hidden` or not; a file on another host opens nothing, so the window
//! stays hidden and keeps its name for when it is first shown; and a later
//! start's names go to the main window while that showing is still to come.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bitwire_desktop::activation::Given;
use bitwire_desktop::add::window::LABEL as ADD_WINDOW;
use bitwire_desktop::add::{Destination, Pending};
use bitwire_desktop::launch::{HIDDEN, is_hidden_first_start};
use bitwire_desktop::refusals::Refusals;
use bitwire_desktop::{FirstAppearance, on_first_start, on_second_start};
use bw_core::ports::ClockPort;
use tauri::{Listener, Manager, WebviewUrl, WebviewWindowBuilder};

use super::{hidden, start_before_its_windows};
use crate::activation::fakes::{LINK, START, arguments};
use crate::clock::ManualClock;

const REFUSED: &str = r"\\server\share\links.txt";

fn first_start(given: &[&str]) -> FirstAppearance {
    let clock: Arc<dyn ClockPort> = Arc::new(ManualClock::new());
    FirstAppearance::for_start(&arguments(given), Given::None, clock)
}

#[test]
fn a_hidden_first_start_with_a_link_or_file_shows_the_window() {
    for given in [[START, HIDDEN, LINK].as_slice(), &[START, HIDDEN, "--", LINK]] {
        assert!(!is_hidden_first_start(&arguments(given)), "{given:?}");
        assert!(!first_start(given).is_hidden_pending(), "{given:?}");
    }
    assert!(first_start(&[START, HIDDEN]).is_hidden_pending());
}

/// The page takes the names only while it is shown, so they wait for the
/// window's first showing (ARCHITECTURE §10.1).
#[test]
fn a_hidden_first_start_with_only_a_file_on_another_host_stays_hidden_and_keeps_its_name() {
    let given = [START, HIDDEN, REFUSED];
    let started = hidden();

    on_first_start(started.app.handle(), &arguments(&given));

    assert!(is_hidden_first_start(&arguments(&given)));
    assert!(first_start(&given).is_hidden_pending());
    assert_eq!(started.app.state::<Refusals>().take(), ["links.txt"]);
}

/// Whatever the file's type: a torrent, a list, or a file directly under the
/// host, as the person's own shell may write it (#541).
#[test]
fn a_hidden_first_start_keeps_the_name_of_each_kind_of_file_on_another_host() {
    for (given, name) in [
        ("file://otherhost/x.torrent", "x.torrent"),
        ("file://otherhost/tmp/qa-start/links.txt", "links.txt"),
    ] {
        let given = [START, HIDDEN, given];
        let started = hidden();

        on_first_start(started.app.handle(), &arguments(&given));

        assert!(first_start(&given).is_hidden_pending(), "{given:?}");
        assert_eq!(started.app.state::<Refusals>().take(), [name], "{given:?}");
    }
}

#[test]
fn a_later_starts_names_go_to_the_main_window_before_it_first_shows() {
    let started = start_before_its_windows(true);
    let add = WebviewWindowBuilder::new(&started.app, ADD_WINDOW, WebviewUrl::default())
        .build()
        .expect("add window");
    let heard = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&heard);
    add.listen("start-refused", move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
    });

    on_second_start(started.app.handle(), arguments(&[START, LINK, REFUSED]));

    assert_eq!(heard.load(Ordering::SeqCst), 0);
    assert_eq!(started.app.state::<Refusals>().take(), ["links.txt"]);
    assert_eq!(started.app.state::<Pending>().take(Destination::Sheet).text, LINK);
}
