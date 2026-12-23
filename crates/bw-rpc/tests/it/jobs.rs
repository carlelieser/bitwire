use crate::support;

use crate::support::{HANGING, Peer, URL};
use bw_core::api::ErrorKind;
use bw_testkit::fakes::MemoryStorage;
use serde_json::{Value, json};

fn error_kind(response: &bw_core::api::Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

async fn add(peer: &mut Peer, inputs: &[&str]) -> Vec<Value> {
    let result = peer.ok("job.add", json!({ "inputs": inputs })).await;
    result["jobs"].as_array().expect("jobs").clone()
}

async fn wait_for_state(peer: &mut Peer, id: &Value, state: &str) {
    loop {
        let event = peer.notification_named("job.state").await;
        if &event["id"] == id && event["job"]["state"] == state {
            return;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn an_added_job_downloads_and_reports_its_states() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, b"twelve bytes");
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;

    let jobs = add(&mut peer, &[URL]).await;
    wait_for_state(&mut peer, &jobs[0]["id"], "complete").await;

    let job = peer.ok("job.get", json!({ "id": jobs[0]["id"] })).await;
    assert_eq!(job["name"], "file.bin");
    assert_eq!(job["completedBytes"], 12);
}

#[tokio::test(start_paused = true)]
async fn one_refused_input_adds_no_jobs() {
    let mut peer = Peer::ready().await;

    let refused = peer
        .call("job.add", json!({ "inputs": [URL, "not a url"] }))
        .await;
    let unsupported = peer
        .call(
            "job.add",
            json!({ "inputs": [URL, "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"] }),
        )
        .await;
    let listed = peer.ok("job.list", json!({})).await;

    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));
    assert_eq!(error_kind(&unsupported), Some(ErrorKind::UnsupportedLocator));
    assert_eq!(listed["jobs"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn a_relative_folder_is_invalid_input() {
    let mut peer = Peer::ready().await;

    let refused = peer
        .call(
            "job.add",
            json!({ "inputs": [URL], "options": { "directory": "downloads" } }),
        )
        .await;

    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));
}

#[tokio::test(start_paused = true)]
async fn list_pages_with_a_cursor_and_filters_by_query() {
    let mut peer = Peer::ready().await;
    let urls = [
        "https://example.com/alpha.iso",
        "https://example.com/beta.iso",
        "https://example.com/gamma.iso",
    ];
    let added = add(&mut peer, &urls).await;

    let first = peer.ok("job.list", json!({ "limit": 2 })).await;
    let second = peer
        .ok("job.list", json!({ "limit": 2, "cursor": first["nextCursor"] }))
        .await;
    let found = peer.ok("job.list", json!({ "query": "bet" })).await;
    let too_many = peer.call("job.list", json!({ "limit": 1001 })).await;

    let ids = |page: &Value| {
        page["jobs"]
            .as_array()
            .expect("jobs")
            .iter()
            .map(|job| job["id"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&first), [added[0]["id"].clone(), added[1]["id"].clone()]);
    assert_eq!(ids(&second), [added[2]["id"].clone()]);
    assert!(second.get("nextCursor").is_none());
    assert_eq!(ids(&found), [added[1]["id"].clone()]);
    assert_eq!(error_kind(&too_many), Some(ErrorKind::InvalidParams));
}

#[tokio::test(start_paused = true)]
async fn pause_resume_and_remove_change_the_job() {
    let mut peer = Peer::ready().await;
    let id = add(&mut peer, &[HANGING]).await[0]["id"].clone();

    let paused = peer.ok("job.pause", json!({ "ids": [id] })).await;
    let resumed = peer.ok("job.resume", json!({ "ids": [id] })).await;
    let again = peer.call("job.resume", json!({ "ids": [id] })).await;
    let removed = peer.ok("job.remove", json!({ "ids": [id] })).await;
    let gone = peer.call("job.get", json!({ "id": id })).await;

    assert_eq!(paused["jobs"][0]["state"], "paused");
    assert_eq!(paused["jobs"][0]["pausedReason"], "user");
    assert_eq!(error_kind(&again), Some(ErrorKind::InvalidState));
    assert_ne!(resumed["jobs"][0]["state"], "paused");
    assert_eq!(removed["removed"], json!([id]));
    assert_eq!(error_kind(&gone), Some(ErrorKind::NotFound));
}

#[tokio::test(start_paused = true)]
async fn an_unknown_id_changes_no_job() {
    let mut peer = Peer::ready().await;
    let id = add(&mut peer, &[HANGING]).await[0]["id"].clone();

    let refused = peer
        .call("job.pause", json!({ "ids": [id, "01J00000000000000000000000"] }))
        .await;
    let job = peer.ok("job.get", json!({ "id": id })).await;

    assert_eq!(error_kind(&refused), Some(ErrorKind::NotFound));
    assert_ne!(job["state"], "paused");
}

#[tokio::test(start_paused = true)]
async fn probe_reports_the_source_and_its_failures() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, b"0123456789");

    let probe = peer.ok("job.probe", json!({ "input": URL })).await;
    let missing = peer
        .call("job.probe", json!({ "input": "https://example.com/missing.bin" }))
        .await;

    assert_eq!(probe["size"], 10);
    assert_eq!(error_kind(&missing), Some(ErrorKind::InvalidInput));
    let error = missing.error.expect("error");
    assert_eq!(
        error.data["error"],
        json!({ "kind": "http_status", "status": 404 })
    );
    assert_eq!(
        error.message, "404 not found",
        "the kind is in the data, not the message"
    );
}

#[tokio::test(start_paused = true)]
async fn status_counts_jobs() {
    let mut peer = Peer::ready().await;
    let id = add(&mut peer, &[HANGING]).await[0]["id"].clone();
    peer.ok("job.pause", json!({ "ids": [id] })).await;

    let status = peer.ok("engine.status", Value::Null).await;

    assert_eq!(status["version"], "9.9.9");
    assert_eq!(status["pausedJobs"], 1);
}

#[tokio::test(start_paused = true)]
async fn status_tells_a_first_run_from_a_cleared_history() {
    let mut peer = Peer::ready().await;
    let first_run = peer.ok("engine.status", Value::Null).await;
    let id = add(&mut peer, &[HANGING]).await[0]["id"].clone();
    peer.ok("job.remove", json!({ "ids": [id] })).await;

    let cleared = peer.ok("engine.status", Value::Null).await;

    assert_eq!(first_run["hasHadJobs"], false);
    assert_eq!(cleared["hasHadJobs"], true);
}

#[tokio::test(start_paused = true)]
async fn progress_is_coalesced_and_numbered() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, vec![7; 4_000].as_slice());
    peer.ok(
        "events.subscribe",
        json!({ "kinds": ["job.added", "job.progress"] }),
    )
    .await;

    add(&mut peer, &[URL]).await;
    let added = peer.notification_named("job.added").await;
    let progress = peer.notification_named("job.progress").await;

    assert_eq!(added["seq"], 1);
    assert_eq!(progress["seq"], 2);
    assert_eq!(
        progress["jobs"].as_array().expect("jobs").len(),
        1,
        "one entry per job per tick"
    );
}

#[tokio::test(start_paused = true)]
async fn unknown_event_kinds_are_invalid_params() {
    let mut peer = Peer::ready().await;

    let refused = peer
        .call("events.subscribe", json!({ "kinds": ["job.teleported"] }))
        .await;

    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidParams));
}

#[tokio::test(start_paused = true)]
async fn a_duplicate_names_the_existing_job_unless_told_what_to_do() {
    let mut peer = Peer::ready().await;
    let id = add(&mut peer, &[HANGING]).await[0]["id"].clone();

    let refused = peer.call("job.add", json!({ "inputs": [HANGING] })).await;
    let skipped = peer
        .ok("job.add", json!({ "inputs": [HANGING], "onDuplicate": "skip" }))
        .await;

    assert_eq!(error_kind(&refused), Some(ErrorKind::Duplicate));
    assert_eq!(refused.error.expect("error").data["jobId"], id);
    assert_eq!(skipped["jobs"], json!([]));
    assert_eq!(skipped["skipped"][0]["id"], id);
}

#[tokio::test(start_paused = true)]
async fn a_name_another_job_holds_is_refused_with_that_name() {
    let mut peer = Peer::ready().await;
    let holder = add(&mut peer, &[HANGING]).await[0].clone();
    let other = add(&mut peer, &[URL]).await[0]["id"].clone();

    let refused = peer
        .call("job.update", json!({ "id": other, "name": holder["name"] }))
        .await;

    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));
    let error = refused.error.expect("error");
    assert_eq!(error.data["takenName"], holder["name"]);
    let name = holder["name"].as_str().expect("a name");
    assert_eq!(
        error.message,
        format!("a file named {name} already exists in this folder")
    );
}

#[tokio::test(start_paused = true)]
async fn a_folder_that_cannot_be_written_is_refused_with_the_disk_problem() {
    let locked = support::folder().join("locked");
    let storage = MemoryStorage::default()
        .with_folder(support::folder())
        .with_read_only_folder(&locked);
    let mut peer = Peer::ready_on(storage).await;
    let id = add(&mut peer, &[HANGING]).await[0]["id"].clone();

    let refused = peer
        .call("job.update", json!({ "id": id, "directory": locked }))
        .await;

    assert_eq!(error_kind(&refused), Some(ErrorKind::Storage));
    let error = refused.error.expect("error");
    assert_eq!(
        error.data,
        json!({ "kind": "storage", "storage": "permission_denied" })
    );
    let reason = format!("check_folder failed for {}: PermissionDenied", locked.display());
    assert_eq!(error.message, reason);
}

#[tokio::test(start_paused = true)]
async fn delete_data_decides_what_happens_to_a_finished_file() {
    let file = support::folder().join("file.bin");
    for (params, is_trashed) in [(json!({}), false), (json!({ "deleteData": true }), true)] {
        let mut peer = Peer::ready().await;
        peer.serve(URL, b"twelve bytes");
        peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
            .await;
        let id = add(&mut peer, &[URL]).await[0]["id"].clone();
        wait_for_state(&mut peer, &id, "complete").await;
        let mut remove = params;
        remove["ids"] = json!([id]);
        peer.ok("job.remove", remove).await;
        assert_eq!(peer.storage.trashed(&file).is_some(), is_trashed);
    }
}
