//! The Wayland clipboard through `ext-data-control-v1` or `wlr-data-control`.
//! The compositor sends each selection with its formats and no content.

use std::sync::Arc;

use os_pipe::PipeReader;
use wl_clipboard_rs::paste::{ClipboardType, Error, Seat};
use wl_clipboard_rs::watch::{CancelHandle, ClipboardEvent, ClipboardType as Watched, Watcher};

use crate::clipboard::changes::{Changes, Pending, pending_of};
use crate::clipboard::guard::Skip;

pub enum Started {
    Watching(Watch),
    /// Only a focused window sees the clipboard.
    NoDataControl,
    Failed(String),
}

pub struct Watch {
    changes: Arc<Changes<PipeReader>>,
    cancel: CancelHandle,
}

impl Watch {
    pub fn start() -> Started {
        let watcher = match Watcher::new(Watched::Regular, Seat::Unspecified) {
            Ok(watcher) => watcher,
            Err(Error::MissingProtocol { .. }) => return Started::NoDataControl,
            Err(error) => return Started::Failed(failed(&error)),
        };
        let changes = Arc::new(Changes::default());
        let cancel = watcher.cancel_handle();
        let follower = Arc::clone(&changes);
        let spawned = std::thread::Builder::new()
            .name("bitwire-clipboard".to_owned())
            .spawn(move || follow(watcher, &follower));
        match spawned {
            Ok(_) => Started::Watching(Self { changes, cancel }),
            Err(error) => Started::Failed(format!("The clipboard can't be watched: {error}.")),
        }
    }

    pub fn changes(&self) -> &Changes<PipeReader> {
        &self.changes
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

fn failed(error: &Error) -> String {
    format!("The clipboard can't be watched: {error}.")
}

/// The first event is the selection from before the monitor went on: neither
/// counted nor asked for.
fn follow(mut watcher: Watcher, changes: &Changes<PipeReader>) {
    match watcher.next_event() {
        Ok(Some(_)) => {}
        Ok(None) => return,
        Err(error) => return changes.fail(failed(&error)),
    }
    loop {
        let pending = match watcher.next_event() {
            Ok(Some(ClipboardEvent::Changed {
                clipboard: ClipboardType::Regular,
                mime_types,
                mut offer,
            })) => pending_of(&mime_types, |mime| offer.receive(mime).ok()),
            Ok(Some(ClipboardEvent::Changed { .. })) => continue,
            Ok(Some(ClipboardEvent::Cleared { .. })) => Pending::Skipped(Skip::NoText),
            Ok(None) => return,
            Err(error) => return changes.fail(failed(&error)),
        };
        changes.record(pending);
    }
}
