//! A refused folder names the rule it broke in `data.rule` (ARCHITECTURE
//! §9.3, #400), wherever a folder is refused: the download folder, a
//! category's, a queue's, and a job's. A client words the refusal from the
//! rule, never from the engine's text.

use bw_testkit::fakes::MemoryStorage;
use serde_json::{Value, json};

use crate::support::{HANGING, Peer, URL, folder};

/// A full path on no system but the other one: `/x` is not one on Windows,
/// and `C:\x` is not one anywhere else.
fn full_on_the_other_system() -> &'static str {
    if cfg!(windows) { "/x" } else { r"C:\x" }
}

fn rule(name: &str) -> Value {
    json!({ "name": name })
}

fn locked() -> std::path::PathBuf {
    folder().join("locked")
}

fn a_file() -> std::path::PathBuf {
    folder().join("a-file.iso")
}

fn missing() -> std::path::PathBuf {
    folder().join("missing")
}

/// A peer whose disk holds the download folder, a read-only folder in it, and
/// a file in it.
async fn peer() -> Peer {
    let storage = MemoryStorage::default()
        .with_folder(folder())
        .with_read_only_folder(locked());
    storage.put_file(a_file(), b"data");
    Peer::ready_on(storage).await
}

/// The folders the engine finds unusable, and the rule each breaks.
fn unusable() -> Vec<(String, &'static str)> {
    let text = |path: std::path::PathBuf| path.display().to_string();
    vec![
        (text(missing()), "notFound"),
        (text(a_file()), "notADirectory"),
        (text(locked()), "notWritable"),
    ]
}

/// The folders that are no full path, and the rule they break.
fn not_full() -> Vec<(String, &'static str)> {
    vec![
        ("downloads".to_owned(), "notAbsolute"),
        (full_on_the_other_system().to_owned(), "notAbsolute"),
    ]
}

#[tokio::test(start_paused = true)]
async fn the_download_folder_names_its_rule() {
    let mut peer = peer().await;

    for (text, name) in unusable().into_iter().chain(not_full()) {
        let response = peer
            .call("settings.patch", json!({ "storage.default_dir": text }))
            .await;

        let error = response.error.expect("refused");
        assert_eq!(
            error.data,
            json!({
                "kind": "invalid_input",
                "field": "storage.default_dir",
                "path": "storage.default_dir",
                "rule": rule(name),
            }),
            "{text}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_category_folder_names_its_rule() {
    let mut peer = peer().await;

    for (text, name) in unusable().into_iter().chain(not_full()) {
        let params = json!({ "categories.user": [{
            "id": "isos", "name": "ISOs", "extensions": ["iso"], "folder": text
        }] });
        let response = peer.call("settings.patch", params).await;

        let error = response.error.expect("refused");
        assert_eq!(
            error.data,
            json!({
                "kind": "invalid_input",
                "field": "categories.user",
                "path": "categories.user[0].folder",
                "rule": rule(name),
            }),
            "{text}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_queue_folder_that_is_no_full_path_names_its_rule() {
    let mut peer = peer().await;
    let created = peer
        .ok("queue.create", json!({ "name": "Nightly", "maxActive": 2 }))
        .await;

    for (text, name) in not_full() {
        let create = peer
            .call(
                "queue.create",
                json!({ "name": "Other", "maxActive": 2, "directory": text }),
            )
            .await;
        let update = peer
            .call("queue.update", json!({ "id": created["id"], "directory": text }))
            .await;

        for response in [create, update] {
            let error = response.error.expect("refused");
            assert_eq!(
                error.data,
                json!({ "kind": "invalid_input", "field": "directory", "rule": rule(name) }),
                "{text}"
            );
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_adds_folder_that_is_no_full_path_names_its_rule() {
    let mut peer = peer().await;

    for (text, name) in not_full() {
        let params = json!({ "inputs": [URL], "options": { "directory": text } });
        let response = peer.call("job.add", params).await;

        let error = response.error.expect("refused");
        assert_eq!(
            error.data,
            json!({
                "kind": "invalid_input",
                "field": "directory",
                "path": "options.directory",
                "rule": rule(name),
            }),
            "{text}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_jobs_folder_that_is_no_full_path_names_its_rule() {
    names_the_rule_on_update(not_full()).await;
}

#[tokio::test(start_paused = true)]
async fn a_jobs_unusable_folder_names_its_rule_on_update() {
    // `missing()` is made by the move, as its folder above takes the job.
    let nowhere = std::env::temp_dir().join("bitwire-rpc-nowhere").join("new");
    let folders = vec![
        (a_file().display().to_string(), "notADirectory"),
        (locked().display().to_string(), "notWritable"),
        (nowhere.display().to_string(), "notFound"),
    ];
    names_the_rule_on_update(folders).await;
}

async fn names_the_rule_on_update(folders: Vec<(String, &'static str)>) {
    let mut peer = peer().await;
    let added = peer.ok("job.add", json!({ "inputs": [HANGING] })).await;
    let id = added["jobs"][0]["id"].clone();
    peer.ok("job.pause", json!({ "ids": [id] })).await;

    for (text, name) in folders {
        let response = peer
            .call("job.update", json!({ "id": id, "directory": text }))
            .await;

        let error = response.error.expect("refused");
        assert_eq!(
            error.data,
            json!({ "kind": "invalid_input", "field": "directory", "rule": rule(name) }),
            "{text}"
        );
    }
}
