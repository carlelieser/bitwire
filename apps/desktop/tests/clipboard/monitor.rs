use std::sync::Arc;

use bitwire_desktop::clipboard::Access;
use bitwire_desktop::clipboard::guard::{Copied, Skip};
use bitwire_desktop::clipboard::ledger::REOFFER;
use bitwire_desktop::clipboard::monitor::{Monitor, POLL, Way};
use bw_core::ports::ClockPort;

use crate::clock::ManualClock;
use crate::fakes::{FakeBoard, FakeDesk};

const LINK: &str = "https://mirror.example/disk.iso";

struct Setup {
    board: Arc<FakeBoard>,
    clock: Arc<ManualClock>,
    monitor: Monitor,
}

fn setup() -> Setup {
    let board = FakeBoard::new();
    let clock = Arc::new(ManualClock::new());
    let monitor = Monitor::new(board.clone(), clock.clone() as Arc<dyn ClockPort>);
    Setup {
        board,
        clock,
        monitor,
    }
}

fn block_on<F: Future>(work: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime")
        .block_on(work)
}

/// Looks once; the first look after the setting goes on only learns the count.
fn look(setup: &mut Setup, desk: &FakeDesk) {
    block_on(setup.monitor.look(desk));
}

fn toast(urls: &[&str]) -> (Vec<String>, Way) {
    (urls.iter().map(|&url| url.to_owned()).collect(), Way::Toast)
}

#[test]
fn a_link_copied_while_it_watches_is_offered_as_a_toast_while_the_window_is_looked_at() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    look(&mut setup, &desk);

    setup.board.copy(LINK);
    look(&mut setup, &desk);

    assert_eq!(desk.offered(), [toast(&[LINK])]);
}

#[test]
fn a_link_copied_while_nobody_looks_at_the_window_is_offered_by_notification() {
    let (mut setup, desk) = (
        setup(),
        FakeDesk {
            is_attended: false,
            ..FakeDesk::default()
        },
    );
    look(&mut setup, &desk);

    setup.board.copy(LINK);
    look(&mut setup, &desk);

    assert_eq!(desk.offered(), [(vec![LINK.to_owned()], Way::Notification)]);
}

#[test]
fn while_the_setting_is_off_the_clipboard_is_not_watched_looked_at_or_read() {
    let (mut setup, desk) = (
        setup(),
        FakeDesk {
            is_on: false,
            ..FakeDesk::default()
        },
    );

    look(&mut setup, &desk);
    setup.board.copy(LINK);
    look(&mut setup, &desk);

    let clipboard = setup.board.clipboard();
    assert_eq!(
        (clipboard.looks, clipboard.reads, clipboard.watched.clone()),
        (0, 0, vec![false, false])
    );
    drop(clipboard);
    assert_eq!(desk.offered(), []);
}

#[test]
fn what_was_copied_before_the_setting_went_on_is_not_read_or_offered() {
    let mut setup = setup();
    look(&mut setup, &FakeDesk::default());
    look(
        &mut setup,
        &FakeDesk {
            is_on: false,
            ..FakeDesk::default()
        },
    );
    setup.board.copy(LINK);

    let desk = FakeDesk::default();
    look(&mut setup, &desk);
    look(&mut setup, &desk);

    assert_eq!((setup.board.clipboard().reads, desk.offered()), (0, vec![]));
}

#[test]
fn the_clipboard_is_read_only_when_its_change_count_moved() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    setup.board.copy("notes");
    for _ in 0..3 {
        look(&mut setup, &desk);
    }
    setup.board.copy("more notes");
    look(&mut setup, &desk);
    look(&mut setup, &desk);

    let clipboard = setup.board.clipboard();
    assert_eq!((clipboard.looks, clipboard.reads), (5, 1));
}

#[test]
fn the_same_link_is_offered_once_in_ten_minutes_however_often_it_is_copied() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    look(&mut setup, &desk);
    for _ in 0..3 {
        setup.board.copy(LINK);
        look(&mut setup, &desk);
    }
    assert_eq!(desk.offered().len(), 1);

    let clock = setup.clock.clone();
    block_on(clock.run(clock.sleep(REOFFER), |_| {}));
    setup.board.copy(LINK);
    look(&mut setup, &desk);

    assert_eq!(desk.offered().len(), 2);
}

#[test]
fn a_link_a_job_has_or_text_that_is_not_a_listed_link_is_not_offered() {
    let (mut setup, desk) = (
        setup(),
        FakeDesk {
            jobs: vec![LINK.to_owned()],
            ..FakeDesk::default()
        },
    );
    look(&mut setup, &desk);

    for text in [LINK, "https://mirror.example/page.html", "a note"] {
        setup.board.copy(text);
        look(&mut setup, &desk);
    }

    assert_eq!(desk.offered(), []);
}

#[test]
fn nothing_is_offered_for_content_the_system_code_held_back() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    look(&mut setup, &desk);

    for skip in [Skip::Private, Skip::TooLong, Skip::Refused, Skip::NoText] {
        setup.board.put(Ok(Copied::Skipped(skip)));
        look(&mut setup, &desk);
    }

    assert_eq!((desk.offered(), desk.failures()), (vec![], vec![]));
}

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
fn the_monitor_looks_every_quarter_second_on_its_clock() {
    let Setup {
        board,
        clock,
        monitor,
    } = setup();
    let desk = FakeDesk::default();

    block_on(clock.run(
        async {
            tokio::select! {
                () = monitor.run(&desk) => {}
                () = clock.sleep(POLL * 4 + POLL / 2) => {}
            }
        },
        |_| {},
    ));

    assert_eq!(board.clipboard().looks, 4);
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
fn switching_the_monitor_off_forgets_the_links_it_offered() {
    let (mut setup, desk) = (setup(), FakeDesk::default());
    look(&mut setup, &desk);
    setup.board.copy(LINK);
    look(&mut setup, &desk);

    let off = FakeDesk {
        is_on: false,
        ..FakeDesk::default()
    };
    look(&mut setup, &off);
    look(&mut setup, &desk);
    setup.board.copy(LINK);
    look(&mut setup, &desk);

    assert_eq!(desk.offered(), [toast(&[LINK]), toast(&[LINK])]);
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
