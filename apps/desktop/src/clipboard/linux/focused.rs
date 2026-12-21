//! The clipboard of a Wayland compositor without data-control (GNOME), which
//! shows the clipboard to the focused window only: GTK's own clipboard, on
//! the main thread, which tells of each new owner while Bitwire is focused.

use std::sync::Arc;

use gtk::gdk::{Atom, SELECTION_CLIPBOARD};
use gtk::{Clipboard, SelectionData};
use tauri::AppHandle;
use tokio::sync::oneshot;

use crate::clipboard::changes::Changes;
use crate::clipboard::guard::{self, Copied, Skip};

pub struct Watch {
    app: AppHandle,
    changes: Arc<Changes<()>>,
}

impl Watch {
    pub fn start(app: &AppHandle) -> Result<Self, String> {
        let changes = Arc::new(Changes::default());
        let counter = Arc::clone(&changes);
        app.run_on_main_thread(move || {
            Clipboard::get(&SELECTION_CLIPBOARD).connect_owner_change(move |_, _| counter.moved());
        })
        .map_err(|error| format!("The clipboard can't be watched: {error}."))?;
        Ok(Self {
            app: app.clone(),
            changes,
        })
    }

    pub fn changes(&self) -> &Changes<()> {
        &self.changes
    }

    /// Asks GTK for the formats and then the text, on the main thread.
    pub async fn read(&self) -> Result<Copied, String> {
        let (sender, answer) = oneshot::channel();
        self.app
            .run_on_main_thread(move || {
                let clipboard = Clipboard::get(&SELECTION_CLIPBOARD);
                clipboard.request_contents(&Atom::intern("TARGETS"), move |clipboard, targets| {
                    after_targets(clipboard, targets, sender);
                });
            })
            .map_err(|error| format!("The clipboard can't be read: {error}."))?;
        answer
            .await
            .map_err(|_| "The clipboard never answered.".to_owned())
    }
}

fn after_targets(clipboard: &Clipboard, targets: &SelectionData, sender: oneshot::Sender<Copied>) {
    let names: Vec<String> = targets
        .targets()
        .unwrap_or_default()
        .into_iter()
        .map(|atom| atom.name().to_string())
        .collect();
    if guard::is_private(names.iter().map(String::as_str)) {
        drop(sender.send(Copied::Skipped(Skip::Private)));
        return;
    }
    if !names.iter().any(|name| name == "UTF8_STRING") {
        drop(sender.send(Copied::Skipped(Skip::NoText)));
        return;
    }
    clipboard.request_contents(&Atom::intern("UTF8_STRING"), move |_, text| {
        drop(sender.send(admit(text)));
    });
}

/// The length is known before the text is copied out of GTK.
fn admit(text: &SelectionData) -> Copied {
    let length = usize::try_from(text.length()).unwrap_or(0);
    if length > guard::MAX_BYTES {
        return Copied::Skipped(Skip::TooLong);
    }
    guard::admit_utf8(text.data())
}
