-- Schema v19: installed plugins and their key-value stores
-- (ARCHITECTURE §8.1, PLUGINS §8). A plugin row holds its package, so
-- installing and removing one is a single transaction; listing plugins
-- never reads the package column. `disabled` is NULL while enabled, or
-- `user`, `faults`, or `failed`. `grants` lists capability names, one
-- space between each.
--
-- Schema v1 created both tables as placeholders that no engine wrote, so
-- they are empty everywhere and are replaced rather than altered.

DROP TABLE plugin_kv;
DROP TABLE plugins;

CREATE TABLE plugins (
    id            TEXT PRIMARY KEY,
    version       TEXT NOT NULL,
    manifest      TEXT NOT NULL,
    digest        TEXT NOT NULL,
    package       BLOB NOT NULL,
    is_verified   INTEGER NOT NULL,
    disabled      TEXT,
    grants        TEXT NOT NULL,
    settings      TEXT NOT NULL,
    installed_at  INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);

CREATE TABLE plugin_kv (
    plugin_id   TEXT NOT NULL REFERENCES plugins (id) ON DELETE CASCADE,
    key         TEXT NOT NULL,
    value       BLOB NOT NULL,
    expires_at  INTEGER,
    PRIMARY KEY (plugin_id, key)
) WITHOUT ROWID;
