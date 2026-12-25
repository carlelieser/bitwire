//! A list of links with no link in it, given by a start or dropped on the
//! Dock icon, opens no add dialog: the window the person is looking at tells
//! them by the file's name (FEATURES F-1.3, #431).

use std::path::PathBuf;
use std::sync::Arc;

use bitwire_desktop::add::{Destination, Pending, Waiting};
use bitwire_desktop::refusals::Refusals;
use bitwire_desktop::{on_dropped, on_first_start, on_second_start};
use tauri::test::MockRuntime;
use tauri::{App, Manager};

use super::fakes::{FakeActivator, LINK, START, app, presented};
use super::heard::{heard, path, times};

/// A file `name` in `folder` holding `text`.
fn written(folder: &tempfile::TempDir, name: &str, text: &str) -> PathBuf {
    let file = folder.path().join(name);
    std::fs::write(&file, text).expect("list");
    file
}

fn dropped(files: &[&PathBuf]) -> Vec<tauri::Url> {
    files
        .iter()
        .map(|file| tauri::Url::from_file_path(file).expect("file url"))
        .collect()
}

/// The names of empty lists the shell holds; none after.
fn told_empty(app: &App<MockRuntime>) -> Vec<String> {
    app.state::<Refusals>().take_empty()
}

fn sheet(app: &App<MockRuntime>) -> Waiting {
    app.state::<Pending>().take(Destination::Sheet)
}

/// E1: the window shows by itself at a start, and takes the name as its page
/// starts.
#[test]
fn a_first_start_with_an_empty_list_opens_no_dialog_and_tells_its_name() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", "");
    let app = app(&Arc::new(FakeActivator::default()));
    let told = heard(&app, "start-empty");

    on_first_start(app.handle(), &[START.to_owned(), path(&list)]);

    assert_eq!(sheet(&app), Waiting::default());
    assert_eq!(
        (told_empty(&app), times(&told)),
        (vec!["links.txt".to_owned()], 1)
    );
}

/// E2: the window comes forward so the person sees the toast.
#[test]
fn a_second_start_with_an_empty_list_opens_no_dialog_and_tells_its_name_in_the_main_window() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", "");
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let (told, requests) = (heard(&app, "start-empty"), heard(&app, "add-download"));

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    assert_eq!(sheet(&app), Waiting::default());
    assert_eq!((times(&requests), times(&told)), (0, 1));
    assert_eq!(told_empty(&app), ["links.txt"]);
    assert!(activator.told().contains(&presented("main", None)));
}

/// E3: a drop follows the person's own setting, but an empty list is never
/// given to the dialog.
#[test]
fn an_empty_list_dropped_on_the_dock_icon_opens_no_dialog_and_tells_its_name() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", "");
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let (told, requests) = (heard(&app, "start-empty"), heard(&app, "add-download"));

    on_dropped(app.handle(), &dropped(&[&list]));

    assert_eq!(sheet(&app), Waiting::default());
    assert_eq!((times(&requests), times(&told)), (0, 1));
    assert_eq!(told_empty(&app), ["links.txt"]);
    assert!(activator.told().contains(&presented("main", None)));
}

/// E4: blank lines and comments, with a byte-order mark and CRLF line ends,
/// are no links.
#[test]
fn a_list_of_only_blank_lines_and_comments_counts_as_empty() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(
        &folder,
        "notes.txt",
        "\u{feff}# links go here\r\n\r\n   \r\n  # more\r\n",
    );
    let app = app(&Arc::new(FakeActivator::default()));

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    assert_eq!(sheet(&app), Waiting::default());
    assert_eq!(told_empty(&app), ["notes.txt"]);
}

/// E5: a link among the comments opens the dialog as before, with nothing
/// told.
#[test]
fn a_list_with_a_link_among_its_comments_opens_the_dialog_and_tells_nothing() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", &format!("# mine\n\n{LINK}\n"));
    let app = app(&Arc::new(FakeActivator::default()));
    let requests = heard(&app, "add-download");

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    assert_eq!(times(&requests), 1);
    assert_eq!(told_empty(&app), Vec::<String>::new());
    assert!(sheet(&app).text.contains(LINK));
}

/// E6: each empty file is told by its own name, once each.
#[test]
fn two_empty_lists_given_together_are_each_told() {
    let folder = tempfile::tempdir().expect("folder");
    let (one, two) = (
        written(&folder, "one.txt", "\n"),
        written(&folder, "two.txt", "# none"),
    );
    let app = app(&Arc::new(FakeActivator::default()));
    let requests = heard(&app, "add-download");

    on_second_start(app.handle(), vec![START.to_owned(), path(&one), path(&two)]);

    assert_eq!(
        (times(&requests), told_empty(&app)),
        (0, vec!["one.txt".to_owned(), "two.txt".to_owned()])
    );
}

/// An empty list given with a list that has links: the dialog opens with
/// those, and the empty one is told besides.
#[test]
fn an_empty_list_given_with_a_list_of_links_is_told_and_the_dialog_opens_with_the_links() {
    let folder = tempfile::tempdir().expect("folder");
    let (empty, full) = (
        written(&folder, "empty.txt", ""),
        written(&folder, "full.txt", LINK),
    );
    let app = app(&Arc::new(FakeActivator::default()));

    on_second_start(app.handle(), vec![START.to_owned(), path(&empty), path(&full)]);

    assert_eq!(told_empty(&app), ["empty.txt"]);
    assert_eq!(
        sheet(&app),
        Waiting {
            text: LINK.to_owned(),
            is_from_start: true
        }
    );
}

/// A list whose only lines are on another host holds links, which were left
/// out: that is counted, never said to be empty.
#[test]
fn a_list_of_only_lines_on_another_host_is_not_called_empty() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", r"\\server\share\one.iso");
    let app = app(&Arc::new(FakeActivator::default()));

    on_first_start(app.handle(), &[START.to_owned(), path(&list)]);

    assert_eq!(told_empty(&app), Vec::<String>::new());
}
