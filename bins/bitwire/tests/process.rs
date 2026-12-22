//! The program itself: exit statuses, and reaching a real engine.

mod support;

use std::process::Command;
use std::sync::Arc;

use bitwire::LocalEngine;
use bw_engine::{Engine, EngineConfig, NoPolicy};
use support::{Server, Unreachable, run_with};

fn bitwire() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bitwire"))
}

#[test]
fn without_an_engine_and_with_no_spawn_it_exits_3() {
    let dir = tempfile::tempdir().expect("temp dir");

    let output = bitwire()
        .args(["config", "show", "--no-spawn", "--data-dir"])
        .arg(dir.path().join("data"))
        .output()
        .expect("run bitwire");

    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "error: Bitwire engine isn't running.\nhint: run 'bitwire engine start'.\n"
    );
}

#[tokio::test]
async fn an_unreachable_engine_exits_3_and_a_bad_key_exits_2_without_asking_it() {
    let show = run_with(&["config", "show"], |_| Unreachable).await;
    let unknown = run_with(&["config", "get", "connections.per_jobs"], |_| Unreachable).await;

    assert_eq!(show.code, 3);
    assert_eq!(unknown.code, 2);
    assert_eq!(
        unknown.err,
        "error: unknown setting 'connections.per_jobs'\nhint: run 'bitwire config show' to list the settings.\n"
    );
}

#[tokio::test]
async fn a_command_line_that_is_not_one_is_a_usage_error_and_help_succeeds() {
    let server = Server::start(bw_app::Layers::default()).await;

    let missing = server.bitwire(&["config", "set", "connections.per_job"]).await;
    let help = server.bitwire(&["config", "reset", "--help"]).await;

    assert_eq!((missing.code, missing.out.as_str()), (2, ""));
    assert!(missing.err.starts_with("error:"), "{}", missing.err);
    assert_eq!(help.code, 0);
    assert!(help.out.contains("except the category lists"), "{}", help.out);
    assert!(help.out.contains("Examples:"), "{}", help.out);
}

#[tokio::test]
async fn it_reaches_a_running_engine_by_its_data_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let config = EngineConfig::for_data_dir(data.clone()).with_policy(Arc::new(NoPolicy));
    let engine = Engine::start(config).await.expect("engine starts");
    let data = data.to_str().expect("UTF-8").to_owned();

    let set = run_with(
        &["config", "set", "retry.cap", "20m", "--data-dir", &data],
        LocalEngine::new,
    )
    .await;
    let get = run_with(
        &["config", "get", "retry.cap", "--data-dir", &data, "--no-spawn"],
        LocalEngine::new,
    )
    .await;

    assert_eq!((set.code, set.out.as_str()), (0, "20m\n"), "{}", set.err);
    assert_eq!(get.out, "20m\n");
    engine.shutdown().await;
}
