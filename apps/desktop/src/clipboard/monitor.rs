//! The clipboard monitor (FEATURES F-1.2): looks at the clipboard only while
//! the setting is on and reads it only when the system's change count has
//! moved. It runs in the shell, so a hidden window does not stop it.

use std::sync::Arc;
use std::time::Duration;

use bw_core::ports::ClockPort;

use super::board::{Access, Board};
use super::guard::Copied;
use super::ledger::Ledger;
use super::links::{CopiedLink, copied_links};

/// Short enough for an offer to show within 500 ms of the copy.
pub const POLL: Duration = Duration::from_millis(250);

/// How an offer reaches the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// A toast in the main window, which the person is looking at.
    Toast,
    /// An OS notification, since the window is hidden or behind another.
    Notification,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub links: Vec<CopiedLink>,
    pub way: Way,
}

/// What the monitor needs to know of the rest of the app, and where its offers go.
pub trait Desk: Send + Sync {
    /// The extensions to offer while the setting is on; `None` while it is off.
    fn watching(&self) -> Option<Vec<String>>;
    /// Whether the main window has the focus.
    fn is_focused(&self) -> bool;
    /// Whether the person is looking at the main window: shown, and focused.
    fn is_attended(&self) -> bool;
    /// Whether a job already has this link as its input.
    fn is_job(&self, url: &str) -> bool;
    fn offer(&self, offer: Offer);
    /// The clipboard can't be read; said once until a look works again.
    fn failed(&self, cause: &str);
}

pub struct Monitor {
    board: Arc<dyn Board>,
    clock: Arc<dyn ClockPort>,
    ledger: Ledger,
    /// The change count of the last look; `None` until the first look after the setting went on.
    last: Option<u64>,
    has_failed: bool,
}

impl Monitor {
    pub fn new(board: Arc<dyn Board>, clock: Arc<dyn ClockPort>) -> Self {
        Self {
            board,
            clock,
            ledger: Ledger::default(),
            last: None,
            has_failed: false,
        }
    }

    /// Looks every [`POLL`] for as long as the app runs.
    pub async fn run(mut self, desk: &dyn Desk) {
        loop {
            self.clock.sleep(POLL).await;
            self.look(desk).await;
        }
    }

    /// One look.
    pub async fn look(&mut self, desk: &dyn Desk) {
        let watching = desk.watching();
        self.board.watch(watching.is_some());
        let Some(extensions) = watching else {
            self.last = None;
            self.ledger.clear();
            return;
        };
        self.ledger.forget_expired(self.clock.now());
        match self.observe(desk, &extensions).await {
            Ok(has_looked) => self.has_failed &= !has_looked,
            Err(cause) if !self.has_failed => {
                self.has_failed = true;
                desk.failed(&cause);
            }
            Err(_) => {}
        }
    }

    /// Whether the system let the monitor look.
    async fn observe(&mut self, desk: &dyn Desk, extensions: &[String]) -> Result<bool, String> {
        let access = self.board.access().await;
        match access.inspect_err(|_| self.last = None)? {
            Access::Allowed => {}
            Access::FocusedOnly if desk.is_focused() => {}
            // A copy made while the window was behind is offered once it is focused.
            Access::FocusedOnly => return Ok(false),
            // What was copied while the system refused is never offered.
            Access::Blocked => {
                self.last = None;
                return Ok(false);
            }
        }
        // A watcher that failed counts anew once it is started again.
        let count = self
            .board
            .change_count()
            .await
            .inspect_err(|_| self.last = None)?;
        let has_moved = self.last.is_some_and(|last| last != count);
        // Counted before the read, so a read that fails or is refused is not
        // tried again, which on macOS would ask the person again.
        self.last = Some(count);
        if !has_moved {
            return Ok(true);
        }
        let Copied::Text(text) = self.board.read().await? else {
            return Ok(true);
        };
        let links = copied_links(&text, extensions);
        drop(text);
        let fresh = self.ledger.fresh(links, self.clock.now(), |url| desk.is_job(url));
        if !fresh.is_empty() {
            let way = if desk.is_attended() {
                Way::Toast
            } else {
                Way::Notification
            };
            desk.offer(Offer { links: fresh, way });
        }
        Ok(true)
    }
}
