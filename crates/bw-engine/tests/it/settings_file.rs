//! `config.toml` and the engine's own folders (A-167, #519): a settings
//! file others could change refuses the start by its part, with no path
//! off a terminal; one others may only read is made private; a folder
//! shared with other programs is never changed; and no folder is taken
//! relative to the engine's working folder.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_core::exit::{self, Refusal};
use bw_engine::{Engine, EngineConfig, NoPolicy, StartError};

fn config(data: &Path, settings: &Path) -> EngineConfig {
    let mut config =
        EngineConfig::for_folders(data.to_owned(), settings.to_owned()).with_policy(Arc::new(NoPolicy));
    config.download_dir = data.join("downloads");
    config
}

/// A data folder and a settings folder beside it, holding `config.toml`
/// with `mode`.
#[cfg(unix)]
fn folders(mode: u32) -> (tempfile::TempDir, PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("temp dir");
    let (data, settings) = (dir.path().join("data"), dir.path().join("settings"));
    std::fs::create_dir(&settings).expect("the settings folder");
    std::fs::set_permissions(&settings, std::fs::Permissions::from_mode(0o755)).expect("its mode");
    let file = settings.join("config.toml");
    std::fs::write(&file, "").expect("the settings file");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).expect("its mode");
    (dir, data, settings)
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

#[cfg(unix)]
#[tokio::test]
async fn a_settings_file_others_can_write_refuses_the_start_and_names_no_path_off_a_terminal() {
    let (_dir, data, settings) = folders(0o666);

    let Err(error) = Engine::start(config(&data, &settings)).await else {
        panic!("started");
    };

    let shown = settings.join("config.toml");
    assert_eq!(error.exit_code(), exit::OTHERS_CAN_CHANGE);
    let refused = error.refused();
    assert_eq!(
        (refused.kind, refused.target),
        (Some(Refusal::OthersCanChange), Some(exit::Target::Config))
    );
    assert_eq!(refused.part, Some(exit::Part::File));
    assert_eq!(
        error.for_stderr(false),
        "the settings file is refused (others_can_change): other people on this computer can change it"
    );
    assert!(
        !refused.line().contains(&*settings.to_string_lossy()),
        "{}",
        refused.line()
    );
    assert!(
        error
            .for_stderr(true)
            .contains(&format!("its settings file, {}.", shown.display()))
    );
    assert_eq!(mode(&shown), 0o666, "changed a file others may write");
}

#[cfg(unix)]
#[tokio::test]
async fn a_settings_file_others_may_read_is_made_private_and_its_shared_folder_left() {
    let (_dir, data, settings) = folders(0o644);

    let engine = Engine::start(config(&data, &settings))
        .await
        .expect("the engine starts");

    assert_eq!(mode(&settings.join("config.toml")), 0o600);
    assert_eq!(
        mode(&settings),
        0o755,
        "changed a folder shared with other programs"
    );
    engine.shutdown().await;
}

/// Root's uid, and that of `nobody`, another user on every Unix.
#[cfg(unix)]
const ROOT: u32 = 0;
#[cfg(unix)]
const NOBODY: u32 = 65_534;

/// The settings file of `mode`, reported as `owner`'s: root owns what the
/// folder walk trusts already (#591).
#[cfg(unix)]
fn settings_of(owner: u32, mode: u32) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let (dir, data, settings) = folders(mode);
    bw_private::test_support::report_owner(&settings.join("config.toml"), owner);
    (dir, data, settings)
}

#[cfg(unix)]
#[tokio::test]
async fn a_settings_file_root_owns_that_others_may_read_is_read_with_a_warning_and_left() {
    let (_dir, data, settings) = settings_of(ROOT, 0o644);

    let engine = Engine::start(config(&data, &settings))
        .await
        .expect("the engine starts");

    let warning = engine.config_warning().map(ToString::to_string);
    assert!(
        warning
            .as_ref()
            .is_some_and(|line| line.ends_with("and bitwire couldn't make it private")),
        "{warning:?}"
    );
    assert_eq!(mode(&settings.join("config.toml")), 0o644, "changed root's file");
    engine.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
async fn a_settings_file_others_can_write_or_another_user_owns_refuses_the_start() {
    for (owner, mode) in [(ROOT, 0o666), (NOBODY, 0o644)] {
        let (_dir, data, settings) = settings_of(owner, mode);

        let Err(error) = Engine::start(config(&data, &settings)).await else {
            panic!("started with uid {owner}'s {mode:o} file");
        };

        assert_eq!(
            error.exit_code(),
            exit::OTHERS_CAN_CHANGE,
            "uid {owner}, {mode:o}"
        );
        assert_eq!(error.refused().part, Some(exit::Part::File));
    }
}

/// Root's `0600` file, as the user reads it: nothing for anyone else, so
/// its read is refused, as any settings file the user cannot read is.
#[cfg(unix)]
#[tokio::test]
async fn a_settings_file_root_keeps_to_itself_refuses_the_start_as_unreadable() {
    let (_dir, data, settings) = settings_of(ROOT, 0o000);

    let started = Engine::start(config(&data, &settings)).await;

    let Err(StartError::Io { action, path, source }) = started else {
        panic!("not refused as unreadable: {:?}", started.err());
    };
    assert_eq!(
        (action, path.full()),
        ("read", settings.join("config.toml").as_path())
    );
    assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
}

#[tokio::test]
async fn no_folder_of_the_engine_is_taken_relative_to_its_working_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let absolute = dir.path().join("data");
    // A relative download folder is refused by its key, as
    // `start_failures` shows.
    let relative = [
        config(Path::new("data"), Path::new("data")),
        config(&absolute, Path::new("settings")),
    ];
    let roles = ["the data folder", "the config folder"];

    for (config, role) in relative.into_iter().zip(roles) {
        let started = Engine::start(config).await;

        let Err(StartError::Settings(reason)) = started else {
            panic!("{role}: not refused as a setting");
        };
        assert_eq!(reason, format!("{role} is not an absolute path"));
    }
    assert!(!absolute.exists(), "made a folder before refusing");
}
