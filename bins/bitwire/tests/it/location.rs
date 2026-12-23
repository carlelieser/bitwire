//! Where the CLI looks for the engine: as `bitwired` and the desktop app do.

mod support;

use std::process::Command;

use support::{Running, Setup};

#[tokio::test]
async fn an_engine_listening_where_this_process_would_not_look_is_found_by_its_record() {
    let server = Running::start(Setup {
        is_listening_elsewhere: true,
        ..Setup::default()
    })
    .await;

    let ran = server.bitwire(&["config", "get", "connections.per_job"]).await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "8\n", ""));
    server.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_data_folder_variable_moves_where_the_cli_looks() {
    let server = Running::start(Setup::default()).await;
    let mut bitwire = Command::new(env!("CARGO_BIN_EXE_bitwire"));
    bitwire
        .args(["config", "get", "connections.per_job", "--no-spawn"])
        .env("BITWIRE_DATA_DIR", server.data_dir());

    let output = tokio::task::spawn_blocking(move || bitwire.output())
        .await
        .expect("join")
        .expect("run bitwire");

    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "8\n");
    server.stop().await;
}
