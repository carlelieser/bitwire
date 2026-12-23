//! What the monitor does when the system refuses, fails, or shows the
//! clipboard to a focused window only.

use bitwire_desktop::clipboard::Access;
use bitwire_desktop::clipboard::guard::{Copied, Skip};

use crate::fakes::FakeDesk;
use crate::setup::{LINK, Setup, look, setup, toast};

#[test]
fn the_clipboard_is_not_looked_at_while_the_system_refuses_access() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    *setup.board.access.lock().expect("access") = Ok(Access::Blocked);

    look(&mut setup, &desk);
    setup.board.copy(LINK);
    look(&mut setup, &desk);

    assert_eq!((setup.board.clipboard().looks, desk.offered()), (0, vec![]));
}

#[test]
fn a_clipboard_shown_to_a_focused_window_only_is_looked_at_only_while_focused() {
    let mut setup = setup();
    *setup.board.access.lock().expect("access") = Ok(Access::FocusedOnly);
    let behind = FakeDesk {
        is_focused: false,
        ..FakeDesk::default()
    };
    look(&mut setup, &behind);
    assert_eq!(setup.board.clipboard().looks, 0);

    let focused = FakeDesk::default();
    look(&mut setup, &focused);
    setup.board.copy(LINK);
    look(&mut setup, &focused);

    assert_eq!(
        (setup.board.clipboard().looks, focused.offered()),
        (2, vec![toast(&[LINK])])
    );
}

#[test]
fn a_failure_is_told_once_and_again_after_a_look_worked_in_between() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    let fail =
        |setup: &Setup, cause: Option<&str>| setup.board.clipboard().count_fails = cause.map(str::to_owned);

    fail(&setup, Some("busy"));
    look(&mut setup, &desk);
    look(&mut setup, &desk);
    fail(&setup, None);
    look(&mut setup, &desk);
    fail(&setup, Some("busy"));
    look(&mut setup, &desk);

    assert_eq!(desk.failures(), ["busy", "busy"]);
}

#[test]
fn a_copy_whose_read_failed_or_was_refused_is_not_read_again_and_the_next_copy_is() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    look(&mut setup, &desk);

    setup.board.put(Err("The pasteboard is gone.".to_owned()));
    look(&mut setup, &desk);
    setup.board.put(Ok(Copied::Skipped(Skip::Refused)));
    look(&mut setup, &desk);
    look(&mut setup, &desk);
    assert_eq!(setup.board.clipboard().reads, 2);

    setup.board.copy(LINK);
    look(&mut setup, &desk);

    assert_eq!(
        (setup.board.clipboard().reads, desk.offered()),
        (3, vec![toast(&[LINK])])
    );
    assert_eq!(desk.failures(), ["The pasteboard is gone."]);
}

#[test]
fn a_system_that_cant_be_asked_is_told_once_and_counts_anew_once_it_answers() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    look(&mut setup, &desk);
    *setup.board.access.lock().expect("access") = Err("The compositor went away.".to_owned());

    look(&mut setup, &desk);
    look(&mut setup, &desk);
    setup.board.copy(LINK);
    *setup.board.access.lock().expect("access") = Ok(Access::Allowed);
    look(&mut setup, &desk);

    assert_eq!(desk.failures(), ["The compositor went away."]);
    assert_eq!((setup.board.clipboard().reads, desk.offered()), (0, vec![]));
}

#[test]
fn what_was_copied_while_the_system_refused_is_not_offered_once_it_allows() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    look(&mut setup, &desk);
    *setup.board.access.lock().expect("access") = Ok(Access::Blocked);
    look(&mut setup, &desk);
    setup.board.copy(LINK);

    *setup.board.access.lock().expect("access") = Ok(Access::Allowed);
    look(&mut setup, &desk);
    look(&mut setup, &desk);

    assert_eq!((setup.board.clipboard().reads, desk.offered()), (0, vec![]));
}

#[test]
fn a_look_the_system_did_not_allow_does_not_count_as_one_that_worked() {
    let mut setup = setup();
    let focused = FakeDesk::default();
    let behind = FakeDesk {
        is_focused: false,
        ..FakeDesk::default()
    };
    *setup.board.access.lock().expect("access") = Ok(Access::FocusedOnly);
    setup.board.clipboard().count_fails = Some("busy".to_owned());

    look(&mut setup, &focused);
    look(&mut setup, &behind);
    look(&mut setup, &focused);

    assert_eq!(focused.failures(), ["busy"]);
}
