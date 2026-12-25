//! Windows toasts, shown and answered through the `windows` crate. The
//! shell registers its own AppUserModelID and COM activator for the current
//! user at every start (`registration`), so the buttons and the click work
//! from the screen and from the Action Center, installed or not, and a
//! job's toast after Bitwire quit too (ARCHITECTURE §13).

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{DateTime, IReference, PropertyValue, TypedEventHandler};
use windows::UI::Notifications::{
    NotificationSetting, ToastActivatedEventArgs, ToastDismissalReason, ToastDismissedEventArgs,
    ToastNotification, ToastNotificationManager,
};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::core::{HSTRING, IInspectable, Interface, Ref};
use windows_registry::CURRENT_USER;

use super::content::{Answer, Notification};
use super::notifier::ANSWERABLE;
use super::registration::{self, App, Identity, Reach};
use super::toast::{self, Dismissal, Sweep};
use super::{Permission, activation, activator, answer, elevation};

/// What the toasts show as the app's icon, written beside its data.
const ICON: &[u8] = include_bytes!("../../icons/128x128.png");

/// What the shell registered, and so where its toasts can be answered.
struct Registered {
    identity: Identity,
    reach: Reach,
}

static REGISTERED: OnceLock<Result<Registered, String>> = OnceLock::new();

/// Registers the app for toasts; whether that worked is what Settings shows.
pub fn start(app: &AppHandle) {
    let registered = register(app);
    if let Ok(registered) = &registered {
        sweep(registered);
    }
    drop(REGISTERED.set(registered));
}

/// Bitwire quits: the toasts no later run can answer leave the Action Center.
pub fn stop(_app: &AppHandle) {
    if let Ok(registered) = registered() {
        sweep(registered);
    }
}

/// Removes the toasts that no later run can answer, left by this run or,
/// when it is starting, by one that did not quit cleanly. A failure leaves
/// them there, where activating one does nothing.
fn sweep(registered: &Registered) {
    let app_id = HSTRING::from(&registered.identity.app_id);
    let removed =
        ToastNotificationManager::History().and_then(|history| match toast::sweep_of(registered.reach) {
            Sweep::RunGroup => history.RemoveGroupWithId(&HSTRING::from(toast::RUN_GROUP), &app_id),
            Sweep::Everything => history.ClearWithId(&app_id),
        });
    if let Err(error) = removed {
        let code = crate::logged::Why::Code(error.code().0.cast_unsigned());
        crate::logged::failed("can't remove the notifications no later run can answer", code);
    }
}

fn register(app: &AppHandle) -> Result<Registered, String> {
    let failed = |cause: &dyn std::fmt::Display| {
        format!("Bitwire can't register its notifications with Windows: {cause}.")
    };
    let identity = registration::identity(&app.config().identifier, cfg!(debug_assertions));
    let reach = registration::reach_of(elevation::is_elevated()?);
    for value in registration::values(&identity, &app_of(app)?, reach) {
        CURRENT_USER
            .create(&value.key)
            .and_then(|key| key.set_hstring(value.name, &HSTRING::from(value.data.as_os_str())))
            .map_err(|error| failed(&error))?;
    }
    for (key, name) in registration::removed(&identity, reach) {
        remove_value(&key, name).map_err(|error| failed(&error))?;
    }
    if reach == Reach::ActionCenter {
        activator::register(app.clone(), identity.activator)?;
    }
    Ok(Registered { identity, reach })
}

/// Removes a value of the current user's; one already gone is no failure.
fn remove_value(key: &str, name: &str) -> windows::core::Result<()> {
    let removed = CURRENT_USER.create(key).and_then(|key| key.remove_value(name));
    match removed {
        Err(error) if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
        other => other,
    }
}

fn app_of(app: &AppHandle) -> Result<App, String> {
    let executable =
        std::env::current_exe().map_err(|error| format!("Bitwire can't find its own program: {error}."))?;
    let folder = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Bitwire can't find a folder for its data: {error}."))?;
    let icon = folder.join(registration::ICON_FILE);
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&icon, ICON))
        .map_err(|error| {
            format!(
                "Bitwire can't save its notification icon in {}: {error}.",
                folder.display()
            )
        })?;
    Ok(App {
        display_name: app
            .config()
            .product_name
            .clone()
            .unwrap_or_else(|| "Bitwire".to_owned()),
        icon: icon.into_os_string(),
        executable: executable.into_os_string(),
    })
}

fn registered() -> Result<&'static Registered, String> {
    match REGISTERED.get() {
        Some(registered) => registered.as_ref().map_err(Clone::clone),
        None => Err("Bitwire hasn't registered its notifications with Windows yet.".to_owned()),
    }
}

pub async fn permission(_app: &AppHandle) -> Result<Permission, String> {
    let registered = registered()?;
    let id = HSTRING::from(&registered.identity.app_id);
    let setting = ToastNotificationManager::CreateToastNotifierWithId(&id)
        .and_then(|notifier| notifier.Setting())
        .map_err(|error| format!("Bitwire can't ask whether it may notify: {error}."))?;
    Ok(
        match (setting == NotificationSetting::Enabled, registered.reach) {
            (false, _) => Permission::Denied,
            (true, Reach::ActionCenter) => Permission::Granted,
            (true, Reach::ScreenOnly) => Permission::ScreenOnly,
        },
    )
}

pub async fn show(app: &AppHandle, notification: &Notification) -> Result<(), String> {
    let app_id = registered()?.identity.app_id.clone();
    let (app, notification) = (app.clone(), notification.clone());
    let shown = tauri::async_runtime::spawn_blocking(move || show_now(&app, &notification, &app_id)).await;
    shown
        .map_err(|error| format!("Bitwire can't show a notification: {error}."))?
        .map_err(|error| format!("Bitwire can't show a notification: {error}."))
}

fn show_now(app: &AppHandle, notification: &Notification, app_id: &str) -> windows::core::Result<()> {
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(toast::xml_of(notification)))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    toast.SetExpirationTime(&expiration()?)?;
    toast.SetGroup(&HSTRING::from(toast::group_of(notification.kind)))?;
    let activated = app.clone();
    toast.Activated(&TypedEventHandler::new(move |_, args: Ref<IInspectable>| {
        if let Some(arguments) = arguments_of(&args) {
            activate(&activated, &arguments);
        }
        Ok(())
    }))?;
    let (dismissed, id) = (app.clone(), notification.id.clone());
    toast.Dismissed(&TypedEventHandler::new(
        move |_, args: Ref<ToastDismissedEventArgs>| {
            let reason = args.ok().and_then(ToastDismissedEventArgs::Reason).ok();
            if let Some(response) = toast::response_of(reason.and_then(dismissal_of)) {
                answer(&dismissed, &Answer::in_run(id.clone(), response));
            }
            Ok(())
        },
    ))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)
}

/// The toast's activation while it is on the screen; the activator hears it too, and the notifier answers once.
fn activate(app: &AppHandle, arguments: &str) {
    if let Some(heard) = activation::activation_of(arguments) {
        answer(app, &heard);
    }
}

fn arguments_of(args: &Ref<IInspectable>) -> Option<String> {
    let activated = args.ok().ok()?.cast::<ToastActivatedEventArgs>().ok()?;
    activated.Arguments().ok().map(|arguments| arguments.to_string())
}

fn dismissal_of(reason: ToastDismissalReason) -> Option<Dismissal> {
    match reason {
        ToastDismissalReason::UserCanceled => Some(Dismissal::UserCanceled),
        ToastDismissalReason::ApplicationHidden => Some(Dismissal::ApplicationHidden),
        ToastDismissalReason::TimedOut => Some(Dismissal::TimedOut),
        _ => None,
    }
}

/// When the Action Center is to drop the toast: once it can no longer be answered.
fn expiration() -> windows::core::Result<IReference<DateTime>> {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let ticks = toast::windows_ticks(since_epoch + ANSWERABLE);
    PropertyValue::CreateDateTime(DateTime { UniversalTime: ticks })?.cast()
}
