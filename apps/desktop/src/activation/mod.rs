//! Bringing an open window to the front with focus (FEATURES F-5.1
//! *Settings*). Where the system guards focus, as Wayland compositors do, a
//! request from outside the app activates the window with the token of the
//! input that asked, and asks for attention when there is none, or when the
//! window has not taken focus shortly after. Each attempt writes one
//! `window.raise` line (ARCHITECTURE §10.1).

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

pub use hand_over::{Handed, PATIENCE, SessionBus, hand_over_within};
#[cfg(target_os = "linux")]
pub use linux::hand_over;
pub use report::{Observed, Parent};
pub use start::{
    ARGUMENT, BusAddress, Environment, ProcessEnvironment, SecondStart, VARIABLES, bus_address,
    from_environment, second_start, take_token, with_token,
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
    /// The app's own menus: the command palette and the macOS app menu.
    Menu,
    /// `⌘,` / `Ctrl+,`.
    Shortcut,
    Notification,
    /// The macOS Dock icon.
    Dock,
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
        }
    }

    /// Asked from inside the app, which holds focus.
    fn is_in_app(self) -> bool {
        matches!(self, Self::Menu | Self::Shortcut)
    }
}

/// A request to bring a window forward: what asked, and the system's
/// activation token of the input that asked, when there is one.
#[derive(Clone, PartialEq, Eq)]
pub struct Activation {
    trigger: Trigger,
    token: Option<String>,
}

impl Activation {
    pub fn new(trigger: Trigger, token: Option<String>) -> Self {
        Self { trigger, token }
    }

    pub fn by(trigger: Trigger) -> Self {
        Self::new(trigger, None)
    }

    /// Outside the app and with no token, so it asks for attention too.
    fn is_unvouched(&self) -> bool {
        self.token.is_none() && !self.trigger.is_in_app()
    }
}

/// The token stays out of anything printed.
impl fmt::Debug for Activation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let token = self.token.as_ref().map(|_| "..");
        formatter
            .debug_struct("Activation")
            .field("trigger", &self.trigger)
            .field("token", &token)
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
    /// Whether the window has focus now.
    fn is_active(&self, window: &WebviewWindow<R>) -> bool;
    /// Sets or clears the window's urgency hint.
    fn set_attention(&self, window: &WebviewWindow<R>, is_wanted: bool) -> tauri::Result<()>;
    /// What the system says of the window's transient parent.
    fn observe(&self, window: &WebviewWindow<R>) -> Observed;
    /// Writes a line of the shell's log.
    fn report(&self, line: &str);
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

    /// Asks for attention if the window has not taken focus in time.
    fn check_focus_later(&self, window: &WebviewWindow<R>) {
        let (system, clock, window) = (Arc::clone(&self.system), Arc::clone(&self.clock), window.clone());
        let check = tauri::async_runtime::spawn(async move {
            clock.sleep(FOCUS_PATIENCE).await;
            if ask_for_attention(system.as_ref(), &window).is_err() {
                eprintln!("bitwire: the {} window can't ask for attention", window.label());
            }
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
        ask_for_attention(system, window)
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
    if activation.token.is_some() {
        activator.check_focus_later(window);
    }
    Ok(())
}

fn raise<R: Runtime>(
    system: &dyn WindowActivator<R>,
    window: &WebviewWindow<R>,
    activation: &Activation,
) -> tauri::Result<()> {
    match activation.token.as_deref() {
        Some(token) => system.present(window, Some(token)),
        None if activation.trigger.is_in_app() => system.focus(window),
        None => system.present(window, None),
    }
}

/// Asks anew each time, clearing the hint first so the desktop announces it
/// again; a window that has focus asks for nothing. `true` when it asked.
fn ask_for_attention<R: Runtime>(
    system: &dyn WindowActivator<R>,
    window: &WebviewWindow<R>,
) -> tauri::Result<bool> {
    if system.is_active(window) {
        return Ok(false);
    }
    system.set_attention(window, false)?;
    system.set_attention(window, true)?;
    Ok(true)
}

/// A window that gains focus no longer asks for attention.
pub fn on_focused<R: Runtime>(window: &WebviewWindow<R>) -> tauri::Result<()> {
    window.state::<Activator<R>>().system.set_attention(window, false)
}
