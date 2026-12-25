//! The CLI's crash-report switch (FEATURES F-7.3, A-125): until the next
//! slice's marker, the CLI learns `telemetry.crash_reports` only from the
//! settings a `bitwire config` run hears from the engine.

use bitwire::LocalEngine;
use bw_crash::Switch;

use crate::support::{Ran, Running, Setup, run_with};

const KEY: &str = "telemetry.crash_reports";

/// `bitwire` with `args` against `server`, its hook's switch `switch`.
async fn following(server: &Running, args: &[&str], switch: &Switch) -> Ran {
    let data = server.data_dir();
    let data = data.to_str().expect("UTF-8");
    let args: Vec<&str> = args
        .iter()
        .copied()
        .chain(["--no-spawn", "--data-dir", data])
        .collect();
    let switch = switch.clone();
    run_with(&args, move |global| LocalEngine::new(global).following(switch)).await
}

#[tokio::test]
async fn a_config_set_that_turns_them_on_turns_the_hook_on() {
    let server = Running::start(Setup::default()).await;
    let switch = Switch::default();

    let ran = following(&server, &["config", "set", KEY, "true"], &switch).await;

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(switch.is_on());
}

#[tokio::test]
async fn a_config_run_follows_the_setting_it_hears() {
    let server = Running::start(Setup::default()).await;
    server.bitwire(&["config", "set", KEY, "true"]).await;
    let heard_on = Switch::default();

    let ran = following(&server, &["config", "get", "retry.cap"], &heard_on).await;

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(heard_on.is_on(), "the settings `config get` read");
    let ran = following(&server, &["config", "set", KEY, "false"], &heard_on).await;
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!heard_on.is_on(), "the settings `config set` answered with");
}

/// The hook writes only once this run checked the data folder itself
/// (#489): not while others can write in it, and again once the engine is
/// reached.
#[cfg(unix)]
#[tokio::test]
async fn the_hook_holds_its_folder_only_once_the_data_folder_passes_its_own_check() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let server = Running::start(Setup::default()).await;
    let data = server.data_dir();
    let set_mode = |mode| fs::set_permissions(&data, fs::Permissions::from_mode(mode)).expect("mode");
    let path = data.to_str().expect("UTF-8").to_owned();
    let args = ["config", "get", "retry.cap", "--no-spawn", "--data-dir", &path];

    let ran = run_with(&args, |global| {
        set_mode(0o777);
        let engine = LocalEngine::new(global).keeping_crash_reports();
        assert!(!data.join("crashes").exists(), "made before the check passed");
        set_mode(0o700);
        engine
    })
    .await;

    assert_eq!(ran.code, 0, "{ran:?}");
    let lock = format!("run-{}-", std::process::id());
    let names = fs::read_dir(data.join("crashes")).expect("the reports' folder");
    let held = names.filter_map(Result::ok).filter(|entry| {
        let name = entry.file_name();
        name.to_str().is_some_and(|name| name.starts_with(&lock))
    });
    assert_eq!(held.count(), 1, "the run's lock");
}
