-- Schema v29: the kind of the failure a waiting job waits to retry (#680),
-- its message, detail, and challenge kept in the `error_*` columns beside
-- it, so the detail pane can say why the job waits. It stays through the
-- retried attempt until its outcome replaces or clears it; a failed job's
-- kind is in `state`, so it has none. Jobs waiting before this have none
-- until their next wait.

ALTER TABLE jobs ADD COLUMN retry_error_kind TEXT;
