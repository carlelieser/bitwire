//! A job's conflict policy over the wire: shared by a `job.add`, replaced by
//! an entry's own options or by `job.update`, and the `file_exists` failure.

use crate::support::{Peer, URL, folder};
use bw_testkit::fakes::MemoryStorage;
use serde_json::{Value, json};

const BODY: &[u8] = b"twelve bytes";

/// Adds `entry`, as a repeat of an existing input, and waits, on a
/// subscription opened here, for it to settle in `state`.
async fn settled(peer: &mut Peer, entry: Value, state: &str) -> Value {
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let params = json!({ "inputs": [entry], "onDuplicate": "add" });
    let added = peer.ok("job.add", params).await;
    let id = added["jobs"][0]["id"].clone();
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["current"] == state {
            return event["job"].clone();
        }
    }
}

/// A peer whose engine has finished `URL`'s file once.
async fn with_a_finished_file() -> (Peer, Value) {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    let first = settled(&mut peer, json!(URL), "complete").await;
    (peer, first)
}

/// A peer whose folder already has a file named as `URL`'s, made by
/// another program, and whose default queue is paused.
async fn with_a_file_of_its_name() -> (Peer, Value) {
    let storage = MemoryStorage::default();
    storage.put_file(folder().join("file.bin"), b"theirs");
    let mut peer = Peer::ready_on(storage).await;
    peer.serve(URL, BODY);
    let queue = peer.ok("queue.list", json!({})).await["queues"][0]["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    (peer, queue)
}

#[tokio::test(start_paused = true)]
async fn an_entry_that_overwrites_keeps_the_name_of_the_file_it_replaces() {
    let (mut peer, first) = with_a_finished_file().await;

    let entry = json!({ "input": URL, "name": "file.bin", "options": { "conflict": "overwrite" } });
    let second = settled(&mut peer, entry, "complete").await;

    assert_eq!(second["name"], first["name"]);
}

#[tokio::test(start_paused = true)]
async fn an_entry_that_skips_fails_with_file_exists() {
    let (mut peer, first) = with_a_finished_file().await;

    let entry = json!({ "input": URL, "options": { "conflict": "skip" } });
    let second = settled(&mut peer, entry, "failed").await;

    assert_eq!(second["name"], first["name"]);
    assert_eq!(second["error"]["kind"], "file_exists");
}

#[tokio::test(start_paused = true)]
async fn the_shared_policy_applies_to_each_entry_that_gives_none_of_its_own() {
    let (mut peer, queue) = with_a_file_of_its_name().await;
    let other = format!("{URL}?row=1");
    peer.serve(&other, BODY);
    let inputs = json!([URL, { "input": other, "options": { "conflict": "rename" } }]);
    let params = json!({ "inputs": inputs, "options": { "conflict": "fail" }, "onDuplicate": "add" });
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let added = peer.ok("job.add", params).await;
    peer.ok("queue.resume", json!({ "id": queue })).await;

    let (failed, renamed) = (&added["jobs"][0]["id"], &added["jobs"][1]["id"]);
    let mut states = (Value::Null, Value::Null);
    while states.0.is_null() || states.1.is_null() {
        let event = peer.notification_named("job.state").await;
        let state = event["current"].clone();
        if event["id"] == *failed && state == "failed" {
            states.0 = event["job"]["error"]["kind"].clone();
        }
        if event["id"] == *renamed && state == "complete" {
            states.1 = event["job"]["name"].clone();
        }
    }

    assert_eq!(states, (json!("file_exists"), json!("file (1).bin")));
}

#[tokio::test(start_paused = true)]
async fn job_update_replaces_the_policy_of_a_job_that_has_not_run() {
    let (mut peer, queue) = with_a_file_of_its_name().await;
    let params = json!({ "inputs": [URL], "options": { "conflict": "fail" } });
    let id = peer.ok("job.add", params).await["jobs"][0]["id"].clone();

    peer.ok("job.update", json!({ "id": id, "conflict": "rename" }))
        .await;
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    peer.ok("queue.resume", json!({ "id": queue })).await;
    let settled = loop {
        let event = peer.notification_named("job.state").await;
        let is_settled = matches!(event["current"].as_str(), Some("complete" | "failed"));
        if event["id"] == id && is_settled {
            break event["job"].clone();
        }
    };

    assert_eq!(settled["state"], "complete", "{settled}");
    assert_eq!(settled["name"], "file (1).bin");
}

#[tokio::test(start_paused = true)]
async fn an_unknown_policy_is_invalid_params_wherever_it_is_given() {
    let mut peer = Peer::ready().await;
    let calls = [
        (
            "job.add",
            json!({ "inputs": [{ "input": URL, "options": { "conflict": "explode" } }] }),
            "`inputs[0].options.conflict` is not valid",
        ),
        (
            "job.add",
            json!({ "inputs": [URL], "options": { "conflict": "explode" } }),
            "`options.conflict` is not valid",
        ),
    ];

    for (method, params, message) in calls {
        let error = peer.call(method, params).await.error.expect("refused");

        assert_eq!(error.code, -32602, "{method}");
        assert_eq!(error.message, message);
    }
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
}

/// A setting is refused by its own rule, as every choice setting is, so
/// the refusal names the policies it may be.
#[tokio::test(start_paused = true)]
async fn an_unknown_default_policy_is_refused_with_the_policies_allowed() {
    let mut peer = Peer::ready().await;

    let patch = json!({ "storage.conflict": "explode" });
    let error = peer.call("settings.patch", patch).await.error.expect("refused");

    assert_eq!(error.code, 1104);
    let allowed = json!({ "name": "oneOf", "values": ["rename", "overwrite", "skip", "fail"] });
    assert_eq!(
        error.data,
        json!({ "kind": "invalid_input", "path": "storage.conflict", "allowed": allowed })
    );
}

#[tokio::test(start_paused = true)]
async fn overwrite_without_the_files_own_name_is_refused_where_it_is_given() {
    let mut peer = Peer::ready().await;
    let own = json!({ "inputs": [{ "input": URL, "options": { "conflict": "overwrite" } }] });
    let shared = json!({ "inputs": [URL], "options": { "conflict": "overwrite" } });
    let refusals = [(own, "inputs[0].options.conflict"), (shared, "options.conflict")];

    for (params, path) in refusals {
        let error = peer.call("job.add", params).await.error.expect("refused");

        assert_eq!(error.code, 1104);
        assert_eq!(
            error.data,
            json!({ "kind": "invalid_input", "field": "conflict", "path": path })
        );
    }
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn job_update_refuses_overwrite_until_the_name_is_known() {
    let (mut peer, _queue) = with_a_file_of_its_name().await;
    let id = peer.ok("job.add", json!({ "inputs": [URL] })).await["jobs"][0]["id"].clone();

    let refused = peer
        .call("job.update", json!({ "id": id, "conflict": "overwrite" }))
        .await
        .error
        .expect("refused");
    let named = json!({ "id": id, "conflict": "overwrite", "name": "other.bin" });
    let updated = peer.ok("job.update", named).await;

    assert_eq!(
        refused.data,
        json!({ "kind": "invalid_input", "field": "conflict", "path": "conflict" })
    );
    assert_eq!(updated["conflict"], "overwrite");
}
