use bitwire_desktop::notify::content::{Answer, Content, Effect, Kind, Response, Switches};
use std::sync::Arc;
use std::time::Duration;

use bitwire_desktop::notify::ids::is_valid;
use bitwire_desktop::notify::notifier::{ANSWERABLE, MAX_WAITING, Notifier};
use bitwire_desktop::notify::wording::{added, finished};
use bw_core::ports::ClockPort;

use crate::clock::ManualClock;
use crate::job;

fn done(name: &str) -> Content {
    finished(&job(name, "complete"))
}

fn open(name: &str) -> Effect {
    Effect::OpenJob {
        id: format!("id-{name}"),
    }
}

fn button(id: &str) -> Response {
    Response::Action(id.to_owned())
}

/// An answer only the run that showed the notification can act on.
fn heard(id: &str, response: &Response) -> Answer {
    Answer::in_run(id.to_owned(), response.clone())
}

/// An answer that carries `effect`, as a job's toast on Windows does.
fn carrying(id: &str, response: &Response, effect: Effect) -> Answer {
    Answer {
        carried: Some(effect),
        ..heard(id, response)
    }
}

const EARLIER_RUN: &str = "bitwire-0123456789abcdef0123456789abcdef";

/// A notifier on a clock of its own, which heard no switches yet.
fn unswitched() -> Notifier {
    Notifier::new(Arc::new(ManualClock::new()))
}

/// A notifier that heard the default switches, all on.
fn notifier() -> Notifier {
    let mut notifier = unswitched();
    assert_eq!(notifier.set_switches(Switches::default()), []);
    notifier
}

#[test]
fn each_notification_is_shown_under_a_new_id_while_its_switch_is_on() {
    let mut notifier = notifier();

    let first = notifier
        .prepare(Kind::Finished, done("a.iso"))
        .expect("an id")
        .expect("shown");
    let second = notifier
        .prepare(Kind::Added, added(&[]))
        .expect("an id")
        .expect("shown");

    assert_ne!(first.id, second.id);
    assert_eq!(first.content, done("a.iso"));
}

#[test]
fn ids_are_random_so_another_program_cannot_guess_one() {
    let mut notifier = notifier();

    let id = notifier
        .prepare(Kind::Finished, done("a.iso"))
        .expect("an id")
        .expect("shown")
        .id;

    let digits = id.strip_prefix("bitwire-").expect("Bitwire's prefix");
    assert_eq!(digits.len(), 32, "{id}");
    assert!(
        digits
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()),
        "{id}"
    );
    assert!(is_valid(&id));
    assert!(!is_valid("bitwire-1") && !is_valid(&id.to_uppercase()) && !is_valid(&format!("{id}0")));
}

#[test]
fn nothing_is_shown_for_an_event_whose_switch_is_off() {
    let mut notifier = unswitched();
    notifier.set_switches(Switches {
        notify_finished: false,
        ..Switches::default()
    });

    assert_eq!(notifier.prepare(Kind::Finished, done("a.iso")), Ok(None));
    assert!(
        notifier
            .prepare(Kind::Failed, done("a.iso"))
            .expect("an id")
            .is_some()
    );
}

#[test]
fn each_switch_turns_off_its_own_event_only() {
    let off = [
        (
            Kind::Finished,
            Switches {
                notify_finished: false,
                ..Switches::default()
            },
        ),
        (
            Kind::Failed,
            Switches {
                notify_failed: false,
                ..Switches::default()
            },
        ),
        (
            Kind::Added,
            Switches {
                notify_added: false,
                ..Switches::default()
            },
        ),
        (
            Kind::Clipboard,
            Switches {
                notify_clipboard: false,
                ..Switches::default()
            },
        ),
    ];
    for (kind, switches) in off {
        let on: Vec<Kind> = [Kind::Finished, Kind::Failed, Kind::Added, Kind::Clipboard]
            .into_iter()
            .filter(|&other| switches.is_on(other))
            .collect();
        assert!(!on.contains(&kind) && on.len() == 3, "{kind:?}");
    }
}

#[test]
fn an_answer_does_what_it_names_once_and_another_notifications_answer_does_nothing() {
    let mut notifier = notifier();
    let shown = notifier
        .prepare(Kind::Finished, done("a.iso"))
        .expect("an id")
        .expect("shown");

    assert_eq!(notifier.respond(&heard("bitwire-unknown", &button("open"))), None);
    assert_eq!(
        notifier.respond(&heard(&shown.id, &button("open"))),
        Some(open("a.iso"))
    );
    assert_eq!(notifier.respond(&heard(&shown.id, &button("open"))), None);
}

#[test]
fn a_closed_notification_does_nothing_and_is_forgotten() {
    let mut notifier = notifier();
    let shown = notifier
        .prepare(Kind::Finished, done("a.iso"))
        .expect("an id")
        .expect("shown");

    assert_eq!(notifier.respond(&heard(&shown.id, &Response::Closed)), None);
    assert_eq!(notifier.respond(&heard(&shown.id, &button("open"))), None);
}

#[test]
fn only_the_latest_notifications_are_remembered() {
    let mut notifier = notifier();
    let oldest = notifier
        .prepare(Kind::Finished, done("old.iso"))
        .expect("an id")
        .expect("shown");
    let mut newest = oldest.clone();
    for index in 0..MAX_WAITING {
        newest = notifier
            .prepare(Kind::Finished, done(&format!("{index}.iso")))
            .expect("an id")
            .expect("shown");
    }

    assert_eq!(notifier.respond(&heard(&oldest.id, &button("open"))), None);
    let name = format!("{}.iso", MAX_WAITING - 1);
    assert_eq!(
        notifier.respond(&heard(&newest.id, &button("open"))),
        Some(open(&name))
    );
}

#[test]
fn a_refusal_is_told_only_the_first_time_and_the_refused_one_is_forgotten() {
    let mut notifier = notifier();
    let first = notifier
        .prepare(Kind::Finished, done("a.iso"))
        .expect("an id")
        .expect("shown");
    let second = notifier
        .prepare(Kind::Finished, done("b.iso"))
        .expect("an id")
        .expect("shown");

    assert_eq!(
        [
            notifier.refused(Some(&first.id)),
            notifier.refused(Some(&second.id))
        ],
        [true, false]
    );
    assert_eq!(notifier.respond(&heard(&first.id, &Response::Default)), None);
}

#[test]
fn what_is_due_before_the_switches_are_known_waits_and_shows_only_if_switched_on() {
    let mut notifier = unswitched();

    assert_eq!(notifier.prepare(Kind::Finished, done("a.iso")), Ok(None));
    assert_eq!(notifier.prepare(Kind::Added, added(&[])), Ok(None));
    let due = notifier.set_switches(Switches {
        notify_finished: false,
        ..Switches::default()
    });

    let shown: Vec<Content> = due
        .into_iter()
        .map(|notification| notification.expect("an id").content)
        .collect();
    assert_eq!(shown, [added(&[])]);
}

#[test]
fn what_waited_is_shown_once() {
    let mut notifier = unswitched();
    assert_eq!(notifier.prepare(Kind::Finished, done("a.iso")), Ok(None));

    assert_eq!(notifier.set_switches(Switches::default()).len(), 1);
    assert_eq!(notifier.set_switches(Switches::default()), []);
}

#[test]
fn a_notification_can_be_answered_for_a_day_and_is_then_forgotten() {
    let clock = Arc::new(ManualClock::new());
    let mut notifier = Notifier::new(clock.clone());
    notifier.set_switches(Switches::default());
    let older = notifier
        .prepare(Kind::Finished, done("a.iso"))
        .expect("an id")
        .expect("shown");
    let newer = notifier
        .prepare(Kind::Finished, done("b.iso"))
        .expect("an id")
        .expect("shown");

    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    runtime.block_on(clock.run(clock.sleep(ANSWERABLE - Duration::from_secs(1)), |_| {}));
    assert_eq!(
        notifier.respond(&heard(&older.id, &button("open"))),
        Some(open("a.iso"))
    );
    runtime.block_on(clock.run(clock.sleep(Duration::from_secs(1)), |_| {}));

    assert_eq!(notifier.respond(&heard(&newer.id, &button("open"))), None);
}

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
