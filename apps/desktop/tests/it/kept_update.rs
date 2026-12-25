//! The update kept for the next start is read and removed only through the
//! data folder the shell checked itself (A-160 S-1): no link is followed,
//! no pipe or device is read, and in a folder that fails the check nothing
//! is read or removed (K1–K3).

use std::path::Path;

use bitwire_desktop::update::{
    self,
    release::{self, Package},
};
use bw_private::CheckedFolder;
use tauri::App;
use tauri::test::MockRuntime;

use crate::support::UpdateServer;
use crate::update::{app, downloaded, signed};

/// An app, and a good package it kept in `data`.
async fn kept_in(data: &Path) -> (UpdateServer, App<MockRuntime>) {
    let server = UpdateServer::start().await;
    server.publish("stable", &signed("1.1.0"));
    let app = app(server.config());
    downloaded(&app)
        .await
        .expect("download")
        .save(data)
        .expect("save");
    (server, app)
}

fn checked(data: &Path) -> CheckedFolder {
    CheckedFolder::open(data).expect("a checked data folder")
}

#[tokio::test]
async fn a_good_kept_update_is_read_and_removed_through_the_checked_folder() {
    let data = tempfile::tempdir().expect("data folder");
    let (_server, app) = kept_in(data.path()).await;
    let data_folder = checked(data.path());

    let restored = Package::restore(app.handle(), &data_folder).map(|kept| kept.version().to_owned());
    let discarded = release::discard(&data_folder);

    assert_eq!(restored.ok().as_deref(), Some("1.1.0"));
    assert!(discarded.is_ok(), "{discarded:?}");
    assert!(!data.path().join("updates").exists(), "the kept update is left");
}

#[cfg(unix)]
mod planted {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    /// Followed, the link would give the good release back.
    #[tokio::test]
    async fn a_link_at_the_kept_release_is_never_followed_nor_removed_through() {
        let data = tempfile::tempdir().expect("data folder");
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let (_server, app) = kept_in(data.path()).await;
        let kept = data.path().join("updates/release.json");
        let moved = elsewhere.path().join("release.json");
        fs::rename(&kept, &moved).expect("moved away");
        symlink(&moved, &kept).expect("a link in its place");
        let data_folder = checked(data.path());

        let restored = Package::restore(app.handle(), &data_folder);
        let discarded = release::discard(&data_folder);

        assert!(restored.is_err(), "read through the link");
        assert!(discarded.is_err(), "removed what the link names");
        assert!(fs::symlink_metadata(&kept).is_ok() && moved.is_file());
    }

    /// Read, a pipe would wait for a writer that never comes.
    #[tokio::test]
    async fn a_pipe_at_the_kept_release_is_never_read() {
        let data = tempfile::tempdir().expect("data folder");
        let (_server, app) = kept_in(data.path()).await;
        let kept = data.path().join("updates/release.json");
        fs::remove_file(&kept).expect("taken away");
        let made = std::process::Command::new("mkfifo").arg(&kept).status();
        assert!(made.expect("mkfifo runs").success(), "a pipe made");

        let restored = Package::restore(app.handle(), &checked(data.path()));

        assert!(restored.is_err());
    }

    #[tokio::test]
    async fn in_a_data_folder_that_fails_the_check_nothing_is_read_or_removed() {
        let data = tempfile::tempdir().expect("data folder");
        let updates = data.path().join("updates");
        fs::create_dir(&updates).expect("a kept update");
        fs::write(updates.join("release.json"), "{}").expect("its release");
        fs::write(updates.join("package"), "bytes").expect("its package");
        fs::set_permissions(data.path(), fs::Permissions::from_mode(0o777)).expect("open it");
        let app = app(serde_json::json!({ "endpoints": [], "pubkey": "" }));

        let installed = update::install_kept(app.handle(), data.path(), &update::KeptPackage).await;

        assert_eq!(installed, Ok(()));
        assert_eq!(
            fs::read_to_string(updates.join("release.json")).expect("left"),
            "{}"
        );
        assert_eq!(
            fs::read_to_string(updates.join("package")).expect("left"),
            "bytes"
        );
    }
}
