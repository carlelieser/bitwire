//! Whether the welcome flow is open, and what asked for the main window
//! meanwhile (FEATURES F-5.1; P-103, P-109; #401). The page tells the shell
//! when the flow shows and when it ends; until then the tray's **Settings…**,
//! the macOS app menu's, an add dialog that would open in a window of its
//! own, and 'show job' and 'show view' wait here, in order, with the flow's
//! window brought forward, and are carried out when the flow ends.

use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime};

use crate::activation::{Activation, Trigger};
use crate::add::{self, Offer, Origin};
use crate::{complaint, settings_window, tray, window};

/// What asked for the main window, to be carried out once the flow ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// The settings window, from the tray or the app menu.
    Settings,
    /// The add dialog, as the main window's sheet.
    Add { text: String, origin: Origin },
    /// The download with this id.
    ShowJob(String),
    /// The sidebar view with this stored key.
    ShowView(String),
}

/// A request that waits, and what asked, so its failure is told as that did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub request: Request,
    pub trigger: Trigger,
}

#[derive(Default)]
struct Inner {
    is_open: bool,
    waiting: Vec<Held>,
}

/// The flow, closed until the page says otherwise.
#[derive(Default)]
pub struct SetupState {
    inner: Mutex<Inner>,
}

impl SetupState {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps `held` for the end of the flow while it is open; with it
    /// closed, gives `held` back to be carried out at once.
    pub fn hold(&self, held: Held) -> Result<(), Held> {
        let mut inner = self.inner();
        if !inner.is_open {
            return Err(held);
        }
        inner.waiting.push(held);
        Ok(())
    }

    /// The flow shows or ends. What waited, in order, once it ends.
    pub fn set_open(&self, is_open: bool) -> Vec<Held> {
        let mut inner = self.inner();
        inner.is_open = is_open;
        if is_open {
            return Vec::new();
        }
        std::mem::take(&mut inner.waiting)
    }

    /// Closed, with nothing waiting: a page that starts again knows nothing
    /// of the flow the last one showed.
    pub fn reset(&self) {
        *self.inner() = Inner::default();
    }
}

/// Keeps `request` for the end of the flow and brings the flow's window
/// forward, when the flow is open; `false` when it is not, and the request
/// is the caller's to carry out.
pub fn hold<R: Runtime>(app: &AppHandle<R>, request: Request, activation: &Activation) -> bool {
    let held = Held {
        request,
        trigger: activation.trigger(),
    };
    if app.state::<SetupState>().hold(held).is_err() {
        return false;
    }
    window::show(app, activation);
    true
}

/// A start of the main window's page: whatever the last page showed is gone
/// with it, and nothing it held is carried out. The page tells again if its
/// flow shows.
pub fn on_page_load<R: Runtime>(app: &AppHandle<R>, label: &str, event: PageLoadEvent) {
    if label == window::MAIN && event == PageLoadEvent::Started {
        app.state::<SetupState>().reset();
    }
}

/// Carries out what waited, in order; each that fails is told as its own
/// asker tells a failure.
pub fn set_open<R: Runtime>(app: &AppHandle<R>, is_open: bool) {
    for held in app.state::<SetupState>().set_open(is_open) {
        if let Err(cause) = carry_out(app, &held) {
            complaint::show(app, &cause, held.trigger);
        }
    }
}

fn carry_out<R: Runtime>(app: &AppHandle<R>, held: &Held) -> Result<(), String> {
    let activation = Activation::by(held.trigger);
    match &held.request {
        Request::Settings => settings_window::open_at(app, None, &activation)
            .map_err(|error| format!("Bitwire can't open the settings: {error}.")),
        Request::Add { text, origin } => {
            let offer = Offer {
                text,
                origin: *origin,
            };
            add::window::open_in_main(app, &offer, &activation)
                .map_err(|error| format!("Bitwire can't open the add dialog: {error}."))
        }
        Request::ShowJob(id) => tray::show_job(app, id),
        Request::ShowView(key) => tray::show_view(app, key),
    }
}

/// The flow shows (`open`) or ends: **Done**, **Skip setup**, or the engine
/// setting the mark from elsewhere. Async, because opening a window in a
/// blocking command deadlocks on Windows.
#[tauri::command]
pub async fn setup_state(app: AppHandle, open: bool) {
    set_open(&app, open);
}
