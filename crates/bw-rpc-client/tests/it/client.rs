use std::time::Duration;

use bw_core::api::events::SubscribeParams;
use bw_core::api::job::JobState;
use bw_core::api::select::Selection;
use bw_core::api::{ErrorKind, MAX_FRAME_LEN, frame_header, frame_len};
use bw_rpc_client::{Client, ClientError, Event};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

struct Engine(DuplexStream);

impl Engine {
    async fn request(&mut self) -> Value {
        let mut header = [0; 4];
        self.0.read_exact(&mut header).await.expect("read");
        let mut body = vec![0; frame_len(header).expect("frame")];
        self.0.read_exact(&mut body).await.expect("read");
        serde_json::from_slice(&body).expect("JSON")
    }

    async fn send(&mut self, message: Value) {
        let bytes = serde_json::to_vec(&message).expect("JSON");
        self.0
            .write_all(&frame_header(bytes.len()).expect("frame"))
            .await
            .expect("write");
        self.0.write_all(&bytes).await.expect("write");
    }
}

fn pair() -> (Client, Engine) {
    let (client, engine) = tokio::io::duplex(64 * 1024);
    (Client::over(client), Engine(engine))
}

fn job(id: &str, state: &str) -> Value {
    json!({ "id": id, "queue": "q", "name": "a.iso", "input": "https://example.com/a.iso",
            "state": state, "completedBytes": 0, "createdAt": 1, "conflict": "rename",
            "category": "disk_images", "isCategoryChosen": false })
}

#[tokio::test]
async fn typed_calls_send_the_method_and_decode_the_result() {
    let (mut client, mut engine) = pair();
    let script = tokio::spawn(async move {
        let request = engine.request().await;
        engine
            .send(json!({ "jsonrpc": "2.0", "id": request["id"], "result": job("j1", "queued") }))
            .await;
        request
    });

    let view = client.job_get("j1").await.expect("job.get");

    let request = script.await.expect("script");
    assert_eq!(request["method"], "job.get");
    assert_eq!(request["params"], json!({ "id": "j1" }));
    assert_eq!((view.id.as_str(), view.state), ("j1", JobState::Queued));
}

#[tokio::test]
async fn notifications_before_a_reply_are_kept_for_next_event() {
    let (mut client, mut engine) = pair();
    tokio::spawn(async move {
        let request = engine.request().await;
        engine
            .send(json!({ "jsonrpc": "2.0", "method": "job.teleported", "params": {} }))
            .await;
        engine
            .send(json!({ "jsonrpc": "2.0", "method": "job.removed", "params": { "seq": 1, "id": "j1" } }))
            .await;
        engine
            .send(json!({ "jsonrpc": "2.0", "id": request["id"], "result": { "subscription": 7 } }))
            .await;
    });

    let subscribed = client
        .subscribe(&SubscribeParams::default())
        .await
        .expect("subscribe");
    let event = client.next_event().await.expect("event");

    assert_eq!(subscribed.subscription, 7);
    let Event::JobRemoved(removed) = event else {
        panic!("expected job.removed, got {event:?}")
    };
    assert_eq!((removed.seq, removed.id.as_str()), (1, "j1"));
}

#[tokio::test]
async fn engine_errors_keep_their_code_message_and_data() {
    let (mut client, mut engine) = pair();
    let sent = json!({
        "code": 1104,
        "message": "a file named file.bin already exists in this folder",
        "data": { "kind": "invalid_input", "takenName": "file.bin", "added": [1, 2] },
    });
    let reply = sent.clone();
    tokio::spawn(async move {
        let request = engine.request().await;
        engine
            .send(json!({ "jsonrpc": "2.0", "id": request["id"], "error": reply }))
            .await;
    });

    let refused = client.job_pause(&Selection::ids(&["j9".to_owned()])).await;

    let Err(ClientError::Rpc(error)) = refused else {
        panic!("expected an RPC error")
    };
    assert_eq!(error.kind(), Some(ErrorKind::InvalidInput));
    assert_eq!(serde_json::to_value(&error).expect("JSON"), sent);
    let message = ClientError::Rpc(error).to_string();
    assert_eq!(message, "a file named file.bin already exists in this folder");
}

#[tokio::test]
async fn a_settings_patch_sends_only_the_keys_it_sets() {
    let (mut client, mut engine) = pair();
    let settings = settings_view();
    let reply = settings.clone();
    let script = tokio::spawn(async move {
        let request = engine.request().await;
        engine
            .send(json!({ "jsonrpc": "2.0", "id": request["id"], "result": reply }))
            .await;
        request
    });
    let patch = bw_core::api::settings::SettingsPatch {
        connections_per_job: Some(4),
        connections_per_host: Some(6),
        connections_global: Some(100),
        ..Default::default()
    };

    let view = client.settings_patch(&patch).await.expect("settings.patch");

    let request = script.await.expect("script");
    assert_eq!(request["method"], "settings.patch");
    assert_eq!(
        request["params"],
        json!({ "connections.per_job": 4, "connections.per_host": 6, "connections.global": 100 })
    );
    assert_eq!(serde_json::to_value(view).expect("serialize"), settings);
}

fn settings_view() -> Value {
    json!({
        "connections.per_job": 4, "connections.per_host": 16, "connections.global": 64,
        "connections.min_segment": "1MiB", "connections.read_timeout": "30s",
        "connections.stall_after": "10s", "retry.max_attempts": 10,
        "retry.base": "1s", "retry.cap": "5m", "retry.max_after": "1h", "resume.on_remote_change": "restart",
        "storage.preallocate": "auto", "storage.conflict": "rename", "storage.default_dir": "/downloads",
        "storage.sort_by_category": false,
        "categories.builtin": [{ "id": "other", "name": "Other", "extensions": [] }], "categories.user": [],
        "clipboard.enabled": false, "clipboard.extensions": ["iso"],
        "update.check": true, "update.channel": "stable", "telemetry.crash_reports": false,
        "tls.insecure_hosts": [],
        "proxy.mode": "system", "proxy.manual.type": "http", "proxy.remote_dns": true, "proxy.bypass": [],
        "checksum.sidecar_discovery": false, "history.retention": "forever",
        "limits.presets": ["1MB"], "engine.idle_exit": "10m", "plugins.allow_sideload": true,
        "welcome.version": 0, "proxy.manual.passwordSaved": false,
        "capture.min_size": "1MiB", "capture.site_rules": [], "capture.dialog": "when_needed",
        "sources": { "connections.per_job": { "layer": "flag", "origin": "--set" } }
    })
}

#[tokio::test]
async fn removing_a_queue_accepts_a_null_result() {
    let (mut client, mut engine) = pair();
    let script = tokio::spawn(async move {
        let request = engine.request().await;
        engine
            .send(json!({ "jsonrpc": "2.0", "id": request["id"], "result": null }))
            .await;
        request
    });

    client.queue_remove("q1").await.expect("queue.remove");

    let request = script.await.expect("script");
    assert_eq!(request["method"], "queue.remove");
    assert_eq!(request["params"], json!({ "id": "q1" }));
}

#[tokio::test]
async fn a_call_too_large_for_a_message_is_refused_unsent_and_the_connection_stays() {
    let (client, mut engine) = pair();
    let script = tokio::spawn(async move {
        let request = engine.request().await;
        engine
            .send(json!({ "jsonrpc": "2.0", "id": request["id"], "result": job("j1", "queued") }))
            .await;
        request
    });
    let huge = "a".repeat(MAX_FRAME_LEN);

    let refused = client.call("job.add", json!({ "inputs": [huge] })).await;
    let after = client.call("job.get", json!({ "id": "j1" })).await;

    assert!(
        matches!(refused, Err(ClientError::TooLarge { len }) if len > MAX_FRAME_LEN),
        "{refused:?}"
    );
    assert_eq!(after.expect("job.get")["id"], "j1");
    assert_eq!(script.await.expect("script")["method"], "job.get");
}

#[tokio::test(start_paused = true)]
async fn a_call_that_outlives_the_deadline_times_out_and_a_late_reply_is_dropped() {
    let (mut client, mut engine) = pair();
    let (late, released) = tokio::sync::oneshot::channel::<()>();
    let script = tokio::spawn(async move {
        let request = engine.request().await;
        let id = request["id"].clone();
        let _ = released.await;
        engine
            .send(json!({ "jsonrpc": "2.0", "id": id, "result": job("j1", "queued") }))
            .await;
        let next = engine.request().await;
        engine
            .send(json!({ "jsonrpc": "2.0", "id": next["id"], "result": job("j1", "queued") }))
            .await;
    });

    let timed_out = client.job_get("j1").await;
    assert!(
        matches!(timed_out, Err(ClientError::Timeout { .. })),
        "{timed_out:?}"
    );

    late.send(()).expect("release the late reply");
    let after = client.job_get("j1").await.expect("call after the timeout");
    assert_eq!(after.id.as_str(), "j1");
    script.await.expect("script");
}

#[tokio::test(start_paused = true)]
async fn a_large_job_add_is_not_cut_at_the_default_deadline() {
    let (client, mut engine) = pair();
    tokio::spawn(async move {
        let request = engine.request().await;
        tokio::time::sleep(Duration::from_secs(40)).await;
        engine
            .send(json!({ "jsonrpc": "2.0", "id": request["id"], "result": { "jobs": [] } }))
            .await;
    });
    let inputs = vec![json!({ "url": "https://example.com/a.iso" }); 20];

    let refused = client.call("job.add", json!({ "inputs": inputs })).await;

    assert_eq!(refused.expect("job.add")["jobs"], json!([]));
}
