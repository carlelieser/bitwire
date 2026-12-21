//! Answers that carry what they do, as a job's toast on Windows does, so a
//! run that did not show the notification can act on it (ARCHITECTURE §13).

use bitwire_desktop::notify::content::{Kind, Response};
use bitwire_desktop::notify::notifier::MAX_WAITING;

use bitwire_desktop::notify::wording::added;

use crate::notifier::{button, carrying, done, heard, notifier, open};

const EARLIER_RUN: &str = "bitwire-0123456789abcdef0123456789abcdef";

#[test]
fn an_answer_to_a_notification_this_run_did_not_show_does_what_it_carries_once() {
    let mut notifier = notifier();

    let first = notifier.respond(&carrying(EARLIER_RUN, &button("open"), open("a.iso")));
    let again = notifier.respond(&carrying(EARLIER_RUN, &button("open"), open("a.iso")));

    assert_eq!((first, again), (Some(open("a.iso")), None));
}

#[test]
fn a_notification_this_run_showed_does_what_it_was_shown_with_whatever_its_activation_carries() {
    let mut notifier = notifier();
    let shown = notifier
        .prepare(Kind::Finished, done("a.iso"))
        .expect("an id")
        .expect("shown");

    let answered = notifier.respond(&carrying(&shown.id, &button("open"), open("other.iso")));

    assert_eq!(answered, Some(open("a.iso")));
}

#[test]
fn an_activation_told_twice_is_acted_on_once_even_past_the_latest_remembered() {
    let mut notifier = notifier();
    let oldest = notifier
        .prepare(Kind::Finished, done("old.iso"))
        .expect("an id")
        .expect("shown");
    for index in 0..MAX_WAITING {
        notifier
            .prepare(Kind::Finished, done(&format!("{index}.iso")))
            .expect("an id")
            .expect("shown");
    }

    let screen = notifier.respond(&carrying(&oldest.id, &button("open"), open("old.iso")));
    let activator = notifier.respond(&carrying(&oldest.id, &button("open"), open("old.iso")));

    assert_eq!((screen, activator), (Some(open("old.iso")), None));
}

#[test]
fn closing_a_notification_this_run_did_not_show_does_nothing() {
    let mut notifier = notifier();

    let closed = notifier.respond(&carrying(EARLIER_RUN, &Response::Closed, open("a.iso")));

    assert_eq!(closed, None);
}

#[test]
fn an_answer_that_carries_nothing_does_nothing_for_a_notification_this_run_did_not_show() {
    let mut notifier = notifier();

    assert_eq!(notifier.respond(&heard(EARLIER_RUN, &Response::Default)), None);
}

#[test]
fn only_what_no_later_run_can_answer_leaves_when_bitwire_quits() {
    let mut notifier = notifier();
    let mut shown = |kind, content| notifier.prepare(kind, content).expect("an id").expect("shown").id;
    let finished = shown(Kind::Finished, done("a.iso"));
    let added = shown(Kind::Added, added(&[]));
    let failed = shown(Kind::Failed, done("b.iso"));
    let offer = shown(Kind::Clipboard, done("c.iso"));
    drop((finished, failed));

    assert_eq!(notifier.unanswered_of_run(), [added, offer.clone()]);

    assert_eq!(notifier.respond(&heard(&offer, &button("download"))), None);
    assert_eq!(notifier.unanswered_of_run().len(), 1);
}
