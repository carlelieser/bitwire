//! Files and folders whose bytes are not UTF-8 (#450, #457): a settings
//! file is refused at its first bad byte, and a data folder whose path is
//! not valid Unicode is refused before anything is made, since no text of
//! it names the same folder. Neither says any of what it refused.

#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_core::exit::{self, Refusal};
use bw_engine::{Engine, EngineConfig, NoPolicy, StartError};

async fn refused_start(config: EngineConfig) -> StartError {
    match Engine::start(config).await {
        Ok(engine) => {
            engine.shutdown().await;
            panic!("the engine started");
        }
        Err(error) => error,
    }
}

fn config(data: &Path, settings: &Path) -> EngineConfig {
    let mut config =
        EngineConfig::for_folders(data.to_owned(), settings.to_owned()).with_policy(Arc::new(NoPolicy));
    config.download_dir = data.join("downloads");
    config
}

#[tokio::test]
async fn a_settings_file_that_is_not_utf8_is_refused_at_its_first_bad_byte() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("temp dir");
    let (data, settings) = (dir.path().join("data"), dir.path().join("settings"));
    std::fs::create_dir(&settings).expect("the settings folder");
    let file = settings.join("config.toml");
    std::fs::write(&file, b"[connections]\nper_job = \xff3\n").expect("the settings file");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("its mode");

    let error = refused_start(config(&data, &settings)).await;

    let refused = error.refused();
    assert_eq!(refused.kind, Some(Refusal::InvalidConfigFile), "{error:?}");
    assert_eq!(error.exit_code(), exit::INVALID_SETTINGS);
    assert!(
        refused.reason.ends_with("line 2, column 11: not UTF-8"),
        "{}",
        refused.reason
    );
    for shown in [error.to_string(), refused.line(), format!("{error:?}")] {
        assert!(!shown.contains("per_job"), "the file is quoted: {shown}");
    }
}

/// A data folder, not yet made, whose name holds the byte `0xff`, under a
/// folder of its own that holds nothing else.
fn unreadable_name() -> (tempfile::TempDir, PathBuf) {
    let parent = tempfile::tempdir().expect("temp dir");
    let data = parent.path().join(OsStr::from_bytes(b"data-\xff"));
    (parent, data)
}

#[tokio::test]
async fn a_data_folder_whose_path_is_not_unicode_is_refused_before_anything_is_made() {
    let (parent, data) = unreadable_name();
    let config = EngineConfig::for_data_dir(data.clone()).with_policy(Arc::new(NoPolicy));

    let error = refused_start(config).await;

    assert_eq!(error.exit_code(), exit::DATA_FOLDER_PATH_NOT_UNICODE, "{error:?}");
    assert_eq!(error.refused().kind, Some(Refusal::DataFolderPathNotUnicode));
    assert!(!data.exists(), "made the folder");
    let beside: Vec<_> = std::fs::read_dir(parent.path()).expect("read").collect();
    assert!(beside.is_empty(), "made {beside:?} beside it");
}

#[tokio::test]
async fn that_refusal_names_no_path_on_any_stream_and_is_worded_by_product() {
    let (parent, data) = unreadable_name();
    let config = EngineConfig::for_data_dir(data).with_policy(Arc::new(NoPolicy));

    let error = refused_start(config).await;

    let parent = parent.path().display().to_string();
    let forms = [
        error.to_string(),
        error.for_stderr(false),
        error.for_stderr(true),
        error.refused().line(),
        format!("{error:?}"),
    ];
    for form in &forms {
        assert!(!form.contains(&parent), "names a path: {form}");
        assert!(!form.contains('\u{fffd}'), "holds a lossy copy: {form}");
    }
    assert_eq!(
        error.for_stderr(true),
        "Bitwire didn't start because the name of its data folder, or of a folder on the way to it, has characters Bitwire can't read. Rename that folder, or choose another data folder."
    );
}
