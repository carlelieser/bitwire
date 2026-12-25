//! Whether the welcome flow is open, and what asked for the main window
//! meanwhile (FEATURES F-5.1; P-103, P-109; #401, #596). The page tells the
//! shell when the flow shows and when it ends; until it has said, and while
//! the flow shows, the tray's **Settings…**, the macOS app menu's, an add
//! dialog that would open in a window of its own, and 'show job' and 'show
//! view' wait here, with the flow's window brought forward, and are carried
//! out in order when the flow ends: of the requests that only choose a
//! view, the latest alone. A page that says nothing within [`PATIENCE`] of
//! its load has no flow open.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bw_core::ports::ClockPort;
use tauri::async_runtime::JoinHandle;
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

impl Request {
    /// Whether it only chooses a view, which a later one supersedes (#596).
    /// An add carries what the person gave, and is never dropped.
    fn is_view(&self) -> bool {
        match self {
            Self::Settings | Self::ShowJob(_) | Self::ShowView(_) => true,
            Self::Add { .. } => false,
        }
    }
}

/// A request that waits, and what asked, so its failure is told as that did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub request: Request,
    pub trigger: Trigger,
}

/// What the shell knows of the flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Flow {
    /// The page has not said yet: at launch, and after each start of its load.
    #[default]
    Unknown,
    Open,
    Closed,
}

#[derive(Default)]
struct Inner {
    flow: Flow,
    waiting: Vec<Held>,
    /// Which start of the page this is, so a deadline of an earlier one
    /// ends nothing.
    page: u64,
    /// Whether this page's deadline is running or has run.
    is_timed: bool,
}

/// How long after the main page has loaded the shell waits for its first
/// word on the flow.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// The flow, unknown until the page says otherwise.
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

    /// Keeps `held` for the end of the flow while it is open or not known,
    /// dropping any view it supersedes; with it closed, gives `held` back
    /// to be carried out at once.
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

    /// The flow shows or ends, which the page now knows. What waited, in
    /// the order it came, once it ends.
    pub fn set_open(&self, is_open: bool) -> Vec<Held> {
        self.end_deadline();
        let mut inner = self.inner();
        inner.flow = if is_open { Flow::Open } else { Flow::Closed };
        if is_open {
            return Vec::new();
        }
        std::mem::take(&mut inner.waiting)
    }

    /// Unknown, with nothing waiting: a page that starts again knows nothing
    /// of the flow the last one showed.
    pub fn reset(&self) {
        self.end_deadline();
        let mut inner = self.inner();
        let page = inner.page + 1;
        *inner = Inner {
            page,
            ..Inner::default()
        };
    }

    /// The main page has loaded: which page, if its deadline is to start
    /// now; none once the page has spoken, or the deadline already runs.
    fn arm(&self) -> Option<u64> {
        let mut inner = self.inner();
        if inner.flow != Flow::Unknown || inner.is_timed {
            return None;
        }
        inner.is_timed = true;
        Some(inner.page)
    }

    /// The deadline of `page` has passed: what waited, if the page is still
    /// the one that was told to wait and has said nothing; the flow then
    /// counts as closed.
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

    /// Waits for the deadline, if one runs, to end.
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
/// with it, nothing it held is carried out, and the flow is not known. Its
/// end starts the deadline for the page's first word on the flow, which
/// the page tells again if its flow shows.
pub fn on_page_load<R: Runtime>(app: &AppHandle<R>, label: &str, event: PageLoadEvent) {
    if label != window::MAIN {
        return;
    }
    match event {
        PageLoadEvent::Started => app.state::<SetupState>().reset(),
        PageLoadEvent::Finished => start_deadline(app),
    }
}

/// Counts the flow closed [`PATIENCE`] from now, unless the page has said
/// by then, so a page that never answers leaves nothing held for good.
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

/// Carries out what waited, in order; each that fails is told as its own
/// asker tells a failure.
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

/// The flow shows (`open`) or ends: **Done**, **Skip setup**, or the engine
/// setting the mark from elsewhere. Async, because opening a window in a
/// blocking command deadlocks on Windows.
#[tauri::command]
pub async fn setup_state(app: AppHandle, open: bool) {
    set_open(&app, open);
}
