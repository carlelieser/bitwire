//! A plugin that fails at engine start never fails or delays the engine
//! (ADR-0005; PLUGINS §8.1): plugins resume in the background once the
//! engine serves, each fault leaves that plugin off, and RPC answers
//! meanwhile. The fixture plugin is installed over RPC, its stored row is
//! then damaged as a broken database or a changed plugin would leave it,
//! and the engine is started again.
//!
//! Time is paused. An engine that waited for its plugins before serving
//! would reach the bound in `start` only after the fixture's `init` had
//! run out its 10 s; the store and the compiler work on the blocking pool,
//! which holds paused time still, so nothing else moves time during start.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::support::plugin::{self, ID};
use bw_engine::{Engine, EngineConfig, NoPolicy};
use bw_rpc_client::{Client, read_token};
use serde_json::{Value, json};

/// Under `init`'s default timeout (PLUGINS §3.2), on paused time.
const BEFORE_INIT_TIMES_OUT: Duration = Duration::from_secs(9);

fn config(data_dir: &Path) -> EngineConfig {
    let mut config = EngineConfig::for_data_dir(data_dir.to_owned()).with_policy(Arc::new(NoPolicy));
    config.download_dir = data_dir.join("downloads");
    config.settings_flags = vec![
        ("plugins.allow_sideload".to_owned(), "true".to_owned()),
        ("engine.idle_exit".to_owned(), "never".to_owned()),
    ];
    config
}

/// Starts the engine, failing the test if it waits for a plugin's `init`.
async fn start(data_dir: &Path) -> Engine {
    tokio::select! {
        biased;
        engine = Engine::start(config(data_dir)) => engine.expect("the engine starts"),
        () = tokio::time::sleep(BEFORE_INIT_TIMES_OUT) => panic!("the engine waited for a plugin to start"),
    }
}

async fn client(data_dir: &Path) -> Client {
    let mut client = bw_rpc_client::location::connect(data_dir)
        .await
        .expect("connects");
    let token = read_token(data_dir).expect("token");
    client
        .hello(&token, crate::support::client_info())
        .await
        .expect("hello");
    client
}

/// Installs the fixture over RPC and stops the engine.
async fn installed(data_dir: &Path) {
    let path = plugin::package(data_dir.parent().expect("a parent folder"));
    let engine = start(data_dir).await;
    let client = client(data_dir).await;
    let inspected = client
        .call("plugin.inspect", json!({ "path": path }))
        .await
        .expect("inspected");
    let hash = inspected["packageHash"].clone();
    let install = json!({ "path": path, "packageHash": hash });
    client.call("plugin.install", install).await.expect("installed");
    drop(client);
    engine.shutdown().await;
}

/// Changes the stored row of the fixture with `set`, an SQL assignment.
fn damage(data_dir: &Path, set: &str) {
    let database = rusqlite::Connection::open(data_dir.join("bitwire.db")).expect("database");
    let changed = database
        .execute(&format!("UPDATE plugins SET {set} WHERE id = ?1"), [ID])
        .expect("damaged");
    assert_eq!(changed, 1, "the fixture is stored");
}

/// Starts the engine on the damaged store and answers what `plugin.list`
/// lists, after checking an engine call answers too.
async fn listed_after_restart(data_dir: &Path) -> (Engine, Vec<Value>) {
    let engine = start(data_dir).await;
    let client = client(data_dir).await;
    client
        .call("engine.status", json!({}))
        .await
        .expect("the engine answers");
    let listed = client
        .call("plugin.list", json!({}))
        .await
        .expect("plugins listed");
    let plugins = listed["plugins"].as_array().expect("a list").clone();
    (engine, plugins)
}

async fn restarts_serving(set: &str) {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    installed(&data_dir).await;
    damage(&data_dir, set);

    let (engine, plugins) = listed_after_restart(&data_dir).await;

    let ids: Vec<&Value> = plugins.iter().map(|plugin| &plugin["id"]).collect();
    assert_eq!(ids, [ID], "{plugins:?}");
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_damaged_package_leaves_the_engine_serving() {
    restarts_serving("package = zeroblob(0)").await;
}

#[tokio::test(start_paused = true)]
async fn an_init_that_traps_leaves_the_engine_serving() {
    restarts_serving(r#"settings = '{"init": "trap"}'"#).await;
}

#[tokio::test(start_paused = true)]
async fn the_engine_serves_while_an_init_never_returns() {
    restarts_serving(r#"settings = '{"init": "sleep"}'"#).await;
}
