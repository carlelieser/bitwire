//! Fail closed (NFR-S3, ARCHITECTURE §9.1): an engine that cannot make its
//! data folder, token or endpoint record owner-only does not start, and
//! leaves nothing after the step that failed; one open to others is made
//! owner-only, and a refused one is worded as the Product owner gave it.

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
        Err(StartError::Io { action, path, .. }) => Ok((action, path)),
        Err(other) => Err(format!("refused for another reason: {other}")),
        Ok(_) => Err("started".to_owned()),
    }
}

#[tokio::test]
async fn a_data_folder_that_cannot_be_made_stops_the_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    std::fs::write(&data_dir, "").expect("a file where the folder goes");

    let failed = failed_step(Engine::start(config(&data_dir)).await);

    assert_eq!(failed, Ok(("create", data_dir)));
}

#[tokio::test]
async fn a_token_that_cannot_be_made_stops_the_start_before_it_listens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    std::fs::create_dir_all(paths::token(&data_dir)).expect("a folder where the token goes");

    let failed = failed_step(Engine::start(config(&data_dir)).await);

    assert_eq!(failed, Ok(("write", paths::token(&data_dir))));
    assert!(
        !paths::endpoint_record(&data_dir).exists(),
        "an endpoint was recorded"
    );
}

#[tokio::test]
async fn an_endpoint_record_that_cannot_be_made_stops_the_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let record = paths::endpoint_record(&data_dir);
    std::fs::create_dir_all(&record).expect("a folder where the record goes");

    let failed = failed_step(Engine::start(config(&data_dir)).await);

    assert_eq!(failed, Ok(("write", record)));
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

#[test]
fn a_refused_data_folder_is_worded_with_its_path() {
    let refused = |refusal| {
        StartError::DataFolder {
            path: std::path::PathBuf::from("/home/me/.local/share/bitwire"),
            refusal,
        }
        .to_string()
    };
    let denied = std::io::Error::from_raw_os_error(13);

    assert_eq!(
        refused(FolderRefusal::ForeignOwner),
        "Bitwire can't use its data folder, /home/me/.local/share/bitwire, because it belongs to another user of this computer."
    );
    assert_eq!(
        refused(FolderRefusal::NotPrivate(std::io::Error::from_raw_os_error(13))),
        format!(
            "Bitwire didn't start because it couldn't make its data folder, /home/me/.local/share/bitwire, private to your account: {denied}."
        )
    );
    assert_eq!(
        refused(FolderRefusal::NotKept),
        "Bitwire didn't start because its data folder, /home/me/.local/share/bitwire, is on a drive that can't keep it private to your account. Choose a folder on another drive."
    );
}
