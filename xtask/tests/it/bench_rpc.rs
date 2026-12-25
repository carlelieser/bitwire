//! The RPC `xtask bench` speaks by hand, against a real `bitwired`.

use std::path::{Path, PathBuf};

use serde_json::json;
use xtask::measure::TLS_SETTING;
use xtask::measure::engine::Engine;
use xtask::measure::rpc::Rpc;

/// `bitwired` in this build's target folder, where a workspace build puts
/// it beside the folder of this test.
fn bitwired() -> PathBuf {
    let test = std::env::current_exe().expect("this test binary");
    let profile = test
        .parent()
        .and_then(Path::parent)
        .expect("target/<profile>/deps");
    let binary = profile.join("bitwired");
    assert!(
        binary.exists(),
        "{} is not built; build it first: cargo build -p bitwired",
        binary.display()
    );
    binary
}

#[test]
fn hello_add_and_get_reach_a_running_engine() {
    let folder = tempfile::tempdir().expect("temp dir");
    let engine = Engine::start(&bitwired(), folder.path(), &[TLS_SETTING]).expect("start bitwired");
    let mut rpc = Rpc::connect(&engine.socket, &engine.token).expect("api.hello");

    let entry = json!({ "input": "https://127.0.0.1:9/file.bin" });
    let id = rpc
        .add(entry, json!({ "start": "paused", "maxConnections": 16 }))
        .expect("job.add");
    let job = rpc.job(&id).expect("job.get");

    assert_eq!(job.state, "paused");
    assert_eq!(job.completed_bytes, 0);
}

#[test]
fn a_wrong_token_is_refused_at_hello() {
    let folder = tempfile::tempdir().expect("temp dir");
    let engine = Engine::start(&bitwired(), folder.path(), &[]).expect("start bitwired");

    let refused = Rpc::connect(&engine.socket, "not-the-token").err();

    assert!(refused.is_some_and(|error| error.starts_with("api.hello")));
}
