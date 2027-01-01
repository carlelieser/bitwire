//! What a macOS notification carries and answers, and which stay in
//! Notification Center for a later run (ARCHITECTURE §13).

use std::time::Duration;

use super::{failed, finished};
use bitwire_desktop::clipboard::CopiedLink;
use bitwire_desktop::notify::activation::parts_of;
use bitwire_desktop::notify::center::{Delivered, Heard, age_of, answer_of, category_of, part_of_action};
use bitwire_desktop::notify::content::{Answer, Content, Effect, Kind, Notification, Response};
use bitwire_desktop::notify::held::BeforeEngine;
use bitwire_desktop::notify::notifier::ANSWERABLE;
use bitwire_desktop::notify::wording::{BUTTON_SETS, added, copied_links};
use bw_core::api::job::JobView;

use super::job;
use super::notifier::notifier;

const ID: &str = "bitwire-0123456789abcdef0123456789abcdef";
const OTHER: &str = "bitwire-ffffffffffffffffffffffffffffffff";
const JOB: &str = "01J9ZQ3W4X5Y6Z7A8B9C0D1E2F";

fn engine_job(name: &str, state: &str) -> JobView {
    JobView {
        id: JOB.to_owned(),
        ..job(name, state)
    }
}

fn shown(kind: Kind, content: Content) -> Notification {
    Notification {
        id: ID.to_owned(),
        kind,
        content,
    }
}

fn link() -> CopiedLink {
    CopiedLink {
        url: "https://a.example/disk.iso".to_owned(),
        filename: "disk.iso".to_owned(),
        host: "a.example".to_owned(),
    }
}

fn held(notification: &Notification, part: &str) -> Option<String> {
    parts_of(notification)
        .into_iter()
        .find(|(key, _)| key == part)
        .map(|(_, arguments)| arguments)
}

fn heard(notification: &Notification, part: &str, age: Duration) -> Heard {
    Heard {
        id: notification.id.clone(),
        part: part.to_owned(),
        arguments: held(notification, part),
        age,
    }
}

fn delivered(notification: &Notification, age: Duration) -> Delivered {
    Delivered {
        id: notification.id.clone(),
        arguments: held(notification, "default"),
        age,
    }
}

#[test]
fn every_part_of_a_jobs_notification_comes_back_from_its_content_with_what_it_does() {
    let content = finished(&engine_job("disk.iso", "complete"));
    let notification = shown(Kind::Finished, content.clone());

    assert_eq!(
        answer_of(&heard(&notification, "default", Duration::ZERO)),
        Some(Answer {
            id: ID.to_owned(),
            response: Response::Default,
            carried: Some(content.effect.clone()),
            given: bitwire_desktop::activation::Given::None,
        })
    );
    for action in &content.actions {
        assert_eq!(
            answer_of(&heard(&notification, action.id, Duration::ZERO)),
            Some(Answer {
                id: ID.to_owned(),
                response: Response::Action(action.id.to_owned()),
                carried: Some(action.effect.clone()),
                given: bitwire_desktop::activation::Given::None,
            })
        );
    }
}

#[test]
fn the_content_holds_the_same_arguments_a_windows_toast_carries() {
    let notification = shown(Kind::Failed, failed(&engine_job("disk.iso", "failed")));

    assert_eq!(
        parts_of(&notification),
        [
            ("default".to_owned(), format!("{ID} default show {JOB}")),
            ("show".to_owned(), format!("{ID} show show {JOB}")),
        ]
    );
}

#[test]
fn a_clipboard_offer_carries_nothing_but_its_id_since_only_its_run_holds_the_links() {
    let notification = shown(Kind::Clipboard, copied_links(&[link()]));

    let answer = answer_of(&heard(&notification, "download", Duration::ZERO)).expect("an answer");

    assert_eq!(answer.carried, None);
    assert_eq!(answer.response, Response::Action("download".to_owned()));
}

#[test]
fn a_response_is_taken_only_for_the_notification_and_part_its_arguments_name() {
    let notification = shown(Kind::Finished, finished(&engine_job("disk.iso", "complete")));
    let as_another = Heard {
        id: OTHER.to_owned(),
        ..heard(&notification, "open", Duration::ZERO)
    };
    let open_as_reveal = Heard {
        part: "reveal".to_owned(),
        ..heard(&notification, "open", Duration::ZERO)
    };
    let dismissed = heard(
        &notification,
        "com.apple.UNNotificationDismissActionIdentifier",
        Duration::ZERO,
    );
    let without_arguments = Heard {
        arguments: None,
        ..heard(&notification, "open", Duration::ZERO)
    };
    let malformed = Heard {
        arguments: Some(format!("{ID} open open {}", JOB.to_lowercase())),
        ..heard(&notification, "open", Duration::ZERO)
    };

    for refused in [
        as_another,
        open_as_reveal,
        dismissed,
        without_arguments,
        malformed,
    ] {
        assert_eq!(answer_of(&refused), None, "{refused:?}");
    }
}

#[test]
fn a_response_is_taken_for_24_hours_after_the_notification_was_delivered() {
    let notification = shown(Kind::Finished, finished(&engine_job("disk.iso", "complete")));
    let last_moment = ANSWERABLE - Duration::from_nanos(1);

    assert!(answer_of(&heard(&notification, "open", last_moment)).is_some());
    assert_eq!(answer_of(&heard(&notification, "open", ANSWERABLE)), None);
}

#[test]
fn only_jobs_notifications_within_24_hours_stay_for_a_later_run() {
    let finished = shown(Kind::Finished, finished(&engine_job("a.iso", "complete")));
    let failed = shown(Kind::Failed, failed(&engine_job("b.iso", "failed")));
    let offer = shown(Kind::Clipboard, copied_links(&[link()]));
    let added = shown(Kind::Added, added(&[]));

    assert!(delivered(&finished, Duration::ZERO).is_kept());
    assert!(delivered(&failed, Duration::ZERO).is_kept());
    assert!(!delivered(&offer, Duration::ZERO).is_kept());
    assert!(!delivered(&added, Duration::ZERO).is_kept());
    assert!(!delivered(&finished, ANSWERABLE).is_kept());
}

#[test]
fn a_notification_whose_content_is_not_bitwires_is_removed_at_start() {
    let earlier_version = Delivered {
        id: ID.to_owned(),
        arguments: None,
        age: Duration::ZERO,
    };
    let foreign = Delivered {
        id: "3F2504E0-4F89-11D3-9A0C-0305E82C3301".to_owned(),
        arguments: Some(format!("{ID} default show {JOB}")),
        age: Duration::ZERO,
    };

    assert!(!earlier_version.is_kept());
    assert!(!foreign.is_kept());
}

#[test]
fn every_notification_is_shown_in_a_category_registered_at_start() {
    let registered: Vec<Option<String>> = BUTTON_SETS
        .iter()
        .map(|buttons| category_of(buttons.iter().map(|(id, _)| *id)))
        .collect();
    let contents = [
        finished(&engine_job("a.iso", "complete")),
        failed(&engine_job("a.iso", "failed")),
        added(&[]),
        copied_links(&[link()]),
    ];

    for content in contents {
        let category = category_of(content.actions.iter().map(|action| action.id));
        assert!(category.is_some(), "{content:?}");
        assert!(registered.contains(&category), "{category:?}");
    }
    assert_eq!(category_of(Vec::<&str>::new()), None);
}

#[test]
fn the_systems_default_action_is_the_notification_itself_and_any_other_a_button() {
    let default_action = "com.apple.UNNotificationDefaultActionIdentifier";

    assert_eq!(part_of_action(default_action, default_action), "default");
    assert_eq!(part_of_action("reveal", default_action), "reveal");
}

#[test]
fn the_age_of_a_notification_counts_back_from_now_and_a_date_ahead_is_now() {
    assert_eq!(age_of(-90.0), Duration::from_secs(90));
    assert_eq!(age_of(5.0), Duration::ZERO);
    assert_eq!(age_of(f64::NAN), Duration::ZERO);
    assert_eq!(age_of(f64::NEG_INFINITY), Duration::MAX);
}

#[test]
fn a_run_macos_started_for_a_response_acts_on_it_once_the_engine_is_connected_and_only_once() {
    let earlier_run = shown(Kind::Finished, finished(&engine_job("disk.iso", "complete")));
    let mut this_run = notifier();
    let mut engine = BeforeEngine::default();
    let response = answer_of(&heard(&earlier_run, "open", Duration::ZERO)).expect("an answer");

    let first = this_run.respond(&response).expect("what it carries");
    let again = this_run.respond(&response);

    assert_eq!(engine.pass(first), None);
    assert_eq!(again, None);
    assert_eq!(
        engine.connected(),
        [(
            Effect::OpenJob { id: JOB.to_owned() },
            bitwire_desktop::activation::Given::None
        )]
    );
}
