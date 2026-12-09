-- Schema v1 (ARCHITECTURE §8.1). Ids are ULID strings; times are Unix
-- seconds; options, tags, and meta are JSON.

CREATE TABLE queues (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    max_active  INTEGER NOT NULL,
    policy      TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE jobs (
    id               TEXT PRIMARY KEY,
    queue_id         TEXT NOT NULL REFERENCES queues (id),
    name             TEXT NOT NULL,
    input            TEXT NOT NULL,
    state            TEXT NOT NULL,
    total_bytes      INTEGER,
    completed_bytes  INTEGER NOT NULL DEFAULT 0,
    options          TEXT NOT NULL DEFAULT '{}',
    tags             TEXT NOT NULL DEFAULT '[]',
    meta             TEXT NOT NULL DEFAULT '{}',
    created_at       INTEGER NOT NULL,
    completed_at     INTEGER
);

CREATE INDEX jobs_by_queue ON jobs (queue_id, created_at);

-- History search over name and URL (the URL's words include its host).
CREATE VIRTUAL TABLE jobs_fts USING fts5 (name, input, content = 'jobs', content_rowid = 'rowid');

CREATE TRIGGER jobs_fts_insert AFTER INSERT ON jobs BEGIN
    INSERT INTO jobs_fts (rowid, name, input) VALUES (new.rowid, new.name, new.input);
END;

CREATE TRIGGER jobs_fts_delete AFTER DELETE ON jobs BEGIN
    INSERT INTO jobs_fts (jobs_fts, rowid, name, input) VALUES ('delete', old.rowid, old.name, old.input);
END;

CREATE TRIGGER jobs_fts_update AFTER UPDATE OF name, input ON jobs BEGIN
    INSERT INTO jobs_fts (jobs_fts, rowid, name, input) VALUES ('delete', old.rowid, old.name, old.input);
    INSERT INTO jobs_fts (rowid, name, input) VALUES (new.rowid, new.name, new.input);
END;

CREATE TABLE resources (
    id         TEXT PRIMARY KEY,
    job_id     TEXT NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    size       INTEGER,
    validator  TEXT,
    meta       TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX resources_by_job ON resources (job_id);

CREATE TABLE sources (
    id           TEXT PRIMARY KEY,
    resource_id  TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    locator      TEXT NOT NULL,
    state        BLOB,
    health       TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX sources_by_resource ON sources (resource_id);

-- Roaring bitmap of completed block indices, written by the checkpointer.
CREATE TABLE segment_maps (
    resource_id  TEXT PRIMARY KEY REFERENCES resources (id) ON DELETE CASCADE,
    map          BLOB NOT NULL
);

CREATE TABLE checksums (
    id           INTEGER PRIMARY KEY,
    resource_id  TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    algorithm    TEXT NOT NULL,
    expected     BLOB NOT NULL,
    actual       BLOB,
    scope        TEXT NOT NULL,
    origin       TEXT NOT NULL,
    verified_at  INTEGER
);

CREATE INDEX checksums_by_resource ON checksums (resource_id);

-- Request contexts, encrypted with ChaCha20-Poly1305.
CREATE TABLE request_ctx (
    job_id      TEXT PRIMARY KEY REFERENCES jobs (id) ON DELETE CASCADE,
    nonce       BLOB NOT NULL,
    ciphertext  BLOB NOT NULL
);

CREATE TABLE host_profiles (
    host        TEXT PRIMARY KEY,
    profile     TEXT NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE plugins (
    id            TEXT PRIMARY KEY,
    version       TEXT NOT NULL,
    enabled       INTEGER NOT NULL DEFAULT 1,
    capabilities  TEXT NOT NULL DEFAULT '[]',
    settings      TEXT NOT NULL DEFAULT '{}',
    installed_at  INTEGER NOT NULL
);

CREATE TABLE plugin_kv (
    plugin_id  TEXT NOT NULL REFERENCES plugins (id) ON DELETE CASCADE,
    key        TEXT NOT NULL,
    value      BLOB NOT NULL,
    PRIMARY KEY (plugin_id, key)
);

-- Remote access tokens; only SHA-256 hashes are stored.
CREATE TABLE tokens (
    id          TEXT PRIMARY KEY,
    hash        BLOB NOT NULL UNIQUE,
    scope       TEXT NOT NULL,
    label       TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);

CREATE TABLE settings (
    key             TEXT PRIMARY KEY,
    value           TEXT NOT NULL,
    schema_version  INTEGER NOT NULL DEFAULT 1
);

-- Bounded audit log: a ring of the newest 10,000 rows.
CREATE TABLE events (
    seq     INTEGER PRIMARY KEY AUTOINCREMENT,
    at      INTEGER NOT NULL,
    kind    TEXT NOT NULL,
    job_id  TEXT,
    data    TEXT NOT NULL DEFAULT '{}'
);

CREATE TRIGGER events_ring AFTER INSERT ON events BEGIN
    DELETE FROM events WHERE seq <= new.seq - 10000;
END;
