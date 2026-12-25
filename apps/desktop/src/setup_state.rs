//! Whether the welcome flow is open (#401, #596). Requests for the main window
//! (settings, add dialog, show job or view) wait here until the flow ends,
//! then run in order; only the latest view-choosing request survives. A page
//! silent for [`PATIENCE`] after loading has no flow open.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bw_core::ports::ClockPort;
use tauri::async_runtime::JoinHandle;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime};

use crate::activation::{Activation, Trigger};
use crate::add::{self, Offer, Origin};
use crate::{complaint, settings_window, tray, window};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Settings,
    Add { text: String, origin: Origin },
    ShowJob(String),
    ShowView(String),
}

impl Request {
    /// A later view supersedes an earlier one (#596); an add carries what the
    /// person gave and is never dropped.
    fn is_view(&self) -> bool {
        match self {
            Self::Settings | Self::ShowJob(_) | Self::ShowView(_) => true,
            Self::Add { .. } => false,
        }
    }
}

/// The trigger is kept so a failure is told as that trigger tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub request: Request,
    pub trigger: Trigger,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Flow {
    #[default]
    Unknown,
    Open,
    Closed,
}

#[derive(Default)]
struct Inner {
    flow: Flow,
    waiting: Vec<Held>,
    /// Lets a deadline of an earlier page load end nothing.
    page: u64,
    is_timed: bool,
}

pub const PATIENCE: Duration = Duration::from_secs(10);

pub struct SetupState {
    inner: Mutex<Inner>,
    clock: Arc<dyn ClockPort>,
    deadline: Mutex<Option<JoinHandle<()>>>,
}

impl SetupState {
    pub fn new(clock: Arc<dyn ClockPort>) -> Self {
        Self {
            inner: Mutex::default(),
            clock,
            deadline: Mutex::new(None),
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn hold(&self, held: Held) -> Result<(), Held> {
        let mut inner = self.inner();
        if inner.flow == Flow::Closed {
            return Err(held);
        }
        if held.request.is_view() {
            inner.waiting.retain(|waiting| !waiting.request.is_view());
        }
        inner.waiting.push(held);
        Ok(())
    }

    pub fn set_open(&self, is_open: bool) -> Vec<Held> {
        self.end_deadline();
        let mut inner = self.inner();
        inner.flow = if is_open { Flow::Open } else { Flow::Closed };
        if is_open {
            return Vec::new();
        }
        std::mem::take(&mut inner.waiting)
    }

    /// A reloaded page knows nothing of the flow the last one showed.
    pub fn reset(&self) {
        self.end_deadline();
        let mut inner = self.inner();
        let page = inner.page + 1;
        *inner = Inner {
            page,
            ..Inner::default()
        };
    }

    fn arm(&self) -> Option<u64> {
        let mut inner = self.inner();
        if inner.flow != Flow::Unknown || inner.is_timed {
            return None;
        }
        inner.is_timed = true;
        Some(inner.page)
    }

    fn time_out(&self, page: u64) -> Option<Vec<Held>> {
        let mut inner = self.inner();
        if inner.flow != Flow::Unknown || inner.page != page {
            return None;
        }
        inner.flow = Flow::Closed;
        Some(std::mem::take(&mut inner.waiting))
    }

    fn keep_deadline(&self, deadline: JoinHandle<()>) {
        let earlier = self
            .deadline
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(deadline);
        if let Some(earlier) = earlier {
            earlier.abort();
        }
    }

    fn end_deadline(&self) {
        let ended = self
            .deadline
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(ended) = ended {
            ended.abort();
        }
    }

    pub async fn settled(&self) {
        let deadline = self
            .deadline
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(deadline) = deadline {
            drop(deadline.await);
        }
    }
}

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

pub fn on_page_load<R: Runtime>(app: &AppHandle<R>, label: &str, event: PageLoadEvent) {
    if label != window::MAIN {
        return;
    }
    match event {
        PageLoadEvent::Started => app.state::<SetupState>().reset(),
        PageLoadEvent::Finished => start_deadline(app),
    }
}

/// Keeps a page that never answers from holding requests for good.
fn start_deadline<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<SetupState>();
    let Some(page) = state.arm() else {
        return;
    };
    let (clock, app) = (Arc::clone(&state.clock), app.clone());
    state.keep_deadline(tauri::async_runtime::spawn(async move {
        clock.sleep(PATIENCE).await;
        let timed_out = app.state::<SetupState>().time_out(page);
        if let Some(waited) = timed_out {
            crate::logged::said("setup_state_timeout");
            release(&app, waited);
        }
    }));
}

pub fn set_open<R: Runtime>(app: &AppHandle<R>, is_open: bool) {
    release(app, app.state::<SetupState>().set_open(is_open));
}

fn release<R: Runtime>(app: &AppHandle<R>, waited: Vec<Held>) {
    for held in waited {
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

/// Async, because opening a window in a blocking command deadlocks on Windows.
#[tauri::command]
pub async fn setup_state(app: AppHandle, open: bool) {
    set_open(&app, open);
}
