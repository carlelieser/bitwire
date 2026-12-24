//! What the macOS notification center is given and told (ARCHITECTURE §13):
//! plain objects, built without asking the center anything.

use super::finished;
use bitwire_desktop::notify::Permission;
use bitwire_desktop::notify::activation::parts_of;
use bitwire_desktop::notify::center::category_of;
use bitwire_desktop::notify::content::{Kind, Notification};
use bitwire_desktop::notify::macos::permission_of;
use bitwire_desktop::notify::requests::{arguments_in, categories, content_of};
use bitwire_desktop::notify::wording::BUTTON_SETS;
use bw_core::api::job::JobView;
use objc2_user_notifications::{
    UNAuthorizationStatus, UNNotificationActionOptions, UNNotificationCategoryOptions,
};

#[test]
fn a_person_who_was_not_asked_is_unknown_and_one_who_said_no_is_denied() {
    assert_eq!(
        permission_of(UNAuthorizationStatus::NotDetermined),
        Permission::Unknown
    );
    assert_eq!(permission_of(UNAuthorizationStatus::Denied), Permission::Denied);
}

#[test]
fn every_kind_of_yes_is_granted() {
    for status in [
        UNAuthorizationStatus::Authorized,
        UNAuthorizationStatus::Provisional,
        UNAuthorizationStatus::Ephemeral,
    ] {
        assert_eq!(permission_of(status), Permission::Granted);
    }
}

/// A job's notification with its buttons, as the shell shows it.
fn job_notification() -> Notification {
    let job = JobView {
        id: "01J9ZQ3W4X5Y6Z7A8B9C0D1E2F".to_owned(),
        ..super::job("a.iso", "complete")
    };
    Notification {
        id: "bitwire-0123456789abcdef0123456789abcdef".to_owned(),
        kind: Kind::Finished,
        content: finished(&job),
    }
}

#[test]
fn the_content_holds_each_parts_arguments_and_the_category_of_its_buttons() {
    let notification = job_notification();

    let content = content_of(&notification);

    for (part, arguments) in parts_of(&notification) {
        assert_eq!(arguments_in(&content, &part), Some(arguments), "{part}");
    }
    assert_eq!(arguments_in(&content, "download"), None);
    let category = category_of(notification.content.actions.iter().map(|action| action.id));
    assert_eq!(Some(content.categoryIdentifier().to_string()), category);
    assert_eq!(content.title().to_string(), notification.content.title);
    assert_eq!(content.body().to_string(), notification.content.body);
}

#[test]
fn each_set_of_buttons_is_a_category_of_foreground_buttons_that_hears_no_dismissal() {
    let registered = categories();

    let ids: Vec<Option<String>> = registered
        .iter()
        .map(|category| Some(category.identifier().to_string()))
        .collect();
    let expected: Vec<Option<String>> = BUTTON_SETS
        .iter()
        .map(|buttons| category_of(buttons.iter().map(|(id, _)| *id)))
        .collect();
    assert_eq!(ids, expected);
    for (category, buttons) in registered.iter().zip(BUTTON_SETS) {
        assert_eq!(category.options(), UNNotificationCategoryOptions::empty());
        let actions: Vec<(String, String, UNNotificationActionOptions)> = category
            .actions()
            .iter()
            .map(|action| {
                (
                    action.identifier().to_string(),
                    action.title().to_string(),
                    action.options(),
                )
            })
            .collect();
        let shown: Vec<(String, String, UNNotificationActionOptions)> = buttons
            .iter()
            .map(|(id, label)| {
                (
                    (*id).to_owned(),
                    (*label).to_owned(),
                    UNNotificationActionOptions::Foreground,
                )
            })
            .collect();
        assert_eq!(actions, shown);
    }
}
