//! The unseen failures kept across a restart.

use std::collections::HashSet;
use std::path::PathBuf;

use bitwire_desktop::tray::face::{DOWNLOADING_VIEW, FAILED_VIEW};
use bitwire_desktop::tray::jobs::Jobs;
use bitwire_desktop::tray::unseen::{FILE_NAME, Store, is_seen_now};
use bw_core::api::job::JobView;
use serde_json::json;
use tempfile::TempDir;

fn ids(list: &[&str]) -> HashSet<String> {
    list.iter().map(|id| (*id).to_owned()).collect()
}

fn path_in(folder: &TempDir) -> PathBuf {
    folder.path().join(FILE_NAME)
}

fn job(id: &str, state: &str) -> JobView {
    serde_json::from_value(json!({
        "id": id, "queue": "main", "name": format!("{id}.zip"), "input": "https://example.com/a",
        "state": state, "completedBytes": 0, "createdAt": 1, "conflict": "rename", "directory": "/downloads",
        "category": "other", "isCategoryChosen": false,
    }))
    .expect("job")
}

#[test]
fn unseen_ids_come_back_after_a_restart() {
    let folder = crate::support::data_folder();
    let mut first = Store::open_in(folder.path()).store;
    first.save_if_changed(&ids(&["a", "b"])).unwrap();

    let second = Store::open_in(folder.path());

    assert_eq!(second.ids, ids(&["a", "b"]));
    assert_eq!(second.problem, None);
}

#[test]
fn a_restart_counts_failures_that_were_never_seen() {
    let folder = crate::support::data_folder();
    let mut store = Store::open_in(folder.path()).store;
    store.save_if_changed(&ids(&["a"])).unwrap();

    let mut jobs = Jobs::default();
    jobs.restore_unseen(Store::open_in(folder.path()).ids);
    jobs.load(vec![job("a", "failed")]);

    assert_eq!(jobs.unseen_failures(), 1);
}

#[test]
fn ids_of_jobs_that_are_gone_or_not_failed_are_dropped_on_first_load() {
    let mut jobs = Jobs::default();
    jobs.restore_unseen(ids(&["gone", "retried", "failed"]));

    jobs.load(vec![job("retried", "active"), job("failed", "failed")]);

    assert_eq!(jobs.unseen_ids(), &ids(&["failed"]));
}

#[test]
fn seen_failures_are_removed_from_the_stored_set() {
    let folder = crate::support::data_folder();
    let mut store = Store::open_in(folder.path()).store;
    let mut jobs = Jobs::default();
    jobs.restore_unseen(ids(&["a"]));
    jobs.load(vec![job("a", "failed")]);
    store.save_if_changed(jobs.unseen_ids()).unwrap();

    jobs.mark_seen();
    store.save_if_changed(jobs.unseen_ids()).unwrap();

    assert!(Store::open_in(folder.path()).ids.is_empty());
}

#[test]
fn failures_are_seen_only_while_the_focused_window_shows_the_failed_view() {
    assert!(is_seen_now(true, Some(FAILED_VIEW)));
    assert!(!is_seen_now(false, Some(FAILED_VIEW)));
    assert!(!is_seen_now(true, Some(DOWNLOADING_VIEW)));
    assert!(!is_seen_now(true, Some("all")));
    assert!(!is_seen_now(true, None));
}

#[test]
fn a_missing_file_starts_empty_without_a_problem() {
    let folder = crate::support::data_folder();

    let opened = Store::open_in(folder.path());

    assert!(opened.ids.is_empty());
    assert_eq!(opened.problem, None);
}

/// A file that can be neither read nor written anew says both (A-123,
/// review minor 18): before, the failed rewrite was dropped unsaid.
#[test]
fn a_file_that_cannot_be_written_anew_says_so() {
    let folder = crate::support::data_folder();
    let in_the_way = path_in(&folder);
    std::fs::create_dir(&in_the_way).unwrap();

    let opened = Store::open_in(folder.path());

    assert!(opened.problem.is_some());
    assert!(opened.unwritten.is_some());
}

#[test]
fn a_corrupt_file_starts_empty_is_reported_and_is_rewritten() {
    let folder = crate::support::data_folder();
    std::fs::write(path_in(&folder), "{ not json").unwrap();

    let opened = Store::open_in(folder.path());

    assert!(opened.ids.is_empty());
    assert_eq!(opened.problem, Some(std::io::ErrorKind::InvalidData));
    assert_eq!(opened.unwritten, None);
    assert!(Store::open_in(folder.path()).problem.is_none());
}

#[test]
fn nothing_is_written_when_the_set_did_not_change() {
    let folder = crate::support::data_folder();
    let mut store = Store::open_in(folder.path()).store;
    assert!(store.save_if_changed(&ids(&["a"])).unwrap());
    std::fs::remove_file(path_in(&folder)).unwrap();

    assert!(!store.save_if_changed(&ids(&["a"])).unwrap());

    assert!(!path_in(&folder).exists());
}

#[test]
fn the_file_holds_job_ids_and_no_temporary_file_is_left() {
    let folder = crate::support::data_folder();
    let mut store = Store::open_in(folder.path()).store;
    store.save_if_changed(&ids(&["a"])).unwrap();

    let text = std::fs::read_to_string(path_in(&folder)).unwrap();

    assert_eq!(text, r#"{"jobIds":["a"]}"#);
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}

/// The engine makes the data folder, owner-only; a shell started before
/// it never does (ARCHITECTURE §9.1), and keeps the set to write later.
#[test]
fn a_shell_started_before_the_engine_creates_no_folder() {
    let dir = crate::support::data_folder();
    let data_dir = dir.path().join("data");
    let mut store = Store::open_in(&data_dir).store;

    let written = store.save_if_changed(&ids(&["a"])).unwrap();

    assert!(!written);
    assert!(!data_dir.exists(), "the shell made the data folder");
}

#[test]
fn the_set_is_written_once_the_engine_has_made_the_folder() {
    let dir = crate::support::data_folder();
    let data_dir = dir.path().join("data");
    let mut store = Store::open_in(&data_dir).store;
    store.save_if_changed(&ids(&["a"])).unwrap();
    crate::support::make_data_folder(&data_dir);

    let written = store.save_if_changed(&ids(&["a"])).unwrap();

    assert!(written);
    assert_eq!(Store::open_in(&data_dir).ids, ids(&["a"]));
}

/// The shell writes only in a data folder it checked itself, and never
/// through a link planted there (#489); links anyone may make on Unix.
#[cfg(unix)]
mod unchecked {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use bitwire_desktop::tray::unseen::{FILE_NAME, Store};

    use super::ids;

    #[test]
    fn a_data_folder_others_can_write_in_is_neither_rewritten_nor_written() {
        let dir = crate::support::data_folder();
        let data_dir = dir.path().join("data");
        fs::create_dir(&data_dir).unwrap();
        fs::write(data_dir.join(FILE_NAME), "{ not json").unwrap();
        fs::set_permissions(&data_dir, fs::Permissions::from_mode(0o777)).unwrap();

        let mut store = Store::open_in(&data_dir).store;
        let written = store.save_if_changed(&ids(&["a"])).unwrap();

        assert!(!written);
        assert_eq!(
            fs::read_to_string(data_dir.join(FILE_NAME)).unwrap(),
            "{ not json"
        );
        assert_eq!(fs::read_dir(&data_dir).unwrap().count(), 1);
    }

    /// The engine's start makes such a folder owner-only; until it has,
    /// the shell writes nothing there, and writes once it has (#553).
    #[test]
    fn a_data_folder_others_may_read_is_written_only_once_the_engine_made_it_private() {
        let data = crate::support::data_folder();
        fs::write(data.path().join(FILE_NAME), "{ not json").unwrap();
        fs::set_permissions(data.path(), fs::Permissions::from_mode(0o755)).unwrap();
        let mut store = Store::open_in(data.path()).store;

        let before = store.save_if_changed(&ids(&["a"])).unwrap();
        let left = fs::read_to_string(data.path().join(FILE_NAME)).unwrap();
        fs::set_permissions(data.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let after = store.save_if_changed(&ids(&["a", "b"])).unwrap();

        assert!(!before, "written in a folder the engine would still repair");
        assert_eq!(left, "{ not json");
        assert!(after, "not written once the folder is private");
        assert_eq!(Store::open_in(data.path()).ids, ids(&["a", "b"]));
    }

    #[test]
    fn a_link_planted_at_the_temporary_file_is_never_followed() {
        let data = crate::support::data_folder();
        let elsewhere = crate::support::data_folder();
        let target = elsewhere.path().join("made");
        let planted = data.path().join(format!("{FILE_NAME}.tmp"));
        symlink(&target, &planted).unwrap();
        let mut store = Store::open_in(data.path()).store;

        let saved = store.save_if_changed(&ids(&["a"]));

        assert!(saved.is_err());
        assert!(!target.exists(), "written through the link");
        assert!(fs::symlink_metadata(&planted).unwrap().file_type().is_symlink());
    }
}
