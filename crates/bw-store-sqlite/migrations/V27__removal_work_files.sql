-- Schema v27: a torrent removal's file work, one row a file (ARCHITECTURE
-- §9.2, A-113). Its `removal_work` row, of kind `torrent`, stays the unit
-- of work, its `path` the job's folder; these rows are written in the same
-- transaction, `pending`, and each is set to `trashed` (with `trash_ref`,
-- what the Trash named it, when it said) or `deleted` in a transaction of
-- its own once its file's work returns. `ordinal` is the file's place in
-- the job's list, replayed in that order. `action` is what the removal
-- does with the file, set as the row is written and never read from its
-- name. `path` is the system's own bytes, tagged by their encoding: `u:`
-- and the bytes on Unix, `w:` and the UTF-16 units little-endian on
-- Windows. The rows go with their `removal_work` row.

CREATE TABLE removal_work_files (
    job_id    TEXT NOT NULL,
    ordinal   INTEGER NOT NULL,
    path      BLOB NOT NULL,
    action    TEXT NOT NULL CHECK (action IN ('trash', 'delete')),
    state     TEXT NOT NULL CHECK (state IN ('pending', 'trashed', 'deleted')),
    trash_ref TEXT,
    PRIMARY KEY (job_id, ordinal)
) WITHOUT ROWID;
