//! The store's text names the database's path or quotes what refused a
//! write, so no form of a start failure may carry it.

use std::path::Path;
use std::sync::Arc;

use bw_core::location::{Surroundings, locate};
use bw_core::own_path::{Home, OwnLine};
use bw_engine::{Engine, EngineConfig, NoPolicy, StartError};
use bw_store_sqlite::SqliteStore;

const SENTINEL: &str = "S3NT1NEL";

fn config_in(home: &Path) -> EngineConfig {
    let data = home.join(format!("{SENTINEL}-data"));
    std::fs::create_dir_all(&data).expect("data folder");
    let location = locate(&Surroundings::default(), Some(&data)).expect("a location");
    EngineConfig::for_home(location, Home::new(Some(home.to_path_buf()))).with_policy(Arc::new(NoPolicy))
}

async fn refused_start(config: EngineConfig) -> StartError {
    match Engine::start(config).await {
        Ok(engine) => {
            engine.shutdown().await;
            panic!("the engine started");
        }
        Err(error) => error,
    }
}

fn assert_unquoted(error: &StartError, home: &Path) {
    let home = home.display().to_string();
    let forms = [
        error.to_string(),
        error.terminal().to_string(),
        error.refused().line(),
        format!("{error:?}"),
    ];
    for form in forms {
        assert!(!form.contains(SENTINEL), "the store's text is quoted: {form}");
        assert!(!form.contains(&home), "the home folder is named: {form}");
    }
}

#[tokio::test]
async fn a_database_that_cannot_be_opened_is_said_by_its_kind() {
    let home = tempfile::tempdir().expect("home");
    let config = config_in(home.path());
    // SQLite's refusal names the path of a folder in the database's place.
    std::fs::create_dir(config.data_dir().join("bitwire.db")).expect("a folder in the way");

    let error = refused_start(config).await;

    assert!(matches!(error, StartError::State(_)), "{error:?}");
    assert_unquoted(&error, home.path());
}

#[tokio::test]
async fn a_write_the_store_refuses_at_start_is_said_by_its_kind() {
    let home = tempfile::tempdir().expect("home");
    let config = config_in(home.path());
    let database = config.data_dir().join("bitwire.db");
    drop(SqliteStore::open(&database).expect("a store"));
    let refusal = format!("{SENTINEL} refused at {}", home.path().display());
    rusqlite::Connection::open(&database)
        .expect("open")
        .execute_batch(&format!(
            "CREATE TRIGGER refused BEFORE INSERT ON queues BEGIN SELECT RAISE(ABORT, '{refusal}'); END;"
        ))
        .expect("a refusing trigger");

    let error = refused_start(config).await;

    assert!(matches!(error, StartError::Setup(_)), "{error:?}");
    assert_unquoted(&error, home.path());
}

#[tokio::test]
async fn a_download_folder_that_is_not_absolute_is_said_by_its_key() {
    let home = tempfile::tempdir().expect("home");
    let mut config = config_in(home.path());
    config.download_dir = format!("{SENTINEL}-downloads").into();

    let error = refused_start(config).await;

    assert!(matches!(error, StartError::Settings(_)), "{error:?}");
    assert!(error.to_string().contains("storage.default_dir"), "{error}");
    assert_unquoted(&error, home.path());
}
