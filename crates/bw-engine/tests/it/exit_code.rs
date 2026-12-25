//! How `bitwired` ends when the engine refuses to start.

use std::path::PathBuf;

use bw_core::exit;
use bw_core::ports::{StateError, StateErrorKind};
use bw_engine::{EngineConfig, StartError};

#[test]
fn a_database_from_a_newer_engine_ends_with_its_own_code() {
    let error = StartError::State(StateError::new(
        StateErrorKind::NewerSchema,
        "schema 9 is newer than 8",
    ));

    assert_eq!(error.exit_code(), exit::NEWER_DATABASE);
}

#[test]
fn other_refusals_keep_their_codes() {
    let corrupt = StartError::State(StateError::new(
        StateErrorKind::Corrupt,
        "a value no longer decodes",
    ));

    assert_eq!(corrupt.exit_code(), 1);
    assert_eq!(
        StartError::AlreadyRunning(EngineConfig::for_data_dir(PathBuf::from("data")).roots().data())
            .exit_code(),
        exit::ALREADY_RUNNING
    );
    assert_eq!(
        StartError::Settings(String::new()).exit_code(),
        exit::INVALID_SETTINGS
    );
}

#[test]
fn a_policy_that_cannot_be_applied_ends_with_its_own_code() {
    let error = StartError::Policy("/etc/bitwire/policy.toml: not TOML".to_owned());

    assert_eq!(error.exit_code(), exit::INVALID_POLICY);
    assert_ne!(exit::INVALID_POLICY, exit::INVALID_SETTINGS);
}
