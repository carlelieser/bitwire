//! A fake of the system's window activator on Tauri's mock runtime, which
//! records what each window was told, and an app with its main window open
//! over it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::Dock;
use bitwire_desktop::activation::{Activator, Observed, WindowActivator};
use bitwire_desktop::tray::Tray;
use bw_core::ports::ClockPort;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::{App, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::clock::ManualClock;

#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    Focused { window: String },
    Presented { window: String, token: Option<String> },
    Attention { window: String, is_wanted: bool },
}

#[derive(Default)]
pub struct FakeActivator {
    pub told: Mutex<Vec<Told>>,
    /// `None` reads as the system that cannot tell.
    pub observed: Option<Observed>,
    pub is_active: AtomicBool,
    pub is_raise_refused: bool,
    pub lines: Mutex<Vec<String>>,
}

impl FakeActivator {
    pub fn lines(&self) -> Vec<String> {
        std::mem::take(&mut *self.lines.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn told(&self) -> Vec<Told> {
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

    fn is_active(&self, _window: &WebviewWindow<MockRuntime>) -> bool {
        self.is_active.load(Ordering::SeqCst)
    }

    fn set_attention(&self, window: &WebviewWindow<MockRuntime>, is_wanted: bool) -> tauri::Result<()> {
        self.tell(Told::Attention {
            window: window.label().to_owned(),
            is_wanted,
        });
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

/// An app with its main window open, over `activator` and `clock`.
pub fn app_on(activator: &Arc<FakeActivator>, clock: &Arc<ManualClock>) -> App<MockRuntime> {
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(Dock::default());
    app.manage(Tray::default());
    let activator: Arc<dyn WindowActivator<MockRuntime>> = Arc::clone(activator) as _;
    let clock: Arc<dyn ClockPort> = Arc::clone(clock) as _;
    app.manage(Activator::new(activator, clock));
    WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .expect("main window");
    app
}

pub fn app(activator: &Arc<FakeActivator>) -> App<MockRuntime> {
    app_on(activator, &Arc::new(ManualClock::new()))
}

pub fn presented(window: &str, token: Option<&str>) -> Told {
    Told::Presented {
        window: window.to_owned(),
        token: token.map(str::to_owned),
    }
}

pub fn attention(window: &str, is_wanted: bool) -> Told {
    Told::Attention {
        window: window.to_owned(),
        is_wanted,
    }
}
