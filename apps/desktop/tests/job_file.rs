//! Which job files the window may open or reveal.

use bitwire_desktop::job_file::existing;
use bw_core::api::job::JobView;
use serde_json::json;

fn job(state: &str, directory: &str) -> JobView {
    serde_json::from_value(fields(state, directory)).expect("a job")
}

fn fields(state: &str, directory: &str) -> serde_json::Value {
    json!({
        "id": "a", "queue": "main", "name": "a.zip", "input": "https://example.com/a",
        "state": state, "completedBytes": 0, "createdAt": 1, "conflict": "rename", "directory": directory,
        "category": "other", "isCategoryChosen": false,
    })
}

#[test]
fn a_finished_job_gives_its_file() {
    let folder = tempfile::tempdir().expect("folder");
    std::fs::write(folder.path().join("a.zip"), b"x").expect("file");
    let file = existing(&job("complete", &folder.path().display().to_string())).expect("found");
    assert_eq!(file, folder.path().join("a.zip"));
}

#[test]
fn a_moved_file_is_reported_by_name() {
    let folder = tempfile::tempdir().expect("folder");
    let cause = existing(&job("complete", &folder.path().display().to_string())).expect_err("gone");
    assert_eq!(cause, "\"a.zip\" was moved or deleted.");
}

#[test]
fn an_unfinished_job_has_no_file_to_open() {
    let folder = tempfile::tempdir().expect("folder");
    std::fs::write(folder.path().join("a.zip"), b"partial").expect("file");
    assert!(existing(&job("active", &folder.path().display().to_string())).is_err());
}

#[test]
fn a_file_another_job_replaced_is_not_this_jobs_to_open() {
    let folder = tempfile::tempdir().expect("folder");
    std::fs::write(folder.path().join("a.zip"), b"theirs").expect("file");
    let mut fields = fields("complete", &folder.path().display().to_string());
    fields["fileReplaced"] = json!(true);
    let job: JobView = serde_json::from_value(fields).expect("a job");

    assert!(existing(&job).is_err());
}
