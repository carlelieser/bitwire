//! A list of links whose every link names a file that isn't on one of this
//! computer's own drives opens no add dialog, and the window the person is
//! looking at tells them by the file's name; `#` comment lines and blank
//! lines of a list are dropped, never shown as rows (P-149, #610).

use std::path::PathBuf;
use std::sync::Arc;

use bitwire_desktop::add::{Destination, Pending, Waiting};
use bitwire_desktop::refusals::Refusals;
use bitwire_desktop::{on_dropped, on_first_start, on_second_start};
use tauri::test::MockRuntime;
use tauri::{App, Manager};

use super::fakes::{FakeActivator, LINK, START, app, presented};
use super::heard::{Captured, heard, path, times};

const ELSEWHERE: &str = r"\\server\share\one.iso";
const OTHER: &str = "file://server/share/two.iso";

fn written(folder: &tempfile::TempDir, name: &str, text: &str) -> PathBuf {
    let file = folder.path().join(name);
    std::fs::write(&file, text).expect("list");
    file
}

fn told(app: &App<MockRuntime>) -> Vec<String> {
    app.state::<Refusals>().take_elsewhere()
}

fn sheet(app: &App<MockRuntime>) -> Waiting {
    app.state::<Pending>().take(Destination::Sheet)
}

fn url(file: &PathBuf) -> tauri::Url {
    tauri::Url::from_file_path(file).expect("file url")
}

/// L1, a first start: the main window takes the name as its page starts.
#[test]
fn a_first_start_with_a_list_of_only_other_drive_links_opens_no_dialog_and_tells_its_name() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", &format!("{ELSEWHERE}\n{OTHER}\n"));
    let app = app(&Arc::new(FakeActivator::default()));
    let heard_elsewhere = heard(&app, "start-elsewhere");

    on_first_start(app.handle(), &[START.to_owned(), path(&list)]);

    assert_eq!(sheet(&app), Waiting::default());
    assert_eq!(
        (told(&app), times(&heard_elsewhere)),
        (vec!["links.txt".to_owned()], 1)
    );
}

/// L1, a second start: the window comes forward, and the list is not said
/// to be empty.
#[test]
fn a_second_start_with_a_list_of_only_other_drive_links_opens_no_dialog_and_tells_its_name() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", ELSEWHERE);
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let (heard_elsewhere, requests) = (heard(&app, "start-elsewhere"), heard(&app, "add-download"));

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    assert_eq!(sheet(&app), Waiting::default());
    assert_eq!((times(&requests), times(&heard_elsewhere)), (0, 1));
    assert_eq!(told(&app), ["links.txt"]);
    assert_eq!(app.state::<Refusals>().take_empty(), Vec::<String>::new());
    assert!(activator.told().contains(&presented("main", None)));
}

/// L1, a drop: a Dock drop leaves the lines on another host out too.
#[test]
fn a_list_of_only_other_drive_links_dropped_on_the_dock_icon_opens_no_dialog_and_tells_its_name() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", ELSEWHERE);
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let (heard_elsewhere, requests) = (heard(&app, "start-elsewhere"), heard(&app, "add-download"));

    on_dropped(app.handle(), &[url(&list)]);

    assert_eq!(sheet(&app), Waiting::default());
    assert_eq!((times(&requests), times(&heard_elsewhere)), (0, 1));
    assert_eq!(told(&app), ["links.txt"]);
    assert!(activator.told().contains(&presented("main", None)));
}

/// L1: comments and blanks around the links on another host change nothing.
#[test]
fn comments_and_blank_lines_around_other_drive_links_still_open_no_dialog() {
    let folder = tempfile::tempdir().expect("folder");
    let text = format!("# mine\n\n{ELSEWHERE}\n   \n  # more\n");
    let list = written(&folder, "mixed.txt", &text);
    let app = app(&Arc::new(FakeActivator::default()));

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    assert_eq!(sheet(&app), Waiting::default());
    assert_eq!(told(&app), ["mixed.txt"]);
}

/// L2: the dialog opens with the links left; the lines left out are only
/// counted in the log, and nothing is told.
#[test]
fn a_list_with_some_links_left_opens_the_dialog_and_logs_only_a_count() {
    let captured = Captured::start();
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", &format!("{ELSEWHERE}\n{LINK}\n{OTHER}"));
    let app = app(&Arc::new(FakeActivator::default()));

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    assert_eq!(sheet(&app).text, LINK);
    assert_eq!(told(&app), Vec::<String>::new());
    assert_eq!(
        captured.written(),
        "bitwire: left out of an opened list: 2 links to files not on this computer's own drives\n"
    );
}

/// L2, a drop: the same, with its own count line.
#[test]
fn a_dropped_list_with_some_links_left_opens_the_dialog_with_them_and_logs_a_count() {
    let captured = Captured::start();
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", &format!("{ELSEWHERE}\n{LINK}"));
    let app = app(&Arc::new(FakeActivator::default()));

    on_dropped(app.handle(), &[url(&list)]);

    assert_eq!(sheet(&app).text, LINK);
    assert_eq!(told(&app), Vec::<String>::new());
    assert_eq!(
        captured.written(),
        "bitwire: left out of a dropped list: 1 links to files not on this computer's own drives\n"
    );
}

/// L3 and L4: comment lines and blank lines are dropped, silently, with the
/// links in order.
#[test]
fn comment_and_blank_lines_of_a_list_with_links_are_not_in_the_dialog() {
    let captured = Captured::start();
    let folder = tempfile::tempdir().expect("folder");
    let text = format!("# first\n\n{LINK}\n   \n\t# indented\nhttps://a.example/two.iso\n#last");
    let list = written(&folder, "links.txt", &text);
    let app = app(&Arc::new(FakeActivator::default()));

    on_first_start(app.handle(), &[START.to_owned(), path(&list)]);

    assert_eq!(sheet(&app).text, format!("{LINK}\nhttps://a.example/two.iso"));
    assert_eq!((told(&app), captured.written()), (Vec::new(), String::new()));
}

/// L3, a drop.
#[test]
fn comment_lines_of_a_dropped_list_with_links_are_not_in_the_dialog() {
    let folder = tempfile::tempdir().expect("folder");
    let list = written(&folder, "links.txt", &format!("# note\n{LINK}\n"));
    let app = app(&Arc::new(FakeActivator::default()));

    on_dropped(app.handle(), &[url(&list)]);

    assert_eq!(sheet(&app).text, LINK);
}

/// A list left out as other-drive with an empty one and a list of links:
/// each is told by its own channel, and the dialog opens with the links.
#[test]
fn an_other_drive_list_given_with_a_list_of_links_is_told_and_the_dialog_opens() {
    let folder = tempfile::tempdir().expect("folder");
    let (other, full) = (
        written(&folder, "other.txt", ELSEWHERE),
        written(&folder, "full.txt", LINK),
    );
    let app = app(&Arc::new(FakeActivator::default()));

    on_second_start(app.handle(), vec![START.to_owned(), path(&other), path(&full)]);

    assert_eq!(told(&app), ["other.txt"]);
    assert_eq!(sheet(&app).text, LINK);
}
