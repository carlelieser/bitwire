//! U4, U5, U6: a start's, a second start's or a drop's files whose path
//! isn't valid text are not opened, and the window the person looks at is
//! told how many, once per start or drop (P-151); the other files go on as
//! usual (#617).

use std::sync::Arc;

use bitwire_desktop::add::{Destination, Pending};
use bitwire_desktop::opened::{NOT_UNICODE, against_folder, argument_text};
use bitwire_desktop::refusals::Refusals;
use bitwire_desktop::{on_first_start, on_second_start};
use tauri::test::MockRuntime;
use tauri::{App, Manager};

use super::fakes::{FakeActivator, LINK, START, app, arguments};
use super::heard::{heard, times};
use crate::not_unicode::{absolute, not_text};

fn told(app: &App<MockRuntime>) -> Vec<usize> {
    app.state::<Refusals>().take_not_unicode()
}

fn opened(app: &App<MockRuntime>) -> String {
    app.state::<Pending>().take(Destination::Sheet).text
}

/// 2 of 3 dropped: one toast's count, and the third opens the dialog.
#[test]
fn a_second_start_counts_its_files_that_arent_valid_text_and_opens_the_rest() {
    let app = app(&Arc::new(FakeActivator::default()));
    let heard_count = heard(&app, "start-not-unicode");
    let (one, third) = (absolute("one\u{FFFD}.torrent"), absolute("three.torrent"));

    on_second_start(app.handle(), arguments(&[START, &one, NOT_UNICODE, &third]));

    assert_eq!((told(&app), times(&heard_count)), (vec![2], 1));
    assert_eq!(opened(&app), third);
}

#[test]
fn a_second_start_with_one_such_file_counts_one_and_opens_nothing() {
    let app = app(&Arc::new(FakeActivator::default()));
    let requests = heard(&app, "add-download");

    on_second_start(app.handle(), arguments(&[START, NOT_UNICODE]));

    assert_eq!((told(&app), times(&requests)), (vec![1], 0));
}

/// Each start is its own toast.
#[test]
fn each_second_start_is_counted_on_its_own() {
    let app = app(&Arc::new(FakeActivator::default()));

    on_second_start(app.handle(), arguments(&[START, NOT_UNICODE]));
    on_second_start(app.handle(), arguments(&[START, NOT_UNICODE, NOT_UNICODE, LINK]));

    assert_eq!(told(&app), [1, 2]);
}

/// The first start reads its own arguments, so the file's text is never made.
#[test]
fn a_first_starts_file_that_isnt_valid_text_is_counted_for_the_main_window() {
    let app = app(&Arc::new(FakeActivator::default()));
    let argv = vec![START.to_owned(), argument_text(not_text()), LINK.to_owned()];

    on_first_start(app.handle(), &argv);

    assert_eq!(told(&app), [1]);
    assert_eq!(opened(&app), LINK);
}

/// U6: nothing is told when every file's path is valid text.
#[test]
fn a_start_whose_files_are_valid_text_tells_nothing() {
    let app = app(&Arc::new(FakeActivator::default()));
    let heard_count = heard(&app, "start-not-unicode");
    let file = absolute("Téléchargements-日本.torrent");

    on_second_start(app.handle(), arguments(&[START, &file]));

    assert_eq!((told(&app), times(&heard_count)), (vec![], 0));
    assert_eq!(opened(&app), file);
}

/// U5: a relative argument would be read against a folder that isn't valid
/// text; an absolute one goes on.
#[test]
fn a_second_start_from_a_folder_that_isnt_valid_text_counts_its_relative_files() {
    let app = app(&Arc::new(FakeActivator::default()));
    let third = absolute("three.torrent");

    on_second_start(
        app.handle(),
        against_folder(arguments(&[START, "film.torrent", &third]), NOT_UNICODE),
    );

    assert_eq!(told(&app), [1]);
    assert_eq!(opened(&app), third);
}

/// A `file:` link may carry, percent-encoded, bytes that are no UTF-8.
#[cfg(unix)]
#[test]
fn a_file_link_whose_path_isnt_valid_text_is_counted_not_opened() {
    let app = app(&Arc::new(FakeActivator::default()));
    let third = absolute("three.torrent");

    on_second_start(
        app.handle(),
        arguments(&[START, "file:///tmp/film%FF.torrent", &third]),
    );

    assert_eq!(told(&app), [1]);
    assert_eq!(opened(&app), third);
}

/// A drop on the Dock icon is told as a start is.
#[cfg(unix)]
#[test]
fn dropped_files_whose_path_isnt_valid_text_are_counted_not_opened() {
    let app = app(&Arc::new(FakeActivator::default()));
    let urls = [
        tauri::Url::parse("file:///tmp/film%FF.torrent").expect("url"),
        tauri::Url::parse("file:///tmp/other%FE.torrent").expect("url"),
        tauri::Url::from_file_path(absolute("three.torrent")).expect("url"),
    ];

    bitwire_desktop::on_dropped(app.handle(), &urls);

    assert_eq!(told(&app), [2]);
}

/// With nothing else to open, no empty dialog opens: the toast says why.
#[cfg(unix)]
#[test]
fn a_drop_of_only_such_files_opens_no_dialog() {
    let app = app(&Arc::new(FakeActivator::default()));
    let requests = heard(&app, "add-download");
    let urls = [tauri::Url::parse("file:///tmp/film%FF.torrent").expect("url")];

    bitwire_desktop::on_dropped(app.handle(), &urls);

    assert_eq!((told(&app), times(&requests)), (vec![1], 0));
}
