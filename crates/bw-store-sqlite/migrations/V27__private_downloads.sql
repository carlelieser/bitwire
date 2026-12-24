-- Schema v27: `private_download`, whether a job is a private download
-- (FEATURES F-7.3). It is set when the job is added and no later write
-- changes it; any value but 0 reads as private. Rows from before hold 0.
--
-- The search index gets FTS5's `secure-delete` option, so a deleted row's
-- words are removed from the index's pages rather than marked deleted
-- there, as `PRAGMA secure_delete` already does for every table's own
-- pages (SQLite 3.44 or later).

ALTER TABLE jobs ADD COLUMN private_download INTEGER NOT NULL DEFAULT 0;

INSERT INTO jobs_fts (jobs_fts, rank) VALUES ('secure-delete', 1);
