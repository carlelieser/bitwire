//! Fail closed (NFR-S3, ARCHITECTURE §9.1): an engine that cannot make its
//! data folder, token or endpoint record owner-only does not start, and
//! leaves nothing after the step that failed; one open to others is made
//! owner-only, and another user's stops the start by its code. A data
//! folder given through a link is used by the folder it names, its
//! `config.toml` included: on every system the link's path is not the
//! folder's, so a step that took the link would show it.

use std::path::Path;
use std::sync::Arc;

use bw_core::paths;
use bw_engine::{Engine, EngineConfig, FolderRefusal, NoPolicy, StartError};

fn config(data_dir: &Path) -> EngineConfig {
    let mut config = EngineConfig::for_data_dir(data_dir.to_owned()).with_policy(Arc::new(NoPolicy));
    config.download_dir = data_dir.join("downloads");
    config
}

/// The path of the step that failed, or why the start was not that.
fn failed_step(started: Result<Engine, StartError>) -> Result<(&'static str, std::path::PathBuf), String> {
    match started {
        Err(StartError::Io { action, path, .. }) => Ok((action, path.full().to_path_buf())),
        Err(other) => Err(format!("refused for another reason: {other}")),
        Ok(_) => Err("started".to_owned()),
    }
}

#[tokio::test]
async fn a_data_folder_that_cannot_be_made_stops_the_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    std::fs::write(&data_dir, "").expect("a file where the folder goes");

    let started = Engine::start(config(&data_dir)).await;

    assert!(
        matches!(&started, Err(StartError::DataFolderNotMade { path, .. }) if path.full() == data_dir),
        "{:?}",
        started.err()
    );
}

/// A data folder made in a temporary folder, the path the engine is given,
/// and the folder's real path: on Unix the path given is a link of the
/// user's to it; on Windows, where a link needs a privilege, the folder.
fn linked_data_folder() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    std::fs::create_dir(&data_dir).expect("the data folder");
    #[cfg(unix)]
    let given = {
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&data_dir, &link).expect("a link to it");
        link
    };
    #[cfg(not(unix))]
    let given = data_dir.clone();
    let data_dir = std::fs::canonicalize(&data_dir).expect("the folder's real path");
    (dir, given, data_dir)
}

#[tokio::test]
async fn a_token_that_cannot_be_made_stops_the_start_before_it_listens() {
    let (_dir, link, data_dir) = linked_data_folder();
    std::fs::create_dir_all(paths::token(&data_dir)).expect("a folder where the token goes");

    let failed = failed_step(Engine::start(config(&link)).await);

    assert_eq!(failed, Ok(("write", paths::token(&data_dir))));
    assert!(
        !paths::endpoint_record(&data_dir).exists(),
        "an endpoint was recorded"
    );
}

#[tokio::test]
async fn an_endpoint_record_that_cannot_be_made_stops_the_start() {
    let (_dir, link, data_dir) = linked_data_folder();
    let record = paths::endpoint_record(&data_dir);
    std::fs::create_dir_all(&record).expect("a folder where the record goes");

    let failed = failed_step(Engine::start(config(&link)).await);

    assert_eq!(failed, Ok(("write", record)));
}

#[tokio::test]
async fn the_config_file_is_read_from_the_folder_the_link_names() {
    let (_dir, link, data_dir) = linked_data_folder();
    std::fs::write(paths::config_file(&data_dir), "not = [toml").expect("a config file");

    let started = Engine::start(config(&link)).await;

    let read = paths::config_file(&data_dir);
    assert!(
        matches!(&started, Err(StartError::ConfigFile(refusal)) if refusal.file.full() == read),
        "{:?}",
        started.err()
    );
}

/// A data folder of the user's, made open to others by an earlier Bitwire
/// or by hand, with `mode`.
#[cfg(unix)]
fn data_folder_with(mode: u32) -> (tempfile::TempDir, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    std::fs::create_dir(&data_dir).expect("an earlier data folder");
    std::fs::set_permissions(&data_dir, std::fs::Permissions::from_mode(mode)).expect("set its mode");
    (dir, data_dir)
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

#[cfg(unix)]
#[tokio::test]
async fn an_open_data_folder_is_made_owner_only_and_logged_once_without_its_path() {
    let (_dir, data_dir) = data_folder_with(0o755);

    let engine = Engine::start(config(&data_dir)).await.expect("start");
    let notice = engine.data_folder_notice();
    engine.shutdown().await;

    assert_eq!(mode(&data_dir), 0o700);
    assert_eq!(notice, Some("made its data folder private to this account"));
}

#[cfg(unix)]
#[tokio::test]
async fn an_owner_only_data_folder_is_left_as_it_is_and_nothing_is_logged() {
    let (_dir, data_dir) = data_folder_with(0o700);

    let engine = Engine::start(config(&data_dir)).await.expect("start");
    let notice = engine.data_folder_notice();
    engine.shutdown().await;

    assert_eq!(mode(&data_dir), 0o700);
    assert_eq!(notice, None);
}

/// A folder of another user's that exists: as root, one made in `dir` and
/// given to `nobody`; else `/usr`, root's. No test is skipped as root.
#[cfg(unix)]
fn foreign_folder(dir: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::MetadataExt;
    let made = tempfile::tempfile().expect("a file of this process's");
    if made.metadata().expect("its metadata").uid() != 0 {
        return "/usr".into();
    }
    let theirs = dir.join("theirs");
    std::fs::create_dir(&theirs).expect("a folder to give away");
    std::os::unix::fs::chown(&theirs, Some(65_534), Some(65_534)).expect("give it to nobody");
    theirs
}

#[cfg(unix)]
#[tokio::test]
async fn another_users_data_folder_stops_the_start_by_its_code() {
    let dir = tempfile::tempdir().expect("temp dir");
    let theirs = foreign_folder(dir.path());

    let started = Engine::start(config(&theirs)).await;

    let Err(error) = started else {
        panic!("started in another user's folder");
    };
    assert!(
        matches!(
            &error,
            StartError::DataFolder {
                refusal: FolderRefusal::ForeignOwner,
                ..
            }
        ),
        "{error}"
    );
    assert_eq!(error.exit_code(), bw_core::exit::DATA_FOLDER_FOREIGN);
}

/// Anyone may write in it, whatever its group: whether a group is the
/// account's own private one depends on the account (bw-private's `modes`).
#[cfg(unix)]
#[tokio::test]
async fn a_data_folder_others_could_write_in_stops_the_start_and_is_left_as_it_is() {
    let (_dir, data_dir) = data_folder_with(0o707);

    let started = Engine::start(config(&data_dir)).await;

    let Err(error) = started else {
        panic!("started in a folder others could fill");
    };
    assert_eq!(error.exit_code(), bw_core::exit::OTHERS_CAN_CHANGE, "{error}");
    assert_eq!(mode(&data_dir), 0o707);
}

/// A fresh account whose umask is `002`, as one with its own group
/// commonly has (Fedora, Ubuntu): the folders missing above the data
/// folder are made `0755`, not open to that group, so the start does not
/// refuse them. The umask is this test's process's own (CONTRIBUTING).
#[cfg(unix)]
#[tokio::test]
async fn a_fresh_account_under_umask_002_starts() {
    use rustix::fs::Mode;
    let dir = tempfile::tempdir().expect("temp dir");
    let local = dir.path().join(".local");
    let data_dir = local.join("share").join("bitwire");
    let earlier = rustix::process::umask(Mode::from_raw_mode(0o002));

    let started = Engine::start(config(&data_dir)).await;

    rustix::process::umask(earlier);
    let engine = started.expect("a fresh account starts");
    engine.shutdown().await;
    assert_eq!(mode(&local), 0o755);
    assert_eq!(mode(&local.join("share")), 0o755);
    assert_eq!(mode(&data_dir), 0o700);
}
