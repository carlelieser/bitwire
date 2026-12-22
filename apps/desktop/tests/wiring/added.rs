//! What the add window tells the shell of an add reaches the system as one
//! notification; nothing here waits, so a handler that does nothing fails an
//! assertion.

use std::sync::Arc;

use bitwire_desktop::notify;
use bitwire_desktop::notify::content::{Kind, Switches};
use bitwire_desktop::notify::wording::AddedJob;

use crate::support::{FakeDesk, app};

const NOTICE: &str = "Options not applied to a.iso: already in downloads.";

fn shown_after(jobs: &[AddedJob], notice: Option<&str>) -> Vec<(Kind, String, String)> {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    notify::apply_switches(app.handle(), Switches::default());

    notify::announce_added(app.handle(), jobs, notice);

    desk.told()
        .shown
        .iter()
        .map(|shown| {
            (
                shown.kind,
                shown.content.title.clone(),
                shown.content.body.clone(),
            )
        })
        .collect()
}

fn job(name: &str) -> AddedJob {
    AddedJob {
        id: format!("id-{name}"),
        name: name.to_owned(),
    }
}

#[test]
fn a_skipped_duplicates_notice_is_the_body_of_the_added_notification() {
    let shown = shown_after(&[job("b.iso")], Some(NOTICE));

    assert_eq!(
        shown,
        [(Kind::Added, "Added b.iso".to_owned(), NOTICE.to_owned())]
    );
}

#[test]
fn with_no_job_added_the_notice_is_the_notification() {
    let shown = shown_after(&[], Some(NOTICE));

    assert_eq!(shown, [(Kind::Added, NOTICE.to_owned(), String::new())]);
}

#[test]
fn an_add_with_no_job_and_no_notice_notifies_of_nothing() {
    assert_eq!(shown_after(&[], None), []);
}
