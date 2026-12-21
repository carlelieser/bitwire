//! Notifications through `UNUserNotificationCenter`, which needs the
//! packaged app: the center refuses a process that has no bundle. Each
//! notification's content holds its parts' activation arguments (`center`),
//! and the `delegate` hears every response, in the run that showed it or in
//! the one macOS starts for it after Bitwire quit (ARCHITECTURE §13).
#![allow(
    unsafe_code,
    reason = "what the system passes to completion handlers, and a content's user info, have no safe form"
)]

use std::ptr::NonNull;
use std::sync::{Mutex, PoisonError};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSError, NSSet, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationAction, UNNotificationActionOptions, UNNotificationCategory, UNNotificationCategoryOptions,
    UNNotificationContent, UNNotificationRequest, UNNotificationSettings, UNNotificationSound,
    UNUserNotificationCenter,
};
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use super::activation::{self, DEFAULT_PART};
use super::center::{self, Delivered};
use super::content::Notification;
use super::notifier::ANSWERABLE;
use super::wording::BUTTON_SETS;
use super::{Alerts, Permission, delegate};

const DENIED: &str = "Notifications are turned off for Bitwire in System Settings.";
const UNBUNDLED: &str = "Bitwire runs outside its app bundle, where macOS shows no notifications for it.";
const UNANSWERED: &str = "The notification center did not answer.";

/// What the center's answer to "may Bitwire notify" comes to.
pub fn permission_of(status: UNAuthorizationStatus) -> Permission {
    match status {
        UNAuthorizationStatus::NotDetermined => Permission::Unknown,
        UNAuthorizationStatus::Denied => Permission::Denied,
        _ => Permission::Granted,
    }
}

fn notification_center() -> Retained<UNUserNotificationCenter> {
    UNUserNotificationCenter::currentNotificationCenter()
}

fn bundled() -> Result<(), String> {
    match NSBundle::mainBundle().bundleIdentifier() {
        Some(_) => Ok(()),
        None => Err(UNBUNDLED.to_owned()),
    }
}

/// Hears responses from now on, registers every set of buttons, and removes
/// what an earlier run left that no run can answer.
pub fn start(app: &AppHandle) {
    if bundled().is_err() {
        return;
    }
    delegate::install(app.clone());
    register_categories();
    let app = app.clone();
    let sweep = RcBlock::new(move |delivered: NonNull<NSArray<UNNotification>>| {
        let of_this_run = app.state::<Alerts>().notifier().unanswered();
        // SAFETY: the system passes an array that lives for this call.
        let gone: Vec<String> = unsafe { delivered.as_ref() }
            .iter()
            .map(|notification| delivered_of(&notification))
            .filter(|delivered| !delivered.is_kept() && !of_this_run.contains(&delivered.id))
            .map(|delivered| delivered.id)
            .collect();
        remove(&gone);
    });
    notification_center().getDeliveredNotificationsWithCompletionHandler(&sweep);
}

/// Removes this run's unanswered notifications that no later run can answer.
pub fn stop(app: &AppHandle) {
    if bundled().is_ok() {
        remove(&app.state::<Alerts>().notifier().unanswered_of_run());
    }
}

pub async fn permission(_app: &AppHandle) -> Result<Permission, String> {
    bundled()?;
    let status = ask_status().await.map_err(|_| UNANSWERED.to_owned())?;
    Ok(permission_of(status))
}

fn ask_status() -> oneshot::Receiver<UNAuthorizationStatus> {
    let (sender, status) = once();
    let heard = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        // SAFETY: the system passes settings that live for this call.
        send_once(&sender, unsafe { settings.as_ref() }.authorizationStatus());
    });
    notification_center().getNotificationSettingsWithCompletionHandler(&heard);
    status
}

/// Asks the person on the first notification, and refuses when they said no.
async fn ensure_allowed(app: &AppHandle) -> Result<(), String> {
    if permission(app).await? == Permission::Unknown && !request_authorization().await? {
        return Err(DENIED.to_owned());
    }
    match permission(app).await? {
        Permission::Denied => Err(DENIED.to_owned()),
        _ => Ok(()),
    }
}

async fn request_authorization() -> Result<bool, String> {
    ask_authorization().await.map_err(|_| UNANSWERED.to_owned())
}

fn ask_authorization() -> oneshot::Receiver<bool> {
    let (sender, granted) = once();
    let asked =
        RcBlock::new(move |granted: Bool, _error: *mut NSError| send_once(&sender, granted.as_bool()));
    notification_center().requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &asked,
    );
    granted
}

/// Shows it; the delegate hears the answer. The center keeps no expiry, so
/// the shell removes it once it can no longer be answered.
pub async fn show(app: &AppHandle, notification: &Notification) -> Result<(), String> {
    ensure_allowed(app).await?;
    add(notification)
        .await
        .map_err(|_| UNANSWERED.to_owned())?
        .map_err(|cause| format!("Bitwire can't show a notification: {cause}."))?;
    let id = notification.id.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(ANSWERABLE).await;
        remove(&[id]);
    });
    Ok(())
}

fn add(notification: &Notification) -> oneshot::Receiver<Result<(), String>> {
    let (sender, added) = once();
    let done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: the system passes an error or null; an error lives for this call.
        let refused = unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string());
        send_once(&sender, refused.map_or(Ok(()), Err));
    });
    notification_center()
        .addNotificationRequest_withCompletionHandler(&request_of(notification), Some(&done));
    added
}

fn request_of(notification: &Notification) -> Retained<UNNotificationRequest> {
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
    UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&notification.id),
        &content,
        None,
    )
}

/// Every set of buttons Bitwire's notifications have. A button brings
/// Bitwire forward, as each one's effect does; no category asks to hear a
/// dismissal, which would start Bitwire for nothing after it quit.
fn register_categories() {
    let categories: Vec<Retained<UNNotificationCategory>> = BUTTON_SETS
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
        .collect();
    notification_center().setNotificationCategories(&NSSet::from_retained_slice(&categories));
}

fn remove(ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let ids: Vec<Retained<NSString>> = ids.iter().map(|id| NSString::from_str(id)).collect();
    notification_center().removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&ids));
}

fn delivered_of(notification: &UNNotification) -> Delivered {
    let request = notification.request();
    Delivered {
        id: request.identifier().to_string(),
        arguments: arguments_in(&request.content(), DEFAULT_PART),
        age: age_since_delivered(notification),
    }
}

/// The arguments `content` holds for `part`; none unless they are a string.
pub(super) fn arguments_in(content: &UNNotificationContent, part: &str) -> Option<String> {
    let found = content.userInfo().objectForKey(&NSString::from_str(part))?;
    found.downcast::<NSString>().ok().map(|words| words.to_string())
}

pub(super) fn age_since_delivered(notification: &UNNotification) -> std::time::Duration {
    center::age_of(notification.date().timeIntervalSinceNow())
}

/// A channel a completion handler, which the system may call from any thread, answers once.
fn once<T>() -> (Mutex<Option<oneshot::Sender<T>>>, oneshot::Receiver<T>) {
    let (sender, receiver) = oneshot::channel();
    (Mutex::new(Some(sender)), receiver)
}

fn send_once<T>(sender: &Mutex<Option<oneshot::Sender<T>>>, value: T) {
    let taken = sender.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(sender) = taken {
        // The receiver is gone only when nobody waits any more.
        drop(sender.send(value));
    }
}
