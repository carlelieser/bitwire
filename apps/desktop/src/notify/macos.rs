//! Notifications through `UNUserNotificationCenter`, which needs the
//! packaged app: the center refuses a process that has no bundle. Each
//! notification's content holds its parts' activation arguments
//! (`requests`), and the `delegate` hears every response, in the run that showed it or in
//! the one macOS starts for it after Bitwire quit (ARCHITECTURE §13).
#![allow(
    unsafe_code,
    reason = "what the system passes to completion handlers, and a content's user info, have no safe form"
)]

use std::ptr::NonNull;
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_foundation::{NSArray, NSBundle, NSError, NSSet, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNNotification, UNNotificationSettings,
    UNUserNotificationCenter,
};
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use super::activation::DEFAULT_PART;
use super::center::{self, Delivered};
use super::content::Notification;
use super::notifier::AT_QUIT;
use super::unwind::contained;
use super::{Alerts, Permission, delegate, requests};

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
    with_delivered(move |delivered| {
        let this_run = app.state::<Alerts>().notifier().unanswered();
        remove(&center::gone_at_start(&delivered, &this_run));
    });
}

/// Removes every notification that carries no job, and waits a little for
/// the center to confirm it, since the process ends right after.
pub fn stop(_app: &AppHandle) {
    if bundled().is_err() {
        return;
    }
    let Some(delivered) = delivered_within(AT_QUIT) else {
        return crate::logged::said("the notification center did not list its notifications as Bitwire quit");
    };
    let gone = center::gone_at_quit(&delivered);
    remove(&gone);
    let left = delivered_within(AT_QUIT).map(|listed| center::still_listed(&gone, &listed));
    if left.is_none_or(|left| !left.is_empty()) {
        crate::logged::said(
            "the notification center did not confirm removing the notifications as Bitwire quit",
        );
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
        contained("hearing the notification settings", || {
            // SAFETY: the system passes settings that live for this call.
            send_once(&sender, unsafe { settings.as_ref() }.authorizationStatus());
        });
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
    let asked = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        contained("hearing the permission answer", || {
            send_once(&sender, granted.as_bool())
        });
    });
    notification_center().requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &asked,
    );
    granted
}

/// Shows it; the delegate hears the answer. The center keeps no expiry, so
/// each notification shown, and each answer, removes what can no longer be
/// answered.
pub async fn show(app: &AppHandle, notification: &Notification) -> Result<(), String> {
    ensure_allowed(app).await?;
    add(notification)
        .await
        .map_err(|_| UNANSWERED.to_owned())?
        .map_err(|cause| format!("Bitwire can't show a notification: {cause}."))?;
    remove_expired();
    Ok(())
}

pub(super) fn remove_expired() {
    with_delivered(|delivered| remove(&center::expired(&delivered)));
}

fn add(notification: &Notification) -> oneshot::Receiver<Result<(), String>> {
    let (sender, added) = once();
    let done = RcBlock::new(move |error: *mut NSError| {
        contained("hearing a notification shown", || {
            // SAFETY: the system passes an error or null; an error lives for this call.
            let refused = unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string());
            send_once(&sender, refused.map_or(Ok(()), Err));
        });
    });
    notification_center()
        .addNotificationRequest_withCompletionHandler(&requests::request_of(notification), Some(&done));
    added
}

/// Every set of buttons Bitwire's notifications have.
fn register_categories() {
    notification_center().setNotificationCategories(&NSSet::from_retained_slice(&requests::categories()));
}

fn remove(ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let ids: Vec<Retained<NSString>> = ids.iter().map(|id| NSString::from_str(id)).collect();
    notification_center().removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&ids));
}

/// Hands `then` what the center lists, on the thread the center answers on.
fn with_delivered(then: impl Fn(Vec<Delivered>) + 'static) {
    let listed = RcBlock::new(move |delivered: NonNull<NSArray<UNNotification>>| {
        contained("hearing the delivered notifications", || {
            // SAFETY: the system passes an array that lives for this call.
            let delivered = unsafe { delivered.as_ref() }
                .iter()
                .map(|notification| delivered_of(&notification))
                .collect();
            then(delivered);
        });
    });
    notification_center().getDeliveredNotificationsWithCompletionHandler(&listed);
}

/// What the center lists, waiting at most `bound` for it to answer.
fn delivered_within(bound: Duration) -> Option<Vec<Delivered>> {
    let (sender, listed) = mpsc::sync_channel(1);
    with_delivered(move |delivered| drop(sender.try_send(delivered)));
    listed.recv_timeout(bound).ok()
}

fn delivered_of(notification: &UNNotification) -> Delivered {
    let request = notification.request();
    Delivered {
        id: request.identifier().to_string(),
        arguments: requests::arguments_in(&request.content(), DEFAULT_PART),
        age: age_since_delivered(notification),
    }
}

pub(super) fn age_since_delivered(notification: &UNNotification) -> Duration {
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
