//! The COM activator Windows hands every toast activation to, from the
//! screen or the Action Center ("Activating toast notifications from
//! desktop apps", Microsoft Learn): a class registered for this process,
//! on a thread of its own whose multithreaded apartment keeps it registered.
#![allow(
    unsafe_code,
    reason = "registering a COM class and reading what COM passes it have no safe form"
)]

use std::ffi::c_void;
use std::sync::mpsc;

use tauri::AppHandle;
use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_POINTER};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoInitializeEx, CoRegisterClassObject, IClassFactory,
    IClassFactory_Impl, REGCLS_MULTIPLEUSE,
};
use windows::Win32::UI::Notifications::{
    INotificationActivationCallback, INotificationActivationCallback_Impl, NOTIFICATION_USER_INPUT_DATA,
};
use windows::core::{BOOL, GUID, IUnknown, Interface, PCWSTR, Ref, implement};

use super::toast::activation_of;

/// Registers the activator `class`, a braced class id, for as long as the app runs.
pub fn register(app: AppHandle, class: &str) -> Result<(), String> {
    let failed = |cause: &dyn std::fmt::Display| {
        format!("Bitwire can't register its notification activator: {cause}.")
    };
    let class = GUID::try_from(class.trim_start_matches('{').trim_end_matches('}'))
        .map_err(|error| failed(&error))?;
    let (sender, registered) = mpsc::channel();
    std::thread::Builder::new()
        .name("bitwire-toasts".to_owned())
        .spawn(move || {
            let served = serve(app, &class);
            let is_serving = served.is_ok();
            drop(sender.send(served));
            if is_serving {
                // The apartment, and the class registered in it, last while this thread does.
                loop {
                    std::thread::park();
                }
            }
        })
        .map_err(|error| failed(&error))?;
    registered
        .recv()
        .map_err(|error| failed(&error))?
        .map_err(|error| failed(&error))
}

fn serve(app: AppHandle, class: &GUID) -> windows::core::Result<()> {
    // SAFETY: this thread joins the multithreaded apartment, which it never leaves.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let factory: IClassFactory = Factory { app }.into();
    let unknown: IUnknown = factory.cast()?;
    // SAFETY: `class` outlives the call; COM keeps its own reference to the factory.
    unsafe { CoRegisterClassObject(class, &unknown, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE) }.map(drop)
}

#[implement(IClassFactory)]
struct Factory {
    app: AppHandle,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        interface: *const GUID,
        object: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        if object.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: checked above; COM expects no object back from a call that fails.
        unsafe { *object = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        if interface.is_null() {
            return Err(E_POINTER.into());
        }
        let callback: INotificationActivationCallback = Callback {
            app: self.app.clone(),
        }
        .into();
        // SAFETY: COM passes the interface it wants and a place for it, both checked above.
        unsafe { callback.query(interface, object) }.ok()
    }

    fn LockServer(&self, _lock: BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}

#[implement(INotificationActivationCallback)]
struct Callback {
    app: AppHandle,
}

impl INotificationActivationCallback_Impl for Callback_Impl {
    fn Activate(
        &self,
        _app_id: &PCWSTR,
        arguments: &PCWSTR,
        _data: *const NOTIFICATION_USER_INPUT_DATA,
        _count: u32,
    ) -> windows::core::Result<()> {
        if arguments.is_null() {
            return Ok(());
        }
        // SAFETY: Windows passes a string that ends in NUL and lives for this call.
        let Ok(arguments) = (unsafe { arguments.to_string() }) else {
            return Ok(());
        };
        if let Some((id, response)) = activation_of(&arguments) {
            super::answer(&self.app, &id, response);
        }
        Ok(())
    }
}
