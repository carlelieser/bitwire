//! Categories on the wire: on job views, set by `job.add` (shared and per
//! entry) and `job.update`, a `job.list` and command filter, the settings
//! that hold them, and refusals that name the field and where it is.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL};

const FILM: &str = "https://example.com/film.mkv";
const BOOK: &str = "https://example.com/book.epub";

/// A peer whose default queue is paused, so jobs stay as they were added.
async fn held() -> Peer {
    let mut peer = Peer::ready().await;
    for url in [URL, FILM, BOOK] {
        peer.serve(url, b"twelve bytes");
    }
    let queue = peer.ok("queue.list", json!({})).await["queues"][0]["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    peer
}

fn categories(added: &Value) -> Vec<(Value, Value)> {
    let jobs = added["jobs"].as_array().expect("jobs");
    jobs.iter()
        .map(|job| (job["category"].clone(), job["isCategoryChosen"].clone()))
        .collect()
}

async fn refused(peer: &mut Peer, method: &str, params: Value) -> Value {
    let error = peer.call(method, params).await.error.expect("refused");
    assert_eq!(error.code, 1104, "{method}");
    error.data
}

#[tokio::test(start_paused = true)]
async fn job_add_takes_a_shared_category_and_an_entrys_own() {
    let mut peer = held().await;
    let inputs = json!([FILM, { "input": BOOK, "category": "archives" }]);

    let shared = peer
        .ok(
            "job.add",
            json!({ "inputs": inputs, "options": { "category": "documents" } }),
        )
        .await;
    let by_name = peer.ok("job.add", json!({ "inputs": [URL] })).await;

    let chosen = |id: &str| (json!(id), json!(true));
    assert_eq!(categories(&shared), vec![chosen("documents"), chosen("archives")]);
    assert_eq!(categories(&by_name), vec![(json!("other"), json!(false))]);
}

/// Each call given the unknown category `films`, and where it was given.
fn unknown_categories(id: &Value) -> [(&'static str, Value, &'static str); 7] {
    [
        (
            "job.add",
            json!({ "inputs": [URL], "options": { "category": "films" } }),
            "options.category",
        ),
        (
            "job.add",
            json!({ "inputs": [URL, { "input": BOOK, "category": "films" }] }),
            "inputs[1].category",
        ),
        (
            "job.previewNames",
            json!({ "inputs": [{ "input": URL }], "options": { "category": "films" } }),
            "options.category",
        ),
        (
            "job.previewNames",
            json!({ "inputs": [{ "input": URL }, { "input": BOOK, "category": "films" }] }),
            "inputs[1].category",
        ),
        ("job.update", json!({ "id": id, "category": "films" }), "category"),
        ("job.list", json!({ "category": "films" }), "category"),
        (
            "job.pause",
            json!({ "filter": { "category": "films" } }),
            "filter.category",
        ),
    ]
}

#[tokio::test(start_paused = true)]
async fn an_unknown_category_is_refused_where_it_was_given() {
    let mut peer = held().await;
    let id = peer.ok("job.add", json!({ "inputs": [FILM] })).await["jobs"][0]["id"].clone();
    let cases = unknown_categories(&id);

    for (method, params, path) in cases {
        let data = refused(&mut peer, method, params).await;
        assert_eq!(
            data,
            json!({ "kind": "invalid_input", "field": "category", "path": path })
        );
    }
    let listed = peer.ok("job.list", json!({})).await;
    assert_eq!(
        listed["jobs"].as_array().map(Vec::len),
        Some(1),
        "nothing was added"
    );
}

#[tokio::test(start_paused = true)]
async fn job_update_sets_a_category_and_null_hands_it_back() {
    let mut peer = held().await;
    let id = peer.ok("job.add", json!({ "inputs": [FILM] })).await["jobs"][0]["id"].clone();
    peer.ok("events.subscribe", json!({ "kinds": ["job.updated"] }))
        .await;

    let set = peer
        .ok("job.update", json!({ "id": id, "category": "audio" }))
        .await;
    let event = peer.notification_named("job.updated").await;
    let back = peer.ok("job.update", json!({ "id": id, "category": null })).await;

    assert_eq!(
        (&set["category"], &set["isCategoryChosen"]),
        (&json!("audio"), &json!(true))
    );
    assert_eq!(event["job"]["category"], json!("audio"));
    assert_eq!(
        (&back["category"], &back["isCategoryChosen"]),
        (&json!("video"), &json!(false))
    );
}

#[tokio::test(start_paused = true)]
async fn job_list_and_command_filters_pick_a_category() {
    let mut peer = held().await;
    peer.ok("job.add", json!({ "inputs": [FILM, BOOK] })).await;

    let listed = peer.ok("job.list", json!({ "category": "documents" })).await;
    let removed = peer
        .ok("job.remove", json!({ "filter": { "category": "video" } }))
        .await;

    let names: Vec<&Value> = listed["jobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .map(|job| &job["name"])
        .collect();
    assert_eq!(names, vec![&json!("book.epub")]);
    assert_eq!(removed["removed"].as_array().map(Vec::len), Some(1));
}

#[tokio::test(start_paused = true)]
async fn a_removal_by_an_unknown_or_empty_category_is_refused_not_read_as_every_job() {
    let mut peer = held().await;
    peer.ok("job.add", json!({ "inputs": [FILM, BOOK] })).await;

    for category in ["films", ""] {
        let params = json!({ "filter": { "category": category } });
        let data = refused(&mut peer, "job.remove", params).await;
        assert_eq!(
            data,
            json!({ "kind": "invalid_input", "field": "category", "path": "filter.category" }),
            "{category:?}"
        );
    }
    let listed = peer.ok("job.list", json!({})).await;
    assert_eq!(listed["jobs"].as_array().map(Vec::len), Some(2));
}

#[tokio::test(start_paused = true)]
async fn settings_show_the_categories_and_refuse_one_by_its_place() {
    let mut peer = held().await;

    let settings = peer.ok("settings.get", json!({})).await;
    let data = refused(
        &mut peer,
        "settings.patch",
        json!({ "categories.user": [{ "id": "Bad Id", "name": "Mine" }] }),
    )
    .await;

    assert_eq!(settings["storage.sort_by_category"], json!(false));
    let video = &settings["categories.builtin"][3];
    assert_eq!((&video["id"], &video["name"]), (&json!("video"), &json!("Video")));
    assert!(
        video["extensions"]
            .as_array()
            .expect("list")
            .contains(&json!("mkv"))
    );
    assert_eq!(settings["categories.user"], json!([]));
    assert_eq!(
        data,
        json!({ "kind": "invalid_input", "field": "categories.user", "path": "categories.user[0].id" })
    );
}
