//! The X11 clipboard: the XFixes extension tells of each new owner of the
//! `CLIPBOARD` selection, with no content. A read asks the owner for its
//! formats first and for its text only when none marks it private, and takes
//! no more of the text than the monitor allows.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bw_core::ports::ClockPort;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, GetPropertyReply, Window,
    WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::{CURRENT_TIME, NONE};

use crate::clipboard::changes::Changes;
use crate::clipboard::guard::{self, Copied, Skip};
use crate::clipboard::selection::Asked;

/// How long the app that owns the selection has to answer, in steps on the clock.
const STEP: Duration = Duration::from_millis(10);
const STEPS: u32 = 100;
/// A property is read in 32-bit units: one more than the limit shows a longer text.
const LIMIT_UNITS: u32 = (guard::MAX_BYTES / 4 + 1) as u32;

/// Follows the owner on a thread of its own until dropped.
pub struct Watch {
    changes: Arc<Changes<()>>,
    is_stopped: Arc<AtomicBool>,
    watcher: Window,
    reader: Reader,
}

struct Reader {
    connection: RustConnection,
    window: Window,
    atoms: Atoms,
}

struct Atoms {
    clipboard: u32,
    targets: u32,
    utf8: u32,
    incr: u32,
    property: u32,
    private: u32,
}

fn failed(error: impl std::fmt::Display) -> String {
    format!("The clipboard can't be watched: {error}.")
}

impl Watch {
    pub fn start() -> Result<Self, String> {
        let (connection, screen) = x11rb::connect(None).map_err(failed)?;
        let watcher = window(&connection, screen)?;
        connection
            .xfixes_query_version(5, 0)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        let clipboard = atom(&connection, "CLIPBOARD")?;
        let mask = SelectionEventMask::SET_SELECTION_OWNER
            | SelectionEventMask::SELECTION_WINDOW_DESTROY
            | SelectionEventMask::SELECTION_CLIENT_CLOSE;
        connection
            .xfixes_select_selection_input(watcher, clipboard, mask)
            .map_err(failed)?;
        connection.flush().map_err(failed)?;
        let reader = Reader::open()?;
        let changes = Arc::new(Changes::default());
        let is_stopped = Arc::new(AtomicBool::new(false));
        let (follower, stop) = (Arc::clone(&changes), Arc::clone(&is_stopped));
        std::thread::Builder::new()
            .name("bitwire-clipboard".to_owned())
            .spawn(move || follow(&connection, &follower, &stop))
            .map_err(failed)?;
        Ok(Self {
            changes,
            is_stopped,
            watcher,
            reader,
        })
    }

    pub fn changes(&self) -> &Changes<()> {
        &self.changes
    }

    pub async fn read(&self, clock: &dyn ClockPort) -> Result<Copied, String> {
        self.reader.read(clock).await
    }
}

/// Wakes the thread so it sees that it is to stop.
impl Drop for Watch {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
        let wake = ClientMessageEvent::new(32, self.watcher, AtomEnum::NONE, [0u32; 5]);
        let sent = self
            .reader
            .connection
            .send_event(false, self.watcher, EventMask::NO_EVENT, wake);
        drop(sent.map(|_| self.reader.connection.flush()));
    }
}

fn follow(connection: &RustConnection, changes: &Changes<()>, is_stopped: &AtomicBool) {
    while !is_stopped.load(Ordering::Relaxed) {
        match connection.wait_for_event() {
            Ok(Event::XfixesSelectionNotify(_)) => changes.moved(),
            Ok(_) => {}
            Err(error) => return changes.fail(failed(error)),
        }
    }
}

fn window(connection: &RustConnection, screen: usize) -> Result<Window, String> {
    let root = connection.setup().roots[screen].root;
    let window = connection.generate_id().map_err(failed)?;
    let class = WindowClass::INPUT_ONLY;
    let aux = CreateWindowAux::new();
    connection
        .create_window(0, window, root, 0, 0, 1, 1, 0, class, 0, &aux)
        .map_err(failed)?;
    Ok(window)
}

fn atom(connection: &RustConnection, name: &str) -> Result<u32, String> {
    let reply = connection
        .intern_atom(false, name.as_bytes())
        .map_err(failed)?
        .reply();
    Ok(reply.map_err(failed)?.atom)
}

impl Reader {
    fn open() -> Result<Self, String> {
        let (connection, screen) = x11rb::connect(None).map_err(failed)?;
        let window = window(&connection, screen)?;
        let atoms = Atoms {
            clipboard: atom(&connection, "CLIPBOARD")?,
            targets: atom(&connection, "TARGETS")?,
            utf8: atom(&connection, "UTF8_STRING")?,
            incr: atom(&connection, "INCR")?,
            property: atom(&connection, "BITWIRE_CLIPBOARD")?,
            private: atom(&connection, "x-kde-passwordManagerHint")?,
        };
        Ok(Self {
            connection,
            window,
            atoms,
        })
    }

    async fn read(&self, clock: &dyn ClockPort) -> Result<Copied, String> {
        let Some(targets) = self.convert(self.atoms.targets, clock).await? else {
            return Ok(Copied::Skipped(Skip::NoText));
        };
        let listed: Vec<u32> = targets.value32().map(Iterator::collect).unwrap_or_default();
        if listed.contains(&self.atoms.private) {
            return Ok(Copied::Skipped(Skip::Private));
        }
        if !listed.contains(&self.atoms.utf8) {
            return Ok(Copied::Skipped(Skip::NoText));
        }
        let Some(text) = self.convert(self.atoms.utf8, clock).await? else {
            return Ok(Copied::Skipped(Skip::NoText));
        };
        // A text sent in parts is longer than the limit.
        if text.type_ == self.atoms.incr || text.bytes_after > 0 {
            return Ok(Copied::Skipped(Skip::TooLong));
        }
        Ok(guard::admit_utf8(text.value))
    }

    /// Asks the owner for the selection as `target`; `None` when it has none.
    /// What is still queued from earlier requests is dropped first.
    async fn convert(&self, target: u32, clock: &dyn ClockPort) -> Result<Option<GetPropertyReply>, String> {
        while self.connection.poll_for_event().map_err(failed)?.is_some() {}
        let atoms = &self.atoms;
        let sent = self.connection.convert_selection(
            self.window,
            atoms.clipboard,
            target,
            atoms.property,
            CURRENT_TIME,
        );
        sent.map_err(failed)?;
        self.connection.flush().map_err(failed)?;
        let asked = Asked {
            requestor: self.window,
            target,
        };
        for _ in 0..STEPS {
            if let Some(property) = self.answer(asked)? {
                return self.take(property);
            }
            clock.sleep(STEP).await;
        }
        Err("The app that copied didn't hand over the clipboard.".to_owned())
    }

    /// The property the owner's answer names, once it came; `NONE` when it refused.
    fn answer(&self, asked: Asked) -> Result<Option<u32>, String> {
        while let Some(event) = self.connection.poll_for_event().map_err(failed)? {
            if let Event::SelectionNotify(notify) = event
                && asked.is_answered_by(notify.requestor, notify.target)
            {
                return Ok(Some(notify.property));
            }
        }
        Ok(None)
    }

    fn take(&self, property: u32) -> Result<Option<GetPropertyReply>, String> {
        if property == NONE {
            return Ok(None);
        }
        let asked = self
            .connection
            .get_property(true, self.window, property, AtomEnum::ANY, 0, LIMIT_UNITS);
        Ok(Some(asked.map_err(failed)?.reply().map_err(failed)?))
    }
}
