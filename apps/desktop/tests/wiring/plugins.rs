//! Choosing an item of the tray's **Plugins** submenu tells the main window
//! which action, by its token; nothing else does.

use std::sync::Arc;
use std::sync::mpsc;

use bitwire_desktop::tray::choose;
use tauri::Listener;

use crate::support::{FakeDesk, app};

#[tokio::test]
async fn choosing_an_item_hands_its_token_to_the_main_window() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    let (sender, told) = mpsc::channel();
    app.listen_any("plugin-action", move |event| {
        drop(sender.send(event.payload().to_owned()));
    });

    choose(app.handle(), "plugin:gh/open-releases")
        .await
        .expect("chosen");

    assert_eq!(told.try_recv().as_deref(), Ok("\"gh/open-releases\""));
}

#[tokio::test]
async fn an_id_that_is_no_token_tells_nothing() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    let (sender, told) = mpsc::channel();
    app.listen_any("plugin-action", move |event| {
        drop(sender.send(event.payload().to_owned()));
    });

    choose(app.handle(), "plugin:two words").await.expect("ignored");
    choose(app.handle(), "plugin:").await.expect("ignored");

    assert!(told.try_recv().is_err());
}
