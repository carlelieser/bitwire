//! Bringing an open window to the front with focus. Where the system guards
//! focus (Wayland), a request from outside the app activates the window with
//! the asking input's token, and asks for attention when there is none or the
//! window is not active shortly after (ARCHITECTURE §10.1).

#[cfg(target_os = "linux")]
mod environment;
mod hand_over;
#[cfg(target_os = "linux")]
mod linux;
mod report;
mod start;
mod system;

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bw_core::ports::ClockPort;
use tauri::async_runtime::JoinHandle;
use tauri::{Manager, Runtime, WebviewWindow, Wry};

#[cfg(target_os = "linux")]
pub use environment::take_activation_token;
pub use hand_over::{Handed, PATIENCE, SessionBus, hand_over_within};
#[cfg(target_os = "linux")]
pub use linux::hand_over;
pub use report::{Line, Observed, Parent, start_line};
pub use start::{
    ARGUMENT, BusAddress, Given, SecondStart, Taken, VARIABLES, bus_address, second_start, taken, with_token,
};
pub use system::System;

/// The single-instance plugin version whose bus name, path and method the
/// hand-over copies; a test holds the lock file to it.
pub const SINGLE_INSTANCE_VERSION: &str = "2.5.5";

pub const FOCUS_PATIENCE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Start,
    SecondInstance,
    Tray,
    Menu,
    Shortcut,
    Notification,
    Dock,
    /// No tray host was there to bring the hidden main window back.
    TrayLost,
}

impl Trigger {
    pub fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::SecondInstance => "second_instance",
            Self::Tray => "tray",
            Self::Menu => "menu",
            Self::Shortcut => "shortcut",
            Self::Notification => "notification",
            Self::Dock => "dock",
            Self::TrayLost => "tray_lost",
        }
    }

    fn is_in_app(self) -> bool {
        matches!(self, Self::Menu | Self::Shortcut)
    }

    /// The start's own first showing and the tray coming back were not asked
    /// for by anyone, so they never ask for attention.
    fn may_ask_for_attention(self) -> bool {
        !matches!(self, Self::Start | Self::TrayLost)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Activation {
    trigger: Trigger,
    given: Given,
}

impl Activation {
    pub fn new(trigger: Trigger, token: Option<String>) -> Self {
        Self::given(trigger, token.map_or(Given::None, Given::Token))
    }

    pub fn given(trigger: Trigger, given: Given) -> Self {
        Self { trigger, given }
    }

    pub fn by(trigger: Trigger) -> Self {
        #[cfg(target_os = "linux")]
        if trigger.is_in_app() {
            return Self::given(trigger, super::start::Given::Implicit);
        }
        Self::new(trigger, None)
    }

    pub fn trigger(&self) -> Trigger {
        self.trigger
    }

    fn token(&self) -> Option<&str> {
        self.given.token()
    }

    /// Outside the app and with no token, so it asks for attention too.
    fn is_unvouched(&self) -> bool {
        self.token().is_none() && !self.trigger.is_in_app() && self.trigger.may_ask_for_attention()
    }
}

/// The token stays out of anything printed.
impl fmt::Debug for Activation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Activation")
            .field("trigger", &self.trigger)
            .field("token", &self.given)
            .finish()
    }
}

pub trait WindowActivator<R: Runtime>: Send + Sync {
    fn focus(&self, window: &WebviewWindow<R>) -> tauri::Result<()>;
    fn present(&self, window: &WebviewWindow<R>, token: Option<&str>) -> tauri::Result<()>;
    /// [`ask_anew`] as one step where the window lives, so focus cannot come
    /// between the check and the ask; `true` when it asked.
    fn ask_for_attention(&self, window: &WebviewWindow<R>) -> tauri::Result<bool>;
    fn stop_asking_for_attention(&self, window: &WebviewWindow<R>) -> tauri::Result<()>;
    fn observe(&self, window: &WebviewWindow<R>) -> Observed;
    fn report(&self, line: &Line);
}

pub struct Activator<R: Runtime = Wry> {
    system: Arc<dyn WindowActivator<R>>,
    clock: Arc<dyn ClockPort>,
    checks: Mutex<Vec<JoinHandle<()>>>,
}

impl<R: Runtime> Activator<R> {
    pub fn new(system: Arc<dyn WindowActivator<R>>, clock: Arc<dyn ClockPort>) -> Self {
        Self {
            system,
            clock,
            checks: Mutex::new(Vec::new()),
        }
    }

    pub async fn settled(&self) {
        let checks = std::mem::take(&mut *self.checks.lock().unwrap_or_else(PoisonError::into_inner));
        for check in checks {
            drop(check.await);
        }
    }

    /// The ask waits on the main thread, so it runs off the async workers.
    fn check_focus_later(&self, window: &WebviewWindow<R>, trigger: Trigger) {
        let (system, clock, window) = (Arc::clone(&self.system), Arc::clone(&self.clock), window.clone());
        let check = tauri::async_runtime::spawn(async move {
            clock.sleep(FOCUS_PATIENCE).await;
            let ask =
                tauri::async_runtime::spawn_blocking(move || ask_late(system.as_ref(), &window, trigger));
            drop(ask.await);
        });
        let mut checks = self.checks.lock().unwrap_or_else(PoisonError::into_inner);
        checks.retain(|done| !done.inner().is_finished());
        checks.push(check);
    }
}

pub fn bring_forward<R: Runtime>(window: &WebviewWindow<R>, activation: &Activation) -> tauri::Result<()> {
    let activator = window.state::<Activator<R>>();
    let system = activator.system.as_ref();
    let before = report::Before::of(window, system.observe(window));
    let raised = raise(system, window, activation);
    let asked = if raised.is_ok() && activation.is_unvouched() {
        system.ask_for_attention(window)
    } else {
        Ok(false)
    };
    let after = report::After {
        is_raised: raised.is_ok(),
        has_urgency_hint: asked.as_ref().is_ok_and(|&has| has),
    };
    system.report(&before.line(window.label(), activation, &after));
    raised?;
    asked?;
    if activation.token().is_some() && activation.trigger.may_ask_for_attention() {
        activator.check_focus_later(window, activation.trigger);
    }
    Ok(())
}

fn raise<R: Runtime>(
    system: &dyn WindowActivator<R>,
    window: &WebviewWindow<R>,
    activation: &Activation,
) -> tauri::Result<()> {
    match activation.token() {
        Some(token) => system.present(window, Some(token)),
        None if activation.trigger.is_in_app() => system.focus(window),
        None => system.present(window, None),
    }
}

fn ask_late<R: Runtime>(system: &dyn WindowActivator<R>, window: &WebviewWindow<R>, trigger: Trigger) {
    match system.ask_for_attention(window) {
        Ok(true) => system.report(&report::attention_line(window.label(), trigger)),
        Ok(false) => {}
        Err(_) => crate::logged::window_line(&report::cannot_ask_line(window.label())),
    }
}

pub trait UrgencyHint {
    fn is_active(&self) -> bool;
    fn set_urgency_hint(&self, is_wanted: bool);
}

/// Clears the hint first so the window manager is asked again. `true` when it
/// asked.
pub fn ask_anew(window: &impl UrgencyHint) -> bool {
    if window.is_active() {
        return false;
    }
    window.set_urgency_hint(false);
    window.set_urgency_hint(true);
    true
}

pub fn on_focused<R: Runtime>(window: &WebviewWindow<R>) {
    let activator = window.state::<Activator<R>>();
    if activator.system.stop_asking_for_attention(window).is_err() {
        crate::logged::window_line(&report::cannot_stop_asking_line(window.label()));
    }
}
