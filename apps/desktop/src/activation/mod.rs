//! Bringing an open window to the front with focus (FEATURES F-5.1
//! *Settings*). Where the system guards focus, as Wayland compositors do, a
//! request from outside the app activates the window with the token of the
//! input that asked, and asks for attention when there is none, or when the
//! window is not active shortly after. Each attempt writes one
//! `window.raise` line, and a late ask a `window.attention` line
//! (ARCHITECTURE §10.1).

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

/// How long a window raised with a token has to take focus before it asks
/// for attention after all.
pub const FOCUS_PATIENCE: Duration = Duration::from_millis(500);

/// What asked for the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// This start's own first showing of the main window.
    Start,
    SecondInstance,
    Tray,
    /// An in-app command: a menu item or a button in Bitwire's own windows.
    Menu,
    /// `⌘,` / `Ctrl+,`.
    Shortcut,
    Notification,
    /// The macOS Dock icon.
    Dock,
    /// The main window, hidden in the tray, coming back because no tray
    /// host was there to bring it back.
    TrayLost,
}

impl Trigger {
    /// Its name in the `window.raise` line.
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

    /// Asked from inside the app, which holds focus.
    fn is_in_app(self) -> bool {
        matches!(self, Self::Menu | Self::Shortcut)
    }

    /// Every raise but the ones no one asked for, the start's own first
    /// showing and the window coming back from the tray, may ask for
    /// attention.
    fn may_ask_for_attention(self) -> bool {
        !matches!(self, Self::Start | Self::TrayLost)
    }
}

/// A request to bring a window forward: what asked, and the system's
/// activation token of the input that asked, as given.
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
        Self::new(trigger, None)
    }

    /// What asked.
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

/// What bringing a window forward asks of the system.
pub trait WindowActivator<R: Runtime>: Send + Sync {
    /// Gives the window focus the runtime's own way.
    fn focus(&self, window: &WebviewWindow<R>) -> tauri::Result<()>;
    /// Raises the window and gives it focus, by the system's activation
    /// request for `token` when there is one.
    fn present(&self, window: &WebviewWindow<R>, token: Option<&str>) -> tauri::Result<()>;
    /// Asks for attention anew with [`ask_anew`], as one step where the
    /// window lives, so focus cannot come between the check and the ask;
    /// `true` when it asked.
    fn ask_for_attention(&self, window: &WebviewWindow<R>) -> tauri::Result<bool>;
    /// Stops asking for attention.
    fn stop_asking_for_attention(&self, window: &WebviewWindow<R>) -> tauri::Result<()>;
    /// What the system says of the window's transient parent.
    fn observe(&self, window: &WebviewWindow<R>) -> Observed;
    /// Writes a line of the shell's log.
    fn report(&self, line: &Line);
}

/// The shell's activator, managed as app state.
pub struct Activator<R: Runtime = Wry> {
    system: Arc<dyn WindowActivator<R>>,
    clock: Arc<dyn ClockPort>,
    /// The focus checks after token raises, not yet done.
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

    /// Waits for every focus check started so far.
    pub async fn settled(&self) {
        let checks = std::mem::take(&mut *self.checks.lock().unwrap_or_else(PoisonError::into_inner));
        for check in checks {
            drop(check.await);
        }
    }

    /// Asks for attention if the window is not active 500 ms later. The
    /// ask waits on the main thread, so it runs off the async workers.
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

/// Raises an open window and gives it focus, and writes how it went.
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

/// The late ask after a token raise, which writes its own line when it
/// asks and nothing when the window is active by then.
fn ask_late<R: Runtime>(system: &dyn WindowActivator<R>, window: &WebviewWindow<R>, trigger: Trigger) {
    match system.ask_for_attention(window) {
        Ok(true) => system.report(&report::attention_line(window.label(), trigger)),
        Ok(false) => {}
        Err(_) => crate::logged::window_line(&report::cannot_ask_line(window.label())),
    }
}

/// A window's urgency hint and focus, where the window lives.
pub trait UrgencyHint {
    fn is_active(&self) -> bool;
    fn set_urgency_hint(&self, is_wanted: bool);
}

/// Asks anew each time, clearing the hint first so the window manager is
/// asked again; a window that has focus asks for nothing. `true` when it
/// asked.
pub fn ask_anew(window: &impl UrgencyHint) -> bool {
    if window.is_active() {
        return false;
    }
    window.set_urgency_hint(false);
    window.set_urgency_hint(true);
    true
}

/// A window that gains focus no longer asks for attention; the shell's log
/// says so when the system refuses.
pub fn on_focused<R: Runtime>(window: &WebviewWindow<R>) {
    let activator = window.state::<Activator<R>>();
    if activator.system.stop_asking_for_attention(window).is_err() {
        crate::logged::window_line(&report::cannot_stop_asking_line(window.label()));
    }
}
