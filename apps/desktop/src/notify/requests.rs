//! The requests and button categories handed to `UNUserNotificationCenter`.
#![allow(
    unsafe_code,
    reason = "a content's user info is a property list with no typed setter"
)]

use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSDictionary, NSString};
use objc2_user_notifications::{
    UNMutableNotificationContent, UNNotificationAction, UNNotificationActionOptions, UNNotificationCategory,
    UNNotificationCategoryOptions, UNNotificationContent, UNNotificationRequest, UNNotificationSound,
};

use super::activation;
use super::center;
use super::content::Notification;
use super::wording::BUTTON_SETS;

pub fn request_of(notification: &Notification) -> Retained<UNNotificationRequest> {
    UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&notification.id),
        &content_of(notification),
        None,
    )
}

pub fn content_of(notification: &Notification) -> Retained<UNMutableNotificationContent> {
    let shown = &notification.content;
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&shown.title));
    content.setBody(&NSString::from_str(&shown.body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    if let Some(category) = center::category_of(shown.actions.iter().map(|action| action.id)) {
        content.setCategoryIdentifier(&NSString::from_str(&category));
    }
    let parts = activation::parts_of(notification);
    let keys: Vec<Retained<NSString>> = parts.iter().map(|(part, _)| NSString::from_str(part)).collect();
    let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let values: Vec<Retained<NSString>> = parts.iter().map(|(_, words)| NSString::from_str(words)).collect();
    let user_info = NSDictionary::from_retained_objects(&keys, &values);
    // SAFETY: strings under string keys are the property list `userInfo`
    // holds, and the class is `NSDictionary` whatever its type parameters.
    unsafe { content.setUserInfo(&Retained::cast_unchecked::<NSDictionary>(user_info)) };
    content
}

pub fn arguments_in(content: &UNNotificationContent, part: &str) -> Option<String> {
    let found = content.userInfo().objectForKey(&NSString::from_str(part))?;
    found.downcast::<NSString>().ok().map(|words| words.to_string())
}

/// No category asks to hear a dismissal, which would start Bitwire for nothing after it quit.
pub fn categories() -> Vec<Retained<UNNotificationCategory>> {
    BUTTON_SETS
        .iter()
        .filter_map(|buttons| {
            let id = center::category_of(buttons.iter().map(|(id, _)| *id))?;
            let actions: Vec<Retained<UNNotificationAction>> = buttons
                .iter()
                .map(|(id, label)| {
                    UNNotificationAction::actionWithIdentifier_title_options(
                        &NSString::from_str(id),
                        &NSString::from_str(label),
                        UNNotificationActionOptions::Foreground,
                    )
                })
                .collect();
            Some(
                UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
                    &NSString::from_str(&id),
                    &NSArray::from_retained_slice(&actions),
                    &NSArray::new(),
                    UNNotificationCategoryOptions::empty(),
                ),
            )
        })
        .collect()
}
