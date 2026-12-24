//! The plans of what a key-value write or listing reads, over a plugin
//! with 10,000 rows on the bundled SQLite: each finds its rows by a key or
//! a range of keys, so it costs the same however many rows the plugin
//! holds.

use bw_core::ports::{KvKey, KvListing};
use rusqlite::Connection;

use crate::SqliteStore;
use crate::plugin_kv::{EXPIRED, REPLACED, TOTAL, listing_query};

const ROWS: u32 = 10_000;

fn filled(connection: &Connection) {
    connection
        .execute_batch(&format!(
            "INSERT INTO plugins (id, version, manifest, digest, package, is_verified, grants, settings,
                 installed_at, updated_at) VALUES ('dev.p', '1', '', '', x'00', 0, '', '{{}}', 0, 0);
             WITH RECURSIVE n(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM n WHERE x < {ROWS})
             INSERT INTO plugin_kv (plugin_id, key, value, expires_at)
             SELECT 'dev.p', printf('%06d', x), x'00', iif(x % 2 = 0, NULL, x) FROM n;"
        ))
        .expect("fill");
}

fn plan(connection: &Connection, sql: &str) -> Vec<String> {
    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .expect("explain");
    let count = statement.parameter_count();
    let values = vec!["dev.p"; count];
    let rows = statement
        .query_map(rusqlite::params_from_iter(values), |row| row.get::<_, String>(3))
        .expect("plan");
    rows.map(|row| row.expect("plan row")).collect()
}

#[test]
fn a_write_reads_no_row_of_the_plugin_but_those_it_changes() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);

    let expired = plan(&connection, EXPIRED);

    assert_eq!(expired.len(), 1, "{expired:?}");
    assert!(
        expired[0]
            .starts_with("SEARCH plugin_kv USING INDEX plugin_kv_by_expiry (plugin_id=? AND expires_at<"),
        "{expired:?}"
    );
    assert_eq!(
        plan(&connection, REPLACED),
        ["SEARCH plugin_kv USING PRIMARY KEY (plugin_id=? AND key=?)"]
    );
    assert_eq!(
        plan(&connection, TOTAL),
        ["SEARCH plugins USING INDEX sqlite_autoindex_plugins_1 (id=?)"]
    );
}

#[test]
fn a_listing_reads_only_the_range_of_its_page() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    let listing = |prefix: &str, after: Option<&str>| {
        let prefix = KvKey {
            plugin: "dev.p".parse().expect("id"),
            key: prefix.to_owned(),
        };
        KvListing::new(prefix, after.map(str::to_owned), 1_000).expect("a listing")
    };

    let after = plan(&connection, &listing_query(&listing("00", Some("0042"))));
    let every = plan(&connection, &listing_query(&listing("", None)));

    assert_eq!(
        after,
        ["SEARCH plugin_kv USING PRIMARY KEY (plugin_id=? AND key>? AND key<?)"]
    );
    assert_eq!(
        every,
        ["SEARCH plugin_kv USING PRIMARY KEY (plugin_id=? AND key>?)"]
    );
}
