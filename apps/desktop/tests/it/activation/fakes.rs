//! The fake activator and the app the activation tests run on.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::Dock;
use bitwire_desktop::activation::{ARGUMENT, Activator, Observed, UrgencyHint, WindowActivator, ask_anew};
use bitwire_desktop::add::Pending;
use bitwire_desktop::tray::Tray;
use bw_core::ports::ClockPort;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::{App, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::clock::ManualClock;

pub(super) const START: &str = "/usr/bin/bitwire-desktop";
pub(super) const LINK: &str = "https://a.example/one.iso";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Told {
    Focused { window: String },
    Presented { window: String, token: Option<String> },
    Attention { window: String, is_wanted: bool },
}

#[derive(Default)]
pub(super) struct FakeActivator {
    pub(super) told: Mutex<Vec<Told>>,
    /// `None` reads as the system that cannot tell.
    pub(super) observed: Option<Observed>,
    pub(super) is_active: AtomicBool,
    pub(super) is_raise_refused: bool,
    pub(super) lines: Mutex<Vec<String>>,
}

impl FakeActivator {
    pub(super) fn lines(&self) -> Vec<String> {
        std::mem::take(&mut *self.lines.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn told(&self) -> Vec<Told> {
        std::mem::take(&mut *self.told.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn tell(&self, told: Told) {
        self.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(told);
    }
}

impl WindowActivator<MockRuntime> for FakeActivator {
    fn focus(&self, window: &WebviewWindow<MockRuntime>) -> tauri::Result<()> {
        self.tell(Told::Focused {
            window: window.label().to_owned(),
        });
        Ok(())
    }

    fn present(&self, window: &WebviewWindow<MockRuntime>, token: Option<&str>) -> tauri::Result<()> {
        self.tell(Told::Presented {
            window: window.label().to_owned(),
            token: token.map(str::to_owned),
        });
        if self.is_raise_refused {
            return Err(tauri::Error::FailedToReceiveMessage);
        }
        Ok(())
    }

    fn ask_for_attention(&self, window: &WebviewWindow<MockRuntime>) -> tauri::Result<bool> {
        Ok(ask_anew(&Hint {
            fake: self,
            window: window.label(),
        }))
    }

    fn stop_asking_for_attention(&self, window: &WebviewWindow<MockRuntime>) -> tauri::Result<()> {
        self.tell(attention(window.label(), false));
        Ok(())
    }

    fn observe(&self, _window: &WebviewWindow<MockRuntime>) -> Observed {
        self.observed.clone().unwrap_or(Observed::Unknown)
    }

    fn report(&self, line: &str) {
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.to_owned());
    }
}

/// The fake's window as the toolkit holds it: its focus, and each change
/// of its urgency hint told.
struct Hint<'a> {
    fake: &'a FakeActivator,
    window: &'a str,
}

impl UrgencyHint for Hint<'_> {
    fn is_active(&self) -> bool {
        self.fake.is_active.load(Ordering::SeqCst)
    }

    fn set_urgency_hint(&self, is_wanted: bool) {
        self.fake.tell(attention(self.window, is_wanted));
    }
}

/// An app with no window yet, as when the main window is gone, over
/// `activator`.
pub(super) fn app_without_windows(activator: &Arc<FakeActivator>) -> App<MockRuntime> {
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(Dock::default());
    app.manage(Tray::default());
    app.manage(Pending::default());
    let activator: Arc<dyn WindowActivator<MockRuntime>> = Arc::clone(activator) as _;
    let clock: Arc<dyn ClockPort> = Arc::new(ManualClock::new());
    app.manage(Activator::new(activator, clock));
    app
}

/// An app with its main window open, over `activator` and `clock`.
pub(super) fn app_on(activator: &Arc<FakeActivator>, clock: &Arc<ManualClock>) -> App<MockRuntime> {
    let app = app_without_windows(activator, clock);
    WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .expect("main window");
    app
}

/// An app that has not opened a window yet.
pub(super) fn app_without_windows(
    activator: &Arc<FakeActivator>,
    clock: &Arc<ManualClock>,
) -> App<MockRuntime> {
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(Dock::default());
    app.manage(Tray::default());
    app.manage(Pending::default());
    let activator: Arc<dyn WindowActivator<MockRuntime>> = Arc::clone(activator) as _;
    let clock: Arc<dyn ClockPort> = Arc::clone(clock) as _;
    app.manage(Activator::new(activator, clock));
    app
}

pub(super) fn app(activator: &Arc<FakeActivator>) -> App<MockRuntime> {
    app_on(activator, &Arc::new(ManualClock::new()))
}

pub(super) fn presented(window: &str, token: Option<&str>) -> Told {
    Told::Presented {
        window: window.to_owned(),
        token: token.map(str::to_owned),
    }
}

pub(super) fn attention(window: &str, is_wanted: bool) -> Told {
    Told::Attention {
        window: window.to_owned(),
        is_wanted,
    }
}

/// The desktop announcing a window again: the hint cleared, then set.
pub(super) fn asked_anew(window: &str) -> [Told; 2] {
    [attention(window, false), attention(window, true)]
}

pub(super) fn arguments(arguments: &[&str]) -> Vec<String> {
    arguments.iter().map(|&argument| argument.to_owned()).collect()
}

pub(super) fn token_argument(token: &str) -> String {
    format!("{ARGUMENT}{token}")
}
