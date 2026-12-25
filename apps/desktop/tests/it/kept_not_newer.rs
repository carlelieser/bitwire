//! A kept update no newer than the running app, which may have been
//! installed another way, isn't damaged, only not needed: it is deleted
//! without a word, at the start and at Restart to update, a Ready status
//! becomes Idle so Check now shows, and Failed stays (P-154, #626). "The
//! downloaded update was damaged" stays for one that fails its check.

use std::path::Path;

use bitwire_desktop::link::Folders;
use bitwire_desktop::session::Connection;
use bitwire_desktop::update::release::{NotRestored, Package};
use bitwire_desktop::update::{self, KeptPackage, Status, Updates};
use bw_private::CheckedFolder;
use tauri::test::MockRuntime;
use tauri::{App, Manager};

use crate::support::UpdateServer;
use crate::update::{app, app_at, downloaded, signed};

const DAMAGED: &str = "The downloaded update was damaged. Check again.";

/// The server, after an app of 1.0.0 kept its 1.1.0 in `data`.
async fn kept_in(data: &Path) -> UpdateServer {
    let server = UpdateServer::start().await;
    server.publish("stable", &signed("1.1.0"));
    let earlier = app(server.config());
    let package = downloaded(&earlier).await.expect("download");
    package.save(data).expect("save");
    server
}

/// The app at `version`, with its engine's data in `data`, showing Ready.
fn running_at(version: &str, server: &UpdateServer, data: &Path) -> App<MockRuntime> {
    let app = app_at(version, server.config());
    app.manage(Updates::default());
    app.manage(Connection::new(Some(Folders::in_data(data.to_owned()))));
    update::set(app.handle(), ready());
    app
}

fn ready() -> Status {
    Status::Ready {
        version: "1.1.0".to_owned(),
    }
}

fn status(app: &App<MockRuntime>) -> Status {
    update::update_status(app.state::<Updates>())
}

fn is_kept(data: &Path) -> bool {
    data.join("updates").exists()
}

/// T5: told apart from one that fails its check.
#[tokio::test]
async fn a_kept_update_no_newer_than_the_app_is_not_restored_as_not_newer() {
    let data = tempfile::tempdir().expect("data folder");
    let server = kept_in(data.path()).await;
    let app = running_at("1.1.0", &server, data.path());
    let kept = CheckedFolder::open(data.path()).expect("a checked data folder");

    let restored = Package::restore(app.handle(), &kept);

    assert_eq!(restored.err(), Some(NotRestored::NotNewer));
}

/// T5: Restart to update.
#[tokio::test]
async fn restart_to_update_deletes_a_kept_update_no_newer_than_the_app_without_a_word() {
    let data = tempfile::tempdir().expect("data folder");
    let server = kept_in(data.path()).await;
    let app = running_at("1.1.0", &server, data.path());

    let pressed = update::install(app.handle(), &KeptPackage).await;

    assert_eq!(pressed, Ok(()));
    assert_eq!(status(&app), Status::Idle);
    assert!(!is_kept(data.path()), "the kept update is left");
}

/// T5: Idle never overwrites Failed.
#[tokio::test]
async fn a_kept_update_no_newer_than_the_app_keeps_failed() {
    let data = tempfile::tempdir().expect("data folder");
    let server = kept_in(data.path()).await;
    let app = running_at("1.1.0", &server, data.path());
    let failed = Status::Failed {
        cause: "Bitwire can't reach the update server. Try again later.".to_owned(),
    };
    update::set(app.handle(), failed.clone());

    let pressed = update::install(app.handle(), &KeptPackage).await;

    assert_eq!(pressed, Ok(()));
    assert_eq!(status(&app), failed);
}

/// T5: the start, before the engine opens.
#[tokio::test]
async fn the_start_deletes_a_kept_update_no_newer_than_the_app_without_a_word() {
    let data = tempfile::tempdir().expect("data folder");
    let server = kept_in(data.path()).await;
    let app = running_at("1.2.0", &server, data.path());

    let installed = update::install_kept(app.handle(), data.path(), &KeptPackage).await;

    assert_eq!(installed, Ok(()));
    assert_eq!(status(&app), Status::Idle);
    assert!(!is_kept(data.path()), "the kept update is left");
}

/// T6: a newer one whose package changed on disk still fails its check.
#[tokio::test]
async fn a_newer_kept_update_that_fails_its_check_still_says_damaged() {
    let data = tempfile::tempdir().expect("data folder");
    let server = kept_in(data.path()).await;
    std::fs::write(data.path().join("updates/package"), b"something else").expect("tamper");
    let app = running_at("1.0.0", &server, data.path());

    let pressed = update::install(app.handle(), &KeptPackage).await;

    assert_eq!(pressed, Err(DAMAGED.to_owned()));
    let failed = Status::Failed {
        cause: DAMAGED.to_owned(),
    };
    assert_eq!(status(&app), failed);
    assert!(!is_kept(data.path()), "the damaged update is left");
}
