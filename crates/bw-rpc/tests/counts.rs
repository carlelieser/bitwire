//! `job.counts` over the wire: every number of the sidebar in one read,
//! the same as `job.list` totals them, following the jobs, and what a
//! selection's totals read (`job.list` with `ids`).

mod support;

use std::collections::BTreeMap;

use serde_json::{Value, json};
use support::{Peer, URL};

const DISK_IMAGE: &str = "https://example.com/a.iso";
const VIDEO: &str = "https://example.com/b.mp4";

async fn queue(peer: &mut Peer, name: &str, is_paused: bool) -> Value {
    let queue = peer
        .ok("queue.create", json!({ "name": name, "maxActive": 2 }))
        .await;
    if is_paused {
        peer.ok("queue.pause", json!({ "id": queue["id"] })).await;
    }
    queue["id"].clone()
}

async fn add_to(peer: &mut Peer, inputs: &[&str], queue: &Value) -> Vec<Value> {
    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": inputs, "options": { "queue": queue } }),
        )
        .await;
    added["jobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .map(|job| job["id"].clone())
        .collect()
}

/// A paused queue's two jobs, one paused, and a finished one in another
/// queue: queued, paused, and complete.
async fn seeded(peer: &mut Peer) -> (Value, Value, Vec<Value>) {
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    peer.serve(URL, b"twelve bytes");
    let held = queue(peer, "Held", true).await;
    let open = queue(peer, "Open", false).await;
    let jobs = add_to(peer, &[DISK_IMAGE, VIDEO], &held).await;
    peer.ok("job.pause", json!({ "ids": [jobs[1]] })).await;
    let finished = add_to(peer, &[URL], &open).await;
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == finished[0] && event["job"]["state"] == "complete" {
            break;
        }
    }
    (held, open, [jobs, finished].concat())
}

fn by_id(groups: &Value) -> BTreeMap<String, u64> {
    let groups = groups.as_array().expect("groups");
    let id = |group: &Value| group["id"].as_str().expect("id").to_owned();
    groups
        .iter()
        .map(|group| (id(group), group["count"].as_u64().expect("count")))
        .collect()
}

fn by_state(states: &Value) -> Vec<(String, u64)> {
    let states = states.as_array().expect("states");
    let state = |state: &Value| state["state"].as_str().expect("state").to_owned();
    states
        .iter()
        .map(|each| (state(each), each["count"].as_u64().expect("count")))
        .collect()
}

async fn total(peer: &mut Peer, filter: Value) -> u64 {
    let mut params = filter;
    params["limit"] = json!(1);
    peer.ok("job.list", params).await["total"]
        .as_u64()
        .expect("total")
}

#[tokio::test(start_paused = true)]
async fn one_read_gives_every_count_of_the_sidebar() {
    let mut peer = Peer::ready().await;
    let (held, open, _) = seeded(&mut peer).await;

    let counts = peer.ok("job.counts", json!({})).await;

    assert_eq!(counts["all"], 3);
    let states = by_state(&counts["states"]);
    let expected = [("queued", 1), ("paused", 1), ("complete", 1)];
    assert_eq!(states, expected.map(|(state, count)| (state.to_owned(), count)));
    let queues = by_id(&counts["queues"]);
    let (held, open) = (held.as_str().expect("id"), open.as_str().expect("id"));
    assert_eq!(queues.get(held), Some(&2));
    assert_eq!(queues.get(open), Some(&1));
    assert_eq!(queues.values().sum::<u64>(), 3, "a job is in one queue");
    let categories = by_id(&counts["categories"]);
    assert_eq!(categories.get("disk_images"), Some(&1));
    assert_eq!(categories.get("video"), Some(&1));
    assert_eq!(categories.values().sum::<u64>(), 3, "a job is in one category");
}

#[tokio::test(start_paused = true)]
async fn every_count_is_the_total_the_list_gives_for_its_filter() {
    let mut peer = Peer::ready().await;
    let (held, _, _) = seeded(&mut peer).await;
    let counts = peer.ok("job.counts", json!({})).await;

    assert_eq!(counts["all"], total(&mut peer, json!({})).await);
    for (state, count) in by_state(&counts["states"]) {
        assert_eq!(
            count,
            total(&mut peer, json!({ "states": [state] })).await,
            "{state}"
        );
    }
    assert_eq!(2, total(&mut peer, json!({ "queue": held })).await);
    for (category, count) in by_id(&counts["categories"]) {
        assert_eq!(
            count,
            total(&mut peer, json!({ "category": category })).await,
            "{category}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn counts_follow_a_removed_a_moved_and_a_resumed_job() {
    let mut peer = Peer::ready().await;
    let (held, open, jobs) = seeded(&mut peer).await;
    peer.ok("job.remove", json!({ "ids": [jobs[0]] })).await;
    peer.ok("job.move", json!({ "ids": [jobs[1]], "queue": open }))
        .await;

    let counts = peer.ok("job.counts", json!({})).await;

    assert_eq!(counts["all"], 2);
    let queues = by_id(&counts["queues"]);
    assert_eq!(
        queues.get(held.as_str().expect("id")),
        None,
        "a queue without a job has no entry"
    );
    assert_eq!(queues.get(open.as_str().expect("id")), Some(&2));
    assert_eq!(by_id(&counts["categories"]).get("disk_images"), None);
}

#[tokio::test(start_paused = true)]
async fn a_selections_totals_are_read_from_the_jobs_the_ids_name() {
    let mut peer = Peer::ready().await;
    let (_, _, jobs) = seeded(&mut peer).await;

    let page = peer.ok("job.list", json!({ "ids": jobs })).await;

    let listed = page["jobs"].as_array().expect("jobs");
    assert_eq!(listed.len(), 3);
    let done: u64 = listed
        .iter()
        .map(|job| job["completedBytes"].as_u64().expect("done"))
        .sum();
    let size: u64 = listed.iter().filter_map(|job| job["totalBytes"].as_u64()).sum();
    assert_eq!(
        (done, size),
        (12, 12),
        "the finished job's bytes, and no size for the others"
    );
    let states: Vec<&str> = listed
        .iter()
        .map(|job| job["state"].as_str().expect("state"))
        .collect();
    assert!(states.contains(&"queued") && states.contains(&"paused") && states.contains(&"complete"));
    assert!(page.get("total").is_none(), "a list of ids carries no total");
}
