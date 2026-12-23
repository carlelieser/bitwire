//! A database of the schema before plugins opens with the real `plugins`
//! and `plugin_kv` tables in place of schema v1's placeholders.

use bw_core::ports::PluginStatePort;
use bw_store_sqlite::SqliteStore;
use refinery::Target;
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

mod embedded {
    refinery::embed_migrations!("migrations");
}

/// The schema just before plugins.
const BEFORE_PLUGINS: i32 = 18;

fn before_plugins(path: &std::path::Path) {
    let mut connection = Connection::open(path).expect("raw open");
    // The schema's triggers and backfills call the store's functions; no
    // job is written, so what they return does not matter.
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("search words");
    connection
        .create_scalar_function("bw_sort_name", 1, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("sort name");
    embedded::migrations::runner()
        .set_target(Target::Version(BEFORE_PLUGINS))
        .run(&mut connection)
        .expect("the schema before plugins");
}

#[tokio::test]
async fn a_database_before_plugins_opens_with_no_plugins() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    before_plugins(&path);

    let store = SqliteStore::open(&path).expect("migrate");

    assert_eq!(store.plugins().await.expect("plugins"), Vec::new());
    drop(store);
    let connection = Connection::open(&path).expect("raw open");
    let has_package: bool = connection
        .query_row(
            "SELECT 1 FROM pragma_table_info('plugins') WHERE name = 'package'",
            [],
            |_| Ok(true),
        )
        .expect("the package column");
    assert!(has_package, "the placeholder is replaced");
}
