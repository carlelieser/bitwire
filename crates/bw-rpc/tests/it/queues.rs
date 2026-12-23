mod support;

use bw_core::api::ErrorKind;
use serde_json::{Value, json};
use support::{Peer, URL, folder};

fn error_kind(response: &bw_core::api::Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

async fn create(peer: &mut Peer, name: &str) -> Value {
    peer.ok("queue.create", json!({ "name": name, "maxActive": 2 }))
        .await
}

#[tokio::test(start_paused = true)]
async fn queues_are_created_changed_and_listed_default_first() {
    let mut peer = Peer::ready().await;
    peer.ok("events.subscribe", json!({ "kinds": ["queue.changed"] }))
        .await;
    let nightly = folder().join("nightly").display().to_string();

    let created = peer
        .ok(
            "queue.create",
            json!({ "name": "Nightly", "maxActive": 2, "directory": nightly }),
        )
        .await;
    let changed = peer.notification_named("queue.changed").await;
    assert_eq!(changed["queue"], created);

    let id = created["id"].clone();
    let updated = peer
        .ok(
            "queue.update",
            json!({ "id": id, "maxActive": 4, "directory": null }),
        )
        .await;
    assert_eq!(updated["maxActive"], 4);
    assert_eq!(updated["name"], "Nightly");
    assert!(updated.get("directory").is_none(), "null clears the folder");

    let listed = peer.ok("queue.list", json!(null)).await;
    let queues = listed["queues"].as_array().expect("queues");
    assert_eq!(queues.len(), 2);
    assert_eq!(queues[0]["isDefault"], true);
    assert_eq!(queues[1], updated);
}

#[tokio::test(start_paused = true)]
async fn jobs_move_between_queues_and_return_to_the_default_on_removal() {
    let mut peer = Peer::ready().await;
    let held = create(&mut peer, "Held").await;
    let held_id = held["id"].clone();
    peer.ok("queue.pause", json!({ "id": held_id })).await;
    let other = create(&mut peer, "Other").await;
    peer.serve(URL, b"body");

    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL], "options": { "queue": held_id } }),
        )
        .await;
    let job = &added["jobs"][0];
    assert_eq!(job["queue"], held_id);
    assert_eq!(job["state"], "queued", "a paused queue holds new jobs");

    let moved = peer
        .ok("job.move", json!({ "ids": [job["id"]], "queue": other["id"] }))
        .await;
    assert_eq!(moved["jobs"][0]["queue"], other["id"]);

    peer.ok("events.subscribe", json!({ "kinds": ["queue.changed"] }))
        .await;
    let removal = peer.call("queue.remove", json!({ "id": other["id"] })).await;
    assert!(removal.error.is_none(), "{removal:?}");
    let removed = peer.notification_named("queue.changed").await;
    assert_eq!(removed["id"], other["id"]);
    assert!(removed.get("queue").is_none());
    let job = peer.ok("job.get", json!({ "id": job["id"] })).await;
    let listed = peer.ok("queue.list", json!(null)).await;
    assert_eq!(job["queue"], listed["queues"][0]["id"]);
}

#[tokio::test(start_paused = true)]
async fn queues_move_among_the_user_queues_and_list_in_that_order() {
    let mut peer = Peer::ready().await;
    let first = create(&mut peer, "First").await;
    let second = create(&mut peer, "Second").await;
    peer.ok("events.subscribe", json!({ "kinds": ["queue.changed"] }))
        .await;

    let moved = peer
        .ok("queue.move", json!({ "id": second["id"], "before": first["id"] }))
        .await;
    let names = |listed: &Value| -> Vec<Value> {
        let queues = listed["queues"].as_array().expect("queues");
        queues.iter().map(|queue| queue["name"].clone()).collect()
    };
    assert_eq!(names(&moved), [json!("Default"), json!("Second"), json!("First")]);
    let changed = peer.notification_named("queue.changed").await;
    assert!(changed["queue"]["name"].is_string(), "{changed}");
    assert_eq!(names(&peer.ok("queue.list", json!(null)).await), names(&moved));

    let moved = peer
        .ok("queue.move", json!({ "id": second["id"], "to": "bottom" }))
        .await;
    assert_eq!(names(&moved), [json!("Default"), json!("First"), json!("Second")]);
}

#[tokio::test(start_paused = true)]
async fn bad_queue_calls_are_refused_with_their_kind() {
    let mut peer = Peer::ready().await;
    let listed = peer.ok("queue.list", json!(null)).await;
    let default = listed["queues"][0]["id"].clone();
    let unknown = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

    let cases = [
        ("queue.remove", json!({ "id": default }), ErrorKind::InvalidInput),
        ("queue.pause", json!({ "id": unknown }), ErrorKind::NotFound),
        (
            "queue.pause",
            json!({ "id": "not an id" }),
            ErrorKind::InvalidParams,
        ),
        (
            "queue.create",
            json!({ "name": "", "maxActive": 1 }),
            ErrorKind::InvalidInput,
        ),
        (
            "job.add",
            json!({ "inputs": [URL], "options": { "queue": unknown } }),
            ErrorKind::NotFound,
        ),
        (
            "queue.move",
            json!({ "id": default, "to": "bottom" }),
            ErrorKind::InvalidInput,
        ),
        (
            "queue.move",
            json!({ "id": unknown, "to": "top" }),
            ErrorKind::NotFound,
        ),
        ("queue.move", json!({ "id": unknown }), ErrorKind::InvalidParams),
    ];
    for (method, params, kind) in cases {
        let refused = peer.call(method, params.clone()).await;
        assert_eq!(error_kind(&refused), Some(kind), "{method} {params}");
    }
}
