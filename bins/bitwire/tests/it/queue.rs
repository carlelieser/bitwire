//! `bitwire queue` names its queue by name, in either case, prints one line
//! per change, and `--json` prints each method's result as sent.

use std::sync::Arc;

use bw_core::api::{ErrorKind, Request, RpcError};
use serde_json::{Value, json};

use crate::support::library::{Held, Override, default_queue, night_queue};
use crate::support::schema::violations_of_result;

/// The two queues the fake holds, as `queue.list` answers them.
const TABLE: &str = "\
NAME     AT ONCE      LIMIT  FOLDER  STATE
Default        3  unlimited  -       -
night          3  1.0 MiB/s  -       -
";

fn held() -> Held {
    Held::start(Vec::new(), 100)
}

fn view(name: &str, is_default: bool) -> Value {
    json!({
        "id": if is_default { default_queue() } else { night_queue() },
        "name": name,
        "maxActive": 3,
        "isPaused": false,
        "isDefault": is_default,
    })
}

fn made(method: &'static str, answer: Value) -> Override {
    Arc::new(move |request: &Request| (request.method == method).then(|| Ok(answer.clone())))
}

fn refused(method: &'static str, message: &'static str) -> Override {
    Arc::new(move |request: &Request| {
        (request.method == method).then(|| Err(RpcError::new(ErrorKind::InvalidInput, message)))
    })
}

#[tokio::test]
async fn queues_ls_prints_a_table_with_the_default_first() {
    let held = held();

    let bare = held.bitwire(&["queue"]).await;
    let asked = held.bitwire(&["queue", "ls"]).await;

    assert_eq!((bare.code, bare.out.as_str(), bare.err.as_str()), (0, TABLE, ""));
    assert_eq!(asked.out, TABLE);
}

#[tokio::test]
async fn ls_json_prints_the_queue_list_result() {
    let held = held();

    let ran = held.bitwire(&["queue", "ls", "--json"]).await;

    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(
        violations_of_result("queue.list", &document),
        Vec::<String>::new()
    );
    assert_eq!(document["queues"][0]["name"], "Default");
    assert_eq!(document["queues"][1]["downloadLimit"], 1_048_576);
}

#[tokio::test]
async fn pause_and_resume_hold_and_release_the_queue() {
    let held = Held::answering(Vec::new(), 100, made("queue.pause", view("night", false)));
    let paused = held.bitwire(&["queue", "pause", "NIGHT"]).await;

    assert_eq!((paused.code, paused.out.as_str()), (0, "Paused night\n"));
    assert_eq!(
        held.seen.params_of("queue.pause"),
        [json!({ "id": night_queue() })]
    );
}

#[tokio::test]
async fn resume_prints_its_own_word() {
    let held = Held::answering(Vec::new(), 100, made("queue.resume", view("night", false)));

    let ran = held.bitwire(&["queue", "resume", "night"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Resumed night\n"));
    assert_eq!(
        held.seen.params_of("queue.resume"),
        [json!({ "id": night_queue() })]
    );
}

#[tokio::test]
async fn a_queue_that_does_not_exist_exits_2() {
    let held = held();

    let ran = held.bitwire(&["queue", "pause", "nowhere"]).await;

    assert_eq!(ran.code, 2);
    assert_eq!(
        ran.err,
        "error: no queue named nowhere\nhint: run 'bitwire queue ls' to list them.\n"
    );
}

#[tokio::test]
async fn create_sends_the_name_the_at_once_and_the_folder() {
    let held = Held::answering(Vec::new(), 100, made("queue.create", view("night", false)));

    let ran = held
        .bitwire(&[
            "queue",
            "create",
            "night",
            "--at-once",
            "2",
            "--dir",
            "/tmp/night",
        ])
        .await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Created night\n"));
    assert_eq!(
        held.seen.params_of("queue.create"),
        [json!({ "name": "night", "maxActive": 2, "directory": "/tmp/night" })]
    );
}

#[tokio::test]
async fn create_runs_three_at_once_by_default() {
    let held = Held::answering(Vec::new(), 100, made("queue.create", view("night", false)));

    let ran = held.bitwire(&["queue", "create", "night"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Created night\n"));
    assert_eq!(
        held.seen.params_of("queue.create"),
        [json!({ "name": "night", "maxActive": 3 })]
    );
}

#[tokio::test]
async fn a_name_another_queue_holds_is_refused_with_the_engines_words() {
    let held = Held::answering(
        Vec::new(),
        100,
        refused("queue.create", "a queue named night exists"),
    );

    let ran = held.bitwire(&["queue", "create", "night"]).await;

    assert_eq!(ran.code, 2);
    assert_eq!(ran.err, "error: a queue named night exists\n");
}

#[tokio::test]
async fn set_renames_and_recounts() {
    let renamed = Arc::new(|request: &Request| {
        if request.method != "queue.update" {
            return None;
        }
        let params = &request.params;
        let name = params["name"].as_str().unwrap_or("night");
        let max_active = params["maxActive"].as_u64().unwrap_or(3);
        Some(Ok(json!({
            "id": params["id"], "name": name, "maxActive": max_active,
            "isPaused": false, "isDefault": false,
        })))
    });
    let held = Held::answering(Vec::new(), 100, renamed);

    let ran = held
        .bitwire(&["queue", "set", "night", "--name", "Two", "--at-once", "5"])
        .await;

    assert_eq!(ran.out, "Renamed night to Two\nSet Two to 5 at once\n");
    assert_eq!(
        held.seen.params_of("queue.update"),
        [json!({ "id": night_queue(), "name": "Two", "maxActive": 5 })]
    );
}

#[tokio::test]
async fn set_with_an_empty_dir_clears_the_folder() {
    let held = Held::answering(Vec::new(), 100, made("queue.update", view("night", false)));

    let ran = held.bitwire(&["queue", "set", "night", "--dir", ""]).await;

    assert_eq!(ran.out, "Set night's folder to the default one\n");
    assert_eq!(
        held.seen.params_of("queue.update"),
        [json!({ "id": night_queue(), "directory": null })]
    );
}

#[tokio::test]
async fn set_without_a_change_is_a_usage_error() {
    let held = held();

    let ran = held.bitwire(&["queue", "set", "night"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert!(
        held.seen.params_of("queue.list").is_empty(),
        "the engine was asked"
    );
}

#[tokio::test]
async fn move_places_the_queue_among_the_others() {
    let held = Held::answering(
        Vec::new(),
        100,
        made(
            "queue.move",
            json!({ "queues": [view("Default", true), view("night", false)] }),
        ),
    );

    let last = held.bitwire(&["queue", "move", "night", "--last"]).await;
    let first = held.bitwire(&["queue", "move", "night", "--first"]).await;
    let before = held
        .bitwire(&["queue", "move", "night", "--before", "Default"])
        .await;

    assert_eq!((last.code, last.out.as_str()), (0, "Moved night\n"));
    assert_eq!(first.out, "Moved night\n");
    assert_eq!(before.out, "Moved night\n");
    assert_eq!(
        held.seen.params_of("queue.move"),
        [
            json!({ "id": night_queue(), "to": "bottom" }),
            json!({ "id": night_queue(), "to": "top" }),
            json!({ "id": night_queue(), "before": default_queue() }),
        ]
    );
}

#[tokio::test]
async fn move_before_a_queue_that_does_not_exist_exits_2() {
    let held = held();

    let ran = held
        .bitwire(&["queue", "move", "night", "--before", "nowhere"])
        .await;

    assert_eq!(ran.code, 2);
    assert_eq!(
        ran.err,
        "error: no queue named nowhere\nhint: run 'bitwire queue ls' to list them.\n"
    );
}

#[tokio::test]
async fn rm_off_a_terminal_refuses_without_yes() {
    let held = held();

    let ran = held.bitwire(&["queue", "rm", "night"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(ran.err, "error: refusing to delete a queue without --yes\n");
    assert!(
        held.seen.params_of("queue.list").is_empty(),
        "the engine was asked"
    );
}

#[tokio::test]
async fn rm_with_yes_deletes_and_prints() {
    let held = Held::answering(Vec::new(), 100, made("queue.remove", Value::Null));

    let ran = held.bitwire(&["queue", "rm", "night", "--yes"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Deleted night\n"));
    assert_eq!(
        held.seen.params_of("queue.remove"),
        [json!({ "id": night_queue() })]
    );
}

#[tokio::test]
async fn rm_of_the_default_queue_is_refused() {
    let held = held();

    let ran = held.bitwire(&["queue", "rm", "Default", "--yes"]).await;

    assert_eq!(ran.code, 2);
    assert_eq!(ran.err, "error: the default queue cannot be removed\n");
    assert!(
        held.seen.params_of("queue.remove").is_empty(),
        "the engine was asked"
    );
}

#[tokio::test]
async fn rm_asks_and_no_keeps_the_queue() {
    let held = held();

    let ran = held.bitwire_asked(&["queue", "rm", "night"], "n\n").await;

    assert_eq!(ran.code, 0);
    assert_eq!(
        ran.err,
        "Delete queue night? Its downloads move to the Default queue. [y/N] Nothing deleted.\n"
    );
    assert!(
        held.seen.params_of("queue.remove").is_empty(),
        "the engine was asked"
    );
}

#[tokio::test]
async fn rm_asks_and_yes_deletes() {
    let held = Held::answering(Vec::new(), 100, made("queue.remove", Value::Null));

    let ran = held.bitwire_asked(&["queue", "rm", "night"], "y\n").await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Deleted night\n"));
    assert!(
        ran.err
            .starts_with("Delete queue night? Its downloads move to the Default queue. [y/N] ")
    );
}

#[tokio::test]
async fn json_prints_each_methods_result_as_sent() {
    let held = Held::answering(Vec::new(), 100, made("queue.create", view("night", false)));

    let created = held.bitwire(&["queue", "create", "night", "--json"]).await;
    let removed = Held::answering(Vec::new(), 100, made("queue.remove", Value::Null))
        .bitwire(&["queue", "rm", "night", "--yes", "--json"])
        .await;

    let document: Value = serde_json::from_str(&created.out).expect("JSON");
    assert_eq!(
        violations_of_result("queue.create", &document),
        Vec::<String>::new()
    );
    assert_eq!((removed.code, removed.out.as_str()), (0, "null\n"));
}
