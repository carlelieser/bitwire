use bitwire_desktop::clipboard::guard::{Copied, Skip};
use bitwire_desktop::clipboard::ledger::REOFFER;
use bitwire_desktop::clipboard::monitor::{POLL, Way};
use bw_core::ports::ClockPort;

use super::fakes::FakeDesk;
use super::setup::{LINK, Setup, block_on, look, setup, toast};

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
