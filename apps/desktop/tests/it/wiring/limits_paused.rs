//! The tray menu's checks after a click, in paused time: a native check item
//! checks itself, so the tray sets every check anew within 100 ms (P-123).

use std::sync::Arc;
use std::time::Duration;

use bitwire_desktop::tray::{Tray, choose};
use tauri::Manager;
use tokio::time::timeout;

use super::support::{FakeDesk, app};

#[tokio::test(start_paused = true)]
async fn choosing_a_limit_item_sets_every_check_right_again_at_once() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    let tray = app.state::<Tray>();

    // No engine is connected, so the limit is refused; the checks are not left.
    let _ = choose(app.handle(), "limit:7000000").await;

    assert!(
        timeout(Duration::from_millis(100), tray.next_look())
            .await
            .is_ok()
    );
}

#[tokio::test(start_paused = true)]
async fn choosing_custom_sets_every_check_right_again_at_once() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    let tray = app.state::<Tray>();

    choose(app.handle(), "limit-custom").await.expect("chosen");

    assert!(
        timeout(Duration::from_millis(100), tray.next_look())
            .await
            .is_ok()
    );
}
