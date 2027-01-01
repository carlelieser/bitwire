//! Commands on jobs named by id (ARCHITECTURE §9.2), at 100,000 jobs.

use crate::support::{HANGING, Peer, URL, folder};
use bw_core::api::ErrorKind;
use bw_core::api::select::MAX_COMMAND_IDS;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{JobRecord, JobScheduling, JobSource, JobStatus, StatePort, StateWrite};
use serde_json::{Value, json};

/// The local frame limit (§9.2).
const FRAME_LIMIT: usize = 16 * 1024 * 1024;
const MANY: u64 = 100_000;
const UNKNOWN: &str = "01J00000000000000000000000";

async fn add(peer: &mut Peer, input: &str) -> Value {
    let params = json!({ "inputs": [input], "onDuplicate": "add" });
    peer.ok("job.add", params).await["jobs"][0]["id"].clone()
}

async fn finished(peer: &mut Peer) -> Value {
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    peer.serve(URL, b"twelve bytes");
    let id = add(peer, URL).await;
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["job"]["state"] == "complete" {
            return id;
        }
    }
}

fn reasons(result: &Value) -> Vec<(Value, Value)> {
    let skipped = result["skipped"].as_array().expect("skipped");
    skipped
        .iter()
        .map(|skip| (skip["id"].clone(), skip["reason"].clone()))
        .collect()
}

fn size(value: &Value) -> usize {
    serde_json::to_vec(value).expect("JSON").len()
}

fn listed(result: &Value, key: &str) -> usize {
    result[key].as_array().map_or(0, Vec::len)
}

#[tokio::test(start_paused = true)]
async fn an_unknown_id_or_a_job_in_the_wrong_state_leaves_the_rest_to_change() {
    let mut peer = Peer::ready().await;
    let done = finished(&mut peer).await;
    let running = add(&mut peer, HANGING).await;

    let paused = peer
        .ok("job.pause", json!({ "ids": [UNKNOWN, running, done] }))
        .await;

    assert_eq!(paused["changedCount"], 1);
    assert_eq!(paused["jobs"][0]["id"], running);
    assert_eq!(paused["skippedCount"], 2);
    let expected = [(json!(UNKNOWN), json!("gone")), (done, json!("not_allowed"))];
    assert_eq!(reasons(&paused), expected);
}

#[tokio::test(start_paused = true)]
async fn a_job_that_finished_since_the_client_saw_it_keeps_its_file() {
    let mut peer = Peer::ready().await;
    let done = finished(&mut peer).await;
    let file = folder().join("file.bin");

    let params = json!({ "ids": [done], "deleteData": true, "expect": "unfinished" });
    let removed = peer.ok("job.remove", params).await;

    assert_eq!(removed["removedCount"], 0);
    assert_eq!(removed["trashedCount"], 0);
    assert_eq!(reasons(&removed), [(done, json!("state_changed"))]);
    assert_eq!(peer.storage.file(&file).as_deref(), Some(&b"twelve bytes"[..]));
}

#[tokio::test(start_paused = true)]
async fn an_id_named_twice_counts_once_and_its_removal_can_be_undone() {
    let mut peer = Peer::ready().await;
    let (first, second) = (add(&mut peer, HANGING).await, add(&mut peer, URL).await);
    let twice = json!({ "ids": [first, first] });

    let paused = peer.ok("job.pause", twice.clone()).await;
    let resumed = peer.ok("job.resume", twice).await;
    let params = json!({ "ids": [first, second, first], "deleteData": false });
    let removed = peer.ok("job.remove", params).await;
    let restored = peer.ok("job.restore", json!({ "undo": removed["undo"] })).await;

    let counts = |result: &Value| (result["changedCount"].clone(), result["skippedCount"].clone());
    assert_eq!(counts(&paused), (json!(1), json!(0)));
    assert_eq!(counts(&resumed), (json!(1), json!(0)));
    assert_eq!(removed["ids"], json!([first, second]));
    assert_eq!(restored["restoredCount"], 2);
    let listed = peer.ok("job.list", json!({ "limit": 10 })).await;
    assert_eq!(listed["total"], 2);
}

#[tokio::test(start_paused = true)]
async fn a_removal_answers_how_many_it_removed_with_their_ids() {
    let mut peer = Peer::ready().await;
    let (first, second) = (add(&mut peer, HANGING).await, add(&mut peer, URL).await);

    let params = json!({ "ids": [first, UNKNOWN, second], "deleteData": false });
    let removed = peer.ok("job.remove", params).await;

    assert_eq!(removed["removedCount"], 2);
    assert_eq!(removed["ids"], json!([first, second]));
    assert_eq!(
        removed.get("changedCount"),
        None,
        "the count is named for what it counts"
    );
}

#[tokio::test(start_paused = true)]
async fn more_ids_than_one_call_takes_change_nothing() {
    let mut peer = Peer::ready().await;
    let ids = vec![UNKNOWN; MAX_COMMAND_IDS + 1];

    let response = peer.call("job.pause", json!({ "ids": ids })).await;

    let error = response.error.expect("refused");
    assert_eq!(error.kind(), Some(ErrorKind::InvalidParams));
    assert_eq!(error.data["field"], "ids");
}

async fn seeded(peer: &mut Peer) -> Vec<String> {
    seeded_in(peer, true).await.0
}

/// The job added first holds the one slot, so the returned id is the second job's.
async fn seeded_in(peer: &mut Peer, is_paused: bool) -> (Vec<String>, String) {
    let queue = peer
        .ok("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await["id"]
        .clone();
    if is_paused {
        peer.ok("queue.pause", json!({ "id": queue })).await;
    }
    let params = json!({ "inputs": [HANGING], "options": { "queue": queue } });
    let id: JobId = peer.ok("job.add", params).await["jobs"][0]["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("job id");
    let template = peer.state.job(id).await.expect("read").expect("job");
    let records = (1..=MANY).map(|n| JobRecord {
        id: JobId::from_parts(n, u128::from(n)),
        source: JobSource {
            name: format!("file-{n}.bin"),
            ..template.clone().source
        },
        scheduling: JobScheduling {
            position: i64::try_from(n).expect("small"),
            ..template.clone().scheduling
        },
        status: JobStatus {
            state: State::Queued,
            ..template.clone().status
        },
        ..template.clone()
    });
    let ids = records.clone().map(|job| job.id.to_string()).collect();
    let writes = records.map(StateWrite::put_job).collect();
    peer.state.commit(writes).await.expect("seed");
    (ids, id.to_string())
}

#[tokio::test(start_paused = true)]
async fn a_hundred_thousand_jobs_change_in_one_call_whose_reply_stays_small() {
    let mut peer = Peer::ready().await;
    let mut watcher = peer.another().await;
    watcher
        .ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let ids = seeded(&mut peer).await;
    let all = json!({ "ids": ids });

    let none = peer.ok("job.resume", all.clone()).await;
    let first = peer.ok("job.pause", json!({ "ids": &ids[..1_000] })).await;
    let rest = peer.ok("job.pause", all.clone()).await;

    let sizes = [size(&all), size(&none), size(&first), size(&rest)];
    println!("request, then replies, in bytes: {sizes:?}");
    assert!(sizes.iter().all(|size| *size < FRAME_LIMIT), "{sizes:?}");
    assert_eq!(
        (none["skippedCount"].clone(), none["changedCount"].clone()),
        (json!(MANY), json!(0))
    );
    assert_eq!(reasons(&none).len(), 1_000, "the first 1,000 are listed");
    assert_eq!(first["jobs"].as_array().map(Vec::len), Some(1_000));
    assert_eq!(rest["changedCount"], MANY, "a paused job takes a pause again");
    assert_eq!(
        listed(&rest, "jobs"),
        1_000,
        "past 1,000 the events carry the jobs"
    );
    assert_eq!(
        rest["ids"],
        json!(ids),
        "every id while there are no more than 100,000"
    );
    watcher.notification_named("events.resync").await;
}

#[tokio::test(start_paused = true)]
async fn a_hundred_thousand_removed_jobs_come_back_with_one_undo() {
    let mut peer = Peer::ready().await;
    // The queue runs: the first batch frees its slot, so the scheduler
    // starts jobs of later batches while the call removes them.
    let (mut ids, running) = seeded_in(&mut peer, false).await;
    ids.insert(0, running);

    let params = json!({ "ids": ids, "deleteData": false, "expect": "unfinished" });
    let removed = peer.ok("job.remove", params).await;
    let undo = removed["undo"].clone();
    let restored = peer.ok("job.restore", json!({ "undo": undo })).await;

    println!(
        "removal and restore replies, in bytes: {}, {}",
        size(&removed),
        size(&restored)
    );
    assert_eq!(removed["removedCount"], MANY + 1);
    assert_eq!(removed["skippedCount"], 0);
    assert_eq!(removed["ids"], json!(ids[..100_000]), "the first 100,000 ids");
    assert_eq!(restored["restoredCount"], MANY + 1);
    assert_eq!(listed(&restored, "jobs"), 1_000);
    assert_eq!(listed(&restored, "ids"), 100_000);
    // 100,000 ids of about 29 bytes, beside at most 1,000 views.
    assert!(size(&removed) < 3 * 1024 * 1024, "{}", size(&removed));
    assert!(size(&restored) < 4 * 1024 * 1024, "{}", size(&restored));
    let listed = peer.ok("job.list", json!({ "limit": 1 })).await;
    assert_eq!(listed["total"], MANY + 1);
}
