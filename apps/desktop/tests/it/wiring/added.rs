//! What the add window tells the shell of an add reaches the system, or the
//! main window, as notifications; nothing here waits, so a handler that does
//! nothing fails an assertion.

use std::sync::Arc;

use bitwire_desktop::notify;
use bitwire_desktop::notify::content::{Kind, Switches};
use bitwire_desktop::notify::wording::AddedJob;
use tauri::App;
use tauri::test::MockRuntime;

use super::support::{FakeDesk, app};

const NOTICE: &str = "Skipped a.iso: a file has this name.";

/// The desk and the app, with `switches` applied.
fn shell(switches: Switches) -> (Arc<FakeDesk>, App<MockRuntime>, tempfile::TempDir) {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    notify::apply_switches(app.handle(), switches);
    (desk, app, dir)
}

fn shown(desk: &FakeDesk) -> Vec<(Kind, String)> {
    desk.told()
        .shown
        .iter()
        .map(|shown| (shown.kind, shown.content.title.clone()))
        .collect()
}

fn job(name: &str) -> AddedJob {
    AddedJob {
        id: format!("id-{name}"),
        name: name.to_owned(),
    }
}

fn switched_off() -> Switches {
    Switches {
        notify_finished: false,
        notify_failed: false,
        notify_added: false,
        notify_clipboard: false,
    }
}

#[test]
fn the_jobs_made_and_the_rows_left_out_are_two_notifications() {
    let (desk, app, _dir) = shell(Switches::default());

    notify::announce_added(app.handle(), &[job("b.iso")], Some(NOTICE));

    assert_eq!(
        shown(&desk),
        [
            (Kind::Added, "Added b.iso".to_owned()),
            (Kind::NotAdded, NOTICE.to_owned())
        ]
    );
}

#[test]
fn with_no_job_made_the_notice_is_the_notification() {
    let (desk, app, _dir) = shell(Switches::default());

    notify::announce_added(app.handle(), &[], Some(NOTICE));

    assert_eq!(shown(&desk), [(Kind::NotAdded, NOTICE.to_owned())]);
}

#[test]
fn an_add_with_no_job_and_no_notice_notifies_of_nothing() {
    let (desk, app, _dir) = shell(Switches::default());

    notify::announce_added(app.handle(), &[], None);

    assert_eq!(shown(&desk), []);
}

#[test]
fn the_added_switch_does_not_silence_what_was_not_added() {
    let (desk, app, _dir) = shell(Switches {
        notify_added: false,
        ..Switches::default()
    });

    notify::announce_added(app.handle(), &[job("b.iso")], Some(NOTICE));

    assert_eq!(shown(&desk), [(Kind::NotAdded, NOTICE.to_owned())]);
}

#[test]
fn no_switch_silences_what_was_not_added() {
    let (desk, app, _dir) = shell(switched_off());

    notify::announce_added(app.handle(), &[], Some(NOTICE));

    assert_eq!(shown(&desk), [(Kind::NotAdded, NOTICE.to_owned())]);
}

#[test]
fn what_was_not_added_waits_for_the_main_window_when_the_system_refuses_it() {
    let (desk, app, _dir) = shell(Switches::default());
    desk.refuse_with("Notifications are turned off for Bitwire.");

    notify::announce_added(app.handle(), &[], Some(NOTICE));

    assert_eq!(notify::take_notices(app.handle()), [NOTICE]);
    assert_eq!(notify::take_notices(app.handle()), Vec::<String>::new());
}

#[test]
fn a_refused_notification_of_jobs_added_is_not_kept_for_the_window() {
    let (desk, app, _dir) = shell(Switches::default());
    desk.refuse_with("Notifications are turned off for Bitwire.");

    notify::announce_added(app.handle(), &[job("b.iso")], None);

    assert_eq!(notify::take_notices(app.handle()), Vec::<String>::new());
}

#[test]
fn what_was_not_added_before_the_switches_are_known_is_shown_once_they_are() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());

    notify::announce_added(app.handle(), &[], Some(NOTICE));
    let before = shown(&desk);
    notify::apply_switches(app.handle(), switched_off());

    assert_eq!(
        (before, shown(&desk)),
        (vec![], vec![(Kind::NotAdded, NOTICE.to_owned())])
    );
}
