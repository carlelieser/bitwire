-- Schema v21: each plugin's running key-value total (PLUGINS §3.2). A
-- write keeps `kv_bytes` in its own transaction, so it no longer sums the
-- plugin's rows, and finds the plugin's expired rows through
-- `plugin_kv_by_expiry` rather than reading every row. Each row counts its
-- key and value in bytes and 64 more (`KV_ROW_OVERHEAD_BYTES`).

ALTER TABLE plugins ADD COLUMN kv_bytes INTEGER NOT NULL DEFAULT 0;

UPDATE plugins SET kv_bytes = (
    SELECT COALESCE(SUM(length(CAST(key AS BLOB)) + length(value) + 64), 0)
    FROM plugin_kv WHERE plugin_id = plugins.id
);

CREATE INDEX plugin_kv_by_expiry ON plugin_kv (plugin_id, expires_at)
    WHERE expires_at IS NOT NULL;
