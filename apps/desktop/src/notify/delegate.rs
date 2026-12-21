//! The `UNUserNotificationCenter` delegate, which hears every response to
//! Bitwire's notifications. macOS starts Bitwire to deliver a response that
//! comes after it quit, and delivers it only to a delegate set before the
//! app finished launching; `notify::start` sets it from the setup, which
//! Tauri runs inside `applicationDidFinishLaunching:` (ARCHITECTURE §13).
#![allow(
    unsafe_code,
    reason = "a class the system calls back, and its completion handlers, have no safe form"
)]

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{NSObject, NSObjectProtocol};
use objc2_user_notifications::{
    UNNotification, UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions,
    UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use tauri::AppHandle;

use super::activation::DEFAULT_PART;
use super::center::{self, Heard};
use super::macos::{age_since_delivered, remove_expired};
use super::requests::arguments_in;
use super::unwind::contained;

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `Delegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "BitwireNotificationDelegate"]
    #[ivars = AppHandle]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Shown, listed, and heard while Bitwire is in front too, as it is behind.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            contained("hearing a notification's response", || {
                if let Some(answer) = center::answer_of(&heard_of(response)) {
                    super::answer(self.ivars(), &answer);
                }
                remove_expired();
            });
            done.call(());
        }
    }
);

/// Sets the delegate, for as long as the app runs; on the main thread, before the app finished launching.
pub fn install(app: AppHandle) {
    let this = Delegate::alloc().set_ivars(app);
    // SAFETY: `NSObject`'s `init` is the designated initializer, and the ivars are set.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(this), init] };
    UNUserNotificationCenter::currentNotificationCenter()
        .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The center holds its delegate weakly; this one lives as long as the process.
    std::mem::forget(delegate);
}

fn heard_of(response: &UNNotificationResponse) -> Heard {
    let notification = response.notification();
    let action = response.actionIdentifier();
    // SAFETY: the constant is the system's own and lives as long as the process.
    let is_default = action.isEqualToString(unsafe { UNNotificationDefaultActionIdentifier });
    let part = if is_default {
        DEFAULT_PART.to_owned()
    } else {
        action.to_string()
    };
    let request = notification.request();
    Heard {
        id: request.identifier().to_string(),
        arguments: arguments_in(&request.content(), &part),
        part,
        age: age_since_delivered(&notification),
    }
}
