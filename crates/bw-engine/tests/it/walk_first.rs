//! #565, the Architect's first condition: the engine walks the path to its
//! data folder before it makes the folder or anything in it, so nothing is
//! ever written under a folder others can change.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use bw_core::exit;
use bw_engine::{Engine, EngineConfig, NoPolicy};

#[tokio::test]
async fn a_data_folder_not_there_under_a_folder_others_can_change_is_refused_and_never_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let open = dir.path().join("open");
    std::fs::create_dir(&open).expect("the folder above");
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).expect("open it");
    let data = open.join("bitwire").join("data");
    let mut config = EngineConfig::for_data_dir(data.clone()).with_policy(Arc::new(NoPolicy));
    config.download_dir = dir.path().join("downloads");

    let Err(error) = Engine::start(config).await else {
        panic!("started under a folder others can change");
    };

    assert_eq!(error.exit_code(), exit::OTHERS_CAN_CHANGE);
    let made: Vec<_> = std::fs::read_dir(&open).expect("the folder above").collect();
    assert!(made.is_empty(), "made {made:?} under a folder others can change");
}
