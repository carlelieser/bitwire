//! A start handed links or files, as Linux and Windows hand them to the
//! app for **Open with** and a double-click (FEATURES F-1.3): they wait for
//! the add dialog, which the person confirms, and the shell's own flags,
//! the program, and anything that is neither a link nor an absolute path
//! never reach it.

use std::path::Path;
use std::sync::Arc;

use bitwire_desktop::activation::with_token;
use bitwire_desktop::add::{Destination, Pending, Waiting};
use bitwire_desktop::{on_first_start, on_second_start};
use tauri::Manager;
use tauri::test::MockRuntime;

use super::fakes::{FakeActivator, LINK, START, app, arguments, asked_anew, presented};

/// What waits for the main window's add dialog; nothing after.
fn waiting(app: &tauri::App<MockRuntime>) -> Waiting {
    app.state::<Pending>().take(Destination::Sheet)
}

/// A start's text, which the window always shows in the dialog.
fn from_start(text: &str) -> Waiting {
    Waiting {
        text: text.to_owned(),
        is_from_start: true,
    }
}

fn path(path: &Path) -> String {
    path.display().to_string()
}

/// The test app has no engine connection, so an add made without the
/// dialog would fail the test.
#[test]
fn a_second_start_with_a_link_opens_the_add_dialog_with_it_and_brings_the_window_forward() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(
        app.handle(),
        with_token(arguments(&[START, LINK]), Some("launcher-token")),
    );

    assert_eq!(waiting(&app), from_start(LINK));
    assert_eq!(activator.told(), [presented("main", Some("launcher-token"))]);
    let lines = activator.lines();
    assert_eq!(
        lines,
        [
            "debug window.raise window=main trigger=second_instance token=true active=main:false \
          has_urgency_hint=false transient_for=unknown outcome=ok"
        ]
    );
}

/// The window shows by itself at a start, so nothing is raised or asked.
#[test]
fn a_first_start_with_links_opens_the_add_dialog_with_them() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_first_start(
        app.handle(),
        &arguments(&[START, LINK, "https://a.example/two.iso"]),
    );

    assert_eq!(
        waiting(&app),
        from_start(&format!("{LINK}\nhttps://a.example/two.iso"))
    );
    assert_eq!(activator.told(), []);
}

#[test]
fn a_file_goes_in_as_its_path_and_a_list_of_links_is_read() {
    let folder = tempfile::tempdir().expect("folder");
    let (file, list) = (
        folder.path().join("qa-notes.bin"),
        folder.path().join("links.txt"),
    );
    std::fs::write(&file, [0_u8; 16]).expect("file");
    std::fs::write(&list, "https://a.example/two.iso\nhttps://a.example/three.iso\n").expect("list");
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), vec![START.to_owned(), path(&file), path(&list)]);

    assert_eq!(
        waiting(&app).text,
        format!(
            "{}\nhttps://a.example/two.iso\nhttps://a.example/three.iso",
            file.display()
        )
    );
}

/// Only the first 1 MiB of a list is read, as for a drop on the Dock icon.
#[test]
fn a_list_is_read_up_to_its_limit() {
    let folder = tempfile::tempdir().expect("folder");
    let list = folder.path().join("links.txt");
    let line = "https://a.example/within.iso\n";
    let within = line.repeat(1024 * 1024 / line.len() + 1);
    std::fs::write(&list, format!("{within}https://a.example/beyond.iso\n")).expect("list");
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), vec![START.to_owned(), path(&list)]);

    let text = waiting(&app).text;
    assert!(
        text.starts_with("https://a.example/within.iso\n"),
        "{} bytes",
        text.len()
    );
    assert!(!text.contains("beyond"));
}

/// A second start with nothing to open brings the window forward as any does.
#[test]
fn a_relative_or_unexpanded_argument_is_ignored() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let junk = [
        "notes.txt",
        "./one.iso",
        "~/links.txt",
        "$HOME/links.txt",
        "*.txt",
        "%U",
        "",
    ];

    on_second_start(app.handle(), arguments(&[&[START][..], &junk[..]].concat()));
    on_first_start(app.handle(), &arguments(&[&[START][..], &junk[..]].concat()));

    assert_eq!(waiting(&app), Waiting::default());
    let [cleared, asked] = asked_anew("main");
    assert_eq!(activator.told(), [presented("main", None), cleared, asked]);
}

#[test]
fn the_shells_own_flags_never_reach_the_dialog() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let typed = arguments(&[
        START,
        "--activation-token=typed-token",
        "--hidden",
        "--qa-webdriver-port=4444",
        "--flag=https://a.example/flag.iso",
        "--",
        LINK,
    ]);

    on_second_start(app.handle(), with_token(typed.clone(), Some("launcher-token")));
    assert_eq!(waiting(&app).text, LINK);
    on_first_start(app.handle(), &typed);
    assert_eq!(waiting(&app).text, LINK);
}
