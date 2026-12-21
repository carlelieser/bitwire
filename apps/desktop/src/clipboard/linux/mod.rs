//! The Linux clipboard (FEATURES F-1.2). The system tells of each change
//! (data-control on Wayland, XFixes on X11, GTK while focused where the
//! compositor has no data-control); nothing is read to find one. The
//! watchers run only while the monitor is on, and one that fails is started
//! again after a wait that grows while it keeps failing.

mod focused;
mod wayland;
mod x11;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use os_pipe::PipeReader;
use tauri::AppHandle;

use super::board::{Access, Board};
use super::changes::{Pending, drain};
use super::guard::{Copied, Skip};
use super::watcher::{Display, Restarting, display_of};

/// How long the copying app has to write its text, in steps on the clock.
const STEP: Duration = Duration::from_millis(10);
const STEPS: u32 = 100;

enum Backend {
    Wayland(wayland::Watch),
    X11(Box<x11::Watch>),
    Focused(Arc<focused::Watch>),
}

pub struct Clipboard {
    app: AppHandle,
    clock: Arc<dyn ClockPort>,
    /// Stopped while the monitor is off, and when it fails.
    backend: Restarting<Backend>,
    /// GTK's watch is kept once made; it only counts what GTK sees anyway.
    focused: Restarting<focused::Watch>,
}

impl Clipboard {
    pub fn new(app: AppHandle, clock: Arc<dyn ClockPort>) -> Self {
        Self {
            app,
            backend: Restarting::new(Arc::clone(&clock)),
            focused: Restarting::new(Arc::clone(&clock)),
            clock,
        }
    }

    /// On Wayland, data-control or else GTK while focused.
    fn start(&self) -> Result<Backend, String> {
        let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let has_x11 = std::env::var_os("DISPLAY").is_some();
        match display_of(has_wayland, has_x11) {
            Some(Display::Wayland) => match wayland::Watch::start() {
                wayland::Started::Watching(watch) => Ok(Backend::Wayland(watch)),
                wayland::Started::NoDataControl => self.focused(),
                wayland::Started::Failed(cause) => Err(cause),
            },
            Some(Display::X11) => x11::Watch::start().map(|watch| Backend::X11(Box::new(watch))),
            None => Err("This desktop has no clipboard Bitwire can watch.".to_owned()),
        }
    }

    fn focused(&self) -> Result<Backend, String> {
        self.focused
            .get(|| focused::Watch::start(&self.app))
            .map(Backend::Focused)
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
            self.backend.stop();
        }
    }

    async fn access(&self) -> Result<Access, String> {
        self.backend.with(
            || self.start(),
            |backend| match backend {
                Backend::Focused(_) => Ok(Access::FocusedOnly),
                _ => Ok(Access::Allowed),
            },
        )
    }

    async fn change_count(&self) -> Result<u64, String> {
        self.backend.with(
            || self.start(),
            |backend| match backend {
                Backend::Wayland(watch) => watch.changes().count(),
                Backend::X11(watch) => watch.changes().count(),
                Backend::Focused(watch) => watch.changes().count(),
            },
        )
    }

    async fn read(&self) -> Result<Copied, String> {
        let backend = self.backend.get(|| self.start())?;
        match &*backend {
            Backend::Wayland(watch) => self.read_pipe(watch.changes().take()).await,
            Backend::X11(watch) => watch.read(self.clock.as_ref()).await,
            Backend::Focused(watch) => watch.read().await,
        }
    }
}
