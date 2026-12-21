//! The Linux clipboard (FEATURES F-1.2). The system tells of each change
//! (data-control on Wayland, XFixes on X11, GTK while focused where the
//! compositor has no data-control); nothing is read to find one. The
//! watchers run only while the monitor is on.

mod focused;
mod wayland;
mod x11;

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use os_pipe::PipeReader;
use tauri::AppHandle;

use super::board::{Access, Board};
use super::changes::{Pending, drain};
use super::guard::{Copied, Skip};

/// How long the copying app has to write its text, in steps on the clock.
const STEP: Duration = Duration::from_millis(10);
const STEPS: u32 = 100;

enum Backend {
    Wayland(wayland::Watch),
    X11(Box<x11::Watch>),
    Focused(Arc<focused::Watch>),
    Unavailable(String),
}

pub struct Clipboard {
    app: AppHandle,
    clock: Arc<dyn ClockPort>,
    backend: Mutex<Option<Arc<Backend>>>,
    /// GTK's watch is kept once made; it only counts what GTK sees anyway.
    focused: OnceLock<Result<Arc<focused::Watch>, String>>,
}

impl Clipboard {
    pub fn new(app: AppHandle, clock: Arc<dyn ClockPort>) -> Self {
        Self {
            app,
            clock,
            backend: Mutex::new(None),
            focused: OnceLock::new(),
        }
    }

    fn backend(&self) -> Arc<Backend> {
        let mut backend = self.backend.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(backend.get_or_insert_with(|| Arc::new(self.start())))
    }

    /// On Wayland, data-control or else GTK while focused; never X11 through
    /// XWayland, which would read in the background where the desktop does not allow it.
    fn start(&self) -> Backend {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return match wayland::Watch::start() {
                wayland::Started::Watching(watch) => Backend::Wayland(watch),
                wayland::Started::NoDataControl => self.focused(),
                wayland::Started::Failed(cause) => Backend::Unavailable(cause),
            };
        }
        if std::env::var_os("DISPLAY").is_some() {
            return x11::Watch::start()
                .map_or_else(Backend::Unavailable, |watch| Backend::X11(Box::new(watch)));
        }
        Backend::Unavailable("This desktop has no clipboard Bitwire can watch.".to_owned())
    }

    fn focused(&self) -> Backend {
        let made = self
            .focused
            .get_or_init(|| focused::Watch::start(&self.app).map(Arc::new));
        made.clone().map_or_else(Backend::Unavailable, Backend::Focused)
    }

    async fn read_pipe(&self, pending: Option<Pending<PipeReader>>) -> Result<Copied, String> {
        let mut pipe = match pending {
            Some(Pending::Waiting(pipe)) => pipe,
            Some(Pending::Skipped(skip)) => return Ok(Copied::Skipped(skip)),
            None => return Ok(Copied::Skipped(Skip::NoText)),
        };
        let failed = |error: std::io::Error| format!("The clipboard can't be read: {error}.");
        rustix::io::ioctl_fionbio(&pipe, true).map_err(|error| failed(error.into()))?;
        let mut read = Vec::new();
        for _ in 0..STEPS {
            if let Some(copied) = drain(&mut pipe, &mut read).map_err(failed)? {
                return Ok(copied);
            }
            self.clock.sleep(STEP).await;
        }
        Err("The app that copied didn't hand over the clipboard.".to_owned())
    }
}

#[async_trait]
impl Board for Clipboard {
    fn watch(&self, is_on: bool) {
        if !is_on {
            self.backend.lock().unwrap_or_else(PoisonError::into_inner).take();
        }
    }

    async fn access(&self) -> Access {
        match *self.backend() {
            Backend::Focused(_) => Access::FocusedOnly,
            _ => Access::Allowed,
        }
    }

    async fn change_count(&self) -> Result<u64, String> {
        match &*self.backend() {
            Backend::Wayland(watch) => watch.changes().count(),
            Backend::X11(watch) => watch.changes().count(),
            Backend::Focused(watch) => watch.changes().count(),
            Backend::Unavailable(cause) => Err(cause.clone()),
        }
    }

    async fn read(&self) -> Result<Copied, String> {
        let backend = self.backend();
        match &*backend {
            Backend::Wayland(watch) => self.read_pipe(watch.changes().take()).await,
            Backend::X11(watch) => watch.read(self.clock.as_ref()).await,
            Backend::Focused(watch) => watch.read().await,
            Backend::Unavailable(cause) => Err(cause.clone()),
        }
    }
}
