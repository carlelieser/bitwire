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
