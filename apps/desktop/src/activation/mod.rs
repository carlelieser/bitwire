//! Bringing an open window to the front with focus (FEATURES F-5.1
//! *Settings*). Where the system guards focus, as Wayland compositors do, a
//! request from outside the app activates the window with the token of the
//! input that asked, and asks for attention when there is none. Each attempt
//! writes one `window.raise` line (ARCHITECTURE §10.1).

#[cfg(target_os = "linux")]
mod linux;
mod report;
mod start;
mod system;

use std::fmt;
use std::sync::Arc;

use tauri::{Manager, Runtime, WebviewWindow, Wry};

#[cfg(target_os = "linux")]
pub use linux::hand_over;
pub use report::{Observed, Parent};
pub use start::{ARGUMENT, SecondStart, from_environment, second_start, with_token};
pub use system::System;

/// What asked for the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    SecondInstance,
    Tray,
    /// The app's own menu: the command palette.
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
    /// Marks the window in the dock or taskbar, or clears the mark.
    fn set_attention(&self, window: &WebviewWindow<R>, is_wanted: bool) -> tauri::Result<()>;
    /// What the system says of the window, where it can tell.
    fn observe(&self, window: &WebviewWindow<R>) -> Option<Observed>;
    /// Writes a line of the shell's log.
    fn report(&self, line: &str);
}

/// The shell's activator, managed as app state.
pub struct Activator<R: Runtime = Wry>(Arc<dyn WindowActivator<R>>);

impl<R: Runtime> Activator<R> {
    pub fn new(activator: Arc<dyn WindowActivator<R>>) -> Self {
        Self(activator)
    }
}

/// Raises an open window and gives it focus, and writes how it went.
pub fn bring_forward<R: Runtime>(window: &WebviewWindow<R>, activation: &Activation) -> tauri::Result<()> {
    let activator = activator(window);
    let before = report::Before::of(window, activator.observe(window));
    let raised = raise(activator.as_ref(), window, activation);
    activator.report(&before.line(window.label(), activation, raised.is_ok()));
    raised?;
    if activation.is_unvouched() {
        return activator.set_attention(window, true);
    }
    Ok(())
}

fn raise<R: Runtime>(
    activator: &dyn WindowActivator<R>,
    window: &WebviewWindow<R>,
    activation: &Activation,
) -> tauri::Result<()> {
    match activation.token.as_deref() {
        Some(token) => activator.present(window, Some(token)),
        None if activation.trigger.is_in_app() => activator.focus(window),
        None => activator.present(window, None),
    }
}

/// A window that gains focus no longer asks for attention.
pub fn on_focused<R: Runtime>(window: &WebviewWindow<R>) -> tauri::Result<()> {
    activator(window).set_attention(window, false)
}

fn activator<R: Runtime>(window: &WebviewWindow<R>) -> Arc<dyn WindowActivator<R>> {
    Arc::clone(&window.state::<Activator<R>>().0)
}
