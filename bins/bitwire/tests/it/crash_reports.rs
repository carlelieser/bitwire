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
