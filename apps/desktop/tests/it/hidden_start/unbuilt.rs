//! A tray icon that can't be built ends no start and means no tray (#728).

use std::io;
use std::time::Duration;

use bitwire_desktop::{SHOWING_PATIENCE, shows_tray};

use super::{block_on, hidden, normal};
use crate::activation::fakes::{Told, presented};

fn unbuilt() -> tauri::Result<()> {
    Err(io::Error::from(io::ErrorKind::NotFound).into())
}

#[test]
fn a_tray_icon_that_cant_be_built_ends_no_start_and_the_window_shows() {
    let started = normal();

    let setup = started.set_up_after_tray(unbuilt(), &[(0, true)]);

    assert!(setup.is_ok(), "the setup failed: {setup:?}");
    assert_eq!(started.run_out(), [SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
}

#[test]
fn a_tray_icon_that_cant_be_built_means_no_tray_for_the_close_and_settings() {
    let started = normal();

    let setup = started.set_up_after_tray(unbuilt(), &[(0, true)]);

    assert!(setup.is_ok(), "the setup failed: {setup:?}");
    assert!(!block_on(shows_tray(started.app.handle())));
}

#[test]
fn a_hidden_start_whose_tray_icon_cant_be_built_shows_the_window_at_10_s() {
    let started = hidden();

    let setup = started.set_up_after_tray(unbuilt(), &[(0, true)]);

    assert!(setup.is_ok(), "the setup failed: {setup:?}");
    assert_eq!(started.run_out(), [SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert!(started.dock_is_shown());
}

#[test]
fn a_hidden_start_whose_tray_icon_is_built_follows_the_desktops_host() {
    let started = hidden();

    let setup = started.set_up_after_tray(Ok(()), &[(0, true)]);

    assert!(setup.is_ok(), "the setup failed: {setup:?}");
    assert_eq!(started.run_out(), Vec::<Duration>::new());
    assert_eq!(started.activator.told(), Vec::<Told>::new());
    assert!(started.first().is_hidden_pending());
}
