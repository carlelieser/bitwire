//! A database of the schema before plugins opens with the real `plugins`
//! and `plugin_kv` tables in place of schema v1's placeholders, and one
//! with key-value rows from before the running totals opens with each
//! plugin's total as its rows count.

use bw_core::plugin::PluginId;
use bw_core::ports::{PluginStatePort, kv_row_bytes};
use bw_store_sqlite::SqliteStore;
use refinery::Target;
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

mod embedded {
    refinery::embed_migrations!("migrations");
}

/// The schema just before plugins.
const BEFORE_PLUGINS: i32 = 19;
/// The schema just before each plugin's key-value total.
const BEFORE_TOTALS: i32 = 20;

fn before_plugins(path: &std::path::Path) {
    at_version(path, BEFORE_PLUGINS);
}

fn at_version(path: &std::path::Path, version: i32) -> Connection {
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
        .set_target(Target::Version(version))
        .run(&mut connection)
        .expect("the schema at the version");
    connection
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

/// Rows of two plugins: multibyte keys, an empty value, an expired row.
const ROWS: &[(&str, &str, &[u8], Option<i64>)] = &[
    ("dev.a", "é/clé", &[1, 2], None),
    ("dev.a", "k", &[], Some(100)),
    ("dev.a", "ünï", &[0; 300], Some(4_000_000_000)),
    ("dev.b", "日本", &[9; 5], None),
];

fn seed_before_totals(connection: &Connection) {
    for plugin in ["dev.a", "dev.b"] {
        connection
            .execute(
                "INSERT INTO plugins (id, version, manifest, digest, package, is_verified, grants,
                     settings, installed_at, updated_at) VALUES (?1, '1', '', '', x'00', 0, '', '{}', 0, 0)",
                [plugin],
            )
            .expect("plugin row");
    }
    for (plugin, key, value, expires_at) in ROWS {
        connection
            .execute(
                "INSERT INTO plugin_kv (plugin_id, key, value, expires_at) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![plugin, key, value, expires_at],
            )
            .expect("kv row");
    }
}

#[tokio::test]
async fn key_value_rows_from_before_the_totals_are_counted_into_them() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    seed_before_totals(&at_version(&path, BEFORE_TOTALS));

    let store = SqliteStore::open(&path).expect("migrate");

    for plugin in ["dev.a", "dev.b"] {
        let rows = ROWS.iter().filter(|row| row.0 == plugin);
        let expected: u64 = rows.map(|row| kv_row_bytes(row.1.len(), row.2.len())).sum();
        let id: PluginId = plugin.parse().expect("id");
        let total = store.kv_bytes(&id).await.expect("total");
        assert_eq!(
            total, expected,
            "{plugin}, its expired row counted until a write removes it"
        );
    }
}
