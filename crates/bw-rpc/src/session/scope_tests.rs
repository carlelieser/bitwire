//! Which scopes may call `job.previewNames`, counts, duplicate checks and
//! the plugin methods, and which may name a folder on another machine.
//! These set each scope on the session directly; the integration tests
//! (`capture_scope.rs`) reach scopes through `api.hello`.

use std::sync::Arc;

use bw_app::{Engine, Layers, Ports, Settings};
use bw_core::api::{Id, Request, Response, Scope};
use bw_core::ports::{DriveKind, DrivesPort};
use bw_testkit::fakes::{
    FakeDrives, FakeNetEnv, FnvVerifier, MemoryCredentials, MemoryState, MemoryStorage, PausedClock,
    RecordingSink,
};
use serde_json::json;
use tokio::sync::{mpsc, watch};

use super::Session;
use crate::ServerConfig;

/// A session granted `scope`, and what it sends apart from its replies.
async fn session(scope: Scope) -> (Session, mpsc::Receiver<Vec<u8>>) {
    session_on(scope, Arc::new(FakeDrives::default())).await
}

/// A session granted `scope` on an engine whose drives are `drives`.
async fn session_on(scope: Scope, drives: Arc<dyn DrivesPort>) -> (Session, mpsc::Receiver<Vec<u8>>) {
    let ports = Ports {
        plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
        state: Arc::new(MemoryState::default()),
        storage: Arc::new(MemoryStorage::default()),
        protocols: Vec::new(),
        clock: Arc::new(PausedClock::default()),
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
        verifiers: vec![Arc::new(FnvVerifier::default())],
        credentials: Arc::new(MemoryCredentials::default()),
        random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        drives,
        instance: bw_testkit::fakes::TEST_INSTANCE,
    };
    let folder = std::env::temp_dir().join("bitwire-rpc-scopes");
    let engine = Engine::start(ports, Settings::new(folder), Layers::default())
        .await
        .expect("engine starts");
    let (events, _) = tokio::sync::broadcast::channel(1);
    let config = ServerConfig {
        token: "token".into(),
        capture_token: "capture-token".into(),
        engine_version: "9.9.9".into(),
        schema_version: 1,
        engine,
        events: Arc::new(move || events.subscribe()),
        shutdown: watch::Sender::new(false),
        bounds: crate::Bounds::default(),
    };
    let (outbound, sent) = mpsc::channel(1);
    let mut session = Session::new(Arc::new(config), outbound);
    session.scope = Some(scope);
    (session, sent)
}

#[tokio::test(start_paused = true)]
async fn a_preview_of_names_needs_admin_as_it_tells_which_files_exist() {
    let params = json!({ "inputs": [{ "input": "https://example.com/a.bin", "name": "a.bin" }] });
    let request = Request::new(Id::Number(1), "job.previewNames", params);
    let message = serde_json::to_vec(&request).expect("request");

    for scope in [Scope::Read, Scope::Control, Scope::Capture] {
        let response = session(scope).await.0.handle(&message).await.expect("a reply");

        let error = response.error.expect("refused");
        assert_eq!(error.code, 1002, "under {scope:?}");
        assert_eq!(error.data, json!({ "kind": "forbidden" }), "under {scope:?}");
    }
    let (mut admin, mut sent) = session(Scope::Admin).await;
    assert!(
        admin.handle(&message).await.is_none(),
        "answered apart, not in turn"
    );
    let reply = sent.recv().await.expect("a reply");
    let admitted: Response = serde_json::from_slice(&reply).expect("a response");
    let refusal = admitted.error.map(|error| error.code);
    assert_ne!(refusal, Some(1002), "admin was refused the method");
}

#[tokio::test(start_paused = true)]
async fn counts_and_duplicate_checks_are_read_methods_a_capture_connection_cannot_call() {
    let counts = Request::new(Id::Number(1), "job.counts", json!({}));
    let check = Request::new(
        Id::Number(2),
        "job.checkDuplicates",
        json!({ "inputs": ["https://example.com/a.bin"] }),
    );

    for request in [counts, check] {
        let message = serde_json::to_vec(&request).expect("request");
        for scope in [Scope::Read, Scope::Control, Scope::Admin] {
            let response = session(scope).await.0.handle(&message).await.expect("a reply");
            let refusal = response.error.map(|error| error.code);
            assert_ne!(refusal, Some(1002), "{} under {scope:?}", request.method);
        }
        let response = session(Scope::Capture)
            .await
            .0
            .handle(&message)
            .await
            .expect("a reply");
        assert_eq!(
            response.error.map(|error| error.code),
            Some(1002),
            "{}",
            request.method
        );
    }
}

/// The plugin list and logs are read methods (ARCHITECTURE §9): the
/// engine cleans every string a plugin chose in them, and neither holds a
/// secret. Every other `plugin.*` method changes what runs, so needs admin.
#[tokio::test(start_paused = true)]
async fn the_plugin_list_and_logs_are_read_methods_and_the_rest_need_admin() {
    let reads = ["plugin.list", "plugin.logs"];
    let plugin_methods = crate::catalog::all().filter(|method| method.name.starts_with("plugin."));
    for method in plugin_methods {
        let params = json!({ "id": "dev.example.a" });
        let request = Request::new(Id::Number(1), method.name, params);
        let message = serde_json::to_vec(&request).expect("request");
        let is_read = reads.contains(&method.name);
        for scope in [Scope::Read, Scope::Control, Scope::Capture] {
            let response = session(scope).await.0.handle(&message).await;
            let refusal = response
                .and_then(|response| response.error)
                .map(|error| error.code);
            let is_admitted = is_read && scope != Scope::Capture;
            assert_eq!(
                refusal == Some(1002),
                !is_admitted,
                "{} under {scope:?}",
                method.name
            );
        }
    }
}

/// The refusal of a folder on another machine at `path`.
fn network_folder_at(path: &str) -> serde_json::Value {
    json!({ "kind": "unsupported_locator", "path": path, "rule": { "name": "networkPath" } })
}

/// A browser's `job.add` names no folder of its own, so one on another
/// machine is refused, in every form, before anything opens it (#511).
#[tokio::test(start_paused = true)]
async fn a_capture_connection_cannot_add_into_a_folder_on_another_machine() {
    let drives = Arc::new(FakeDrives::default().with('Z', DriveKind::Remote));
    let (mut capture, _) = session_on(Scope::Capture, drives).await;
    let folders = [
        r"\\server\share\Downloads",
        "//server/share/Downloads",
        r"Z:\Downloads",
    ];

    for folder in folders {
        let params = json!({ "inputs": ["https://example.com/a.bin"], "options": { "directory": folder } });
        let request = Request::new(Id::Number(1), "job.add", params);
        let message = serde_json::to_vec(&request).expect("request");
        let response = capture.handle(&message).await.expect("a reply");

        let data = response.error.map(|error| error.data);
        assert_eq!(data, Some(network_folder_at("options.directory")), "{folder}");
    }
}

/// Only an admin connection, the app's own window or the CLI, may choose a
/// folder on another machine; a narrower one is refused it (#511).
#[tokio::test(start_paused = true)]
async fn a_control_connection_cannot_point_a_queue_at_a_folder_on_another_machine() {
    let (mut control, _) = session(Scope::Control).await;
    let params = json!({ "name": "NAS", "maxActive": 1, "directory": "//nas/share/Downloads" });
    let request = Request::new(Id::Number(1), "queue.create", params);
    let message = serde_json::to_vec(&request).expect("request");

    let response = control.handle(&message).await.expect("a reply");

    let data = response.error.map(|error| error.data);
    assert_eq!(data, Some(network_folder_at("directory")));
}

#[tokio::test(start_paused = true)]
async fn diagnostics_need_admin() {
    let request = Request::new(Id::Number(1), "engine.diagnostics", json!({}));
    let message = serde_json::to_vec(&request).expect("request");

    for scope in [Scope::Read, Scope::Control, Scope::Capture] {
        let response = session(scope).await.0.handle(&message).await.expect("a reply");

        assert_eq!(
            response.error.map(|error| error.code),
            Some(1002),
            "under {scope:?}"
        );
    }
    let response = session(Scope::Admin)
        .await
        .0
        .handle(&message)
        .await
        .expect("a reply");
    assert!(response.error.is_none(), "{:?}", response.error);
    let report = response.result.expect("a report");
    assert_eq!(report["engine"]["version"], "9.9.9");
}
