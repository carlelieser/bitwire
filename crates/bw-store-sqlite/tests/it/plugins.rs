//! The `plugins` and `plugin_kv` tables against the port's contract.

use bw_store_sqlite::SqliteStore;
use bw_testkit::contract;

#[tokio::test]
async fn in_memory_store_meets_the_plugin_contract() {
    contract::plugins::run(&SqliteStore::in_memory().expect("open")).await;
}

#[tokio::test]
async fn file_store_meets_the_plugin_contract() {
    let dir = tempfile::tempdir().expect("temp dir");
    contract::plugins::run(&SqliteStore::open(&dir.path().join("bitwire.db")).expect("open")).await;
}
