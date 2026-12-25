//! The RPC `xtask bench` speaks by hand, against a real `bitwired`.

use std::path::{Path, PathBuf};

use serde_json::json;
use xtask::measure::TLS_SETTING;
use xtask::measure::binaries;
use xtask::measure::engine::Engine;
use xtask::measure::rpc::Rpc;

/// Where the machine keeps a managed policy, which the real `bitwired`
/// reads (the same files as `OsPolicy::system`).
const MANAGED_POLICY: &str = if cfg!(target_os = "macos") {
    "/Library/Managed Preferences/io.github.carlelieser.bitwire.plist"
} else {
    "/etc/bitwire/policy.toml"
};

/// Stops a test that starts the real `bitwired` on a machine with a managed
/// policy: the binary would read it, and these tests assume there is none.
fn require_unmanaged() {
    assert!(
        !Path::new(MANAGED_POLICY).exists(),
        "this machine has a managed policy at {MANAGED_POLICY}; tests that start the real \
         bitwired read it. Run them on a machine without one."
    );
}

/// `bitwired` in this build's target folder, where a workspace build puts
/// it beside the folder of this test. It fails the test, with a way to fix
/// it, if the binary is missing or older than the source.
fn bitwired() -> PathBuf {
    require_unmanaged();
    let test = std::env::current_exe().expect("this test binary");
    let profile = test
        .parent()
        .and_then(Path::parent)
        .expect("target/<profile>/deps");
    let binary = profile.join("bitwired");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the repository root");
    match binaries::check(&binary, root) {
        Ok(None) => binary,
        Ok(Some(stale)) => panic!("{stale}"),
        Err(missing) => panic!("{missing}"),
    }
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

    let error = refused.expect("hello is refused");
    assert!(error.starts_with("api.hello: error 1001: "), "{error}");
}
