-- Schema v31: `private_download`, whether a job is a private download
-- (FEATURES F-7.3). It is set when the job is added and no later write
-- changes it; any value but 0 reads as private. Rows from before hold 0.
--
-- The search index gets FTS5's `secure-delete` option (SQLite 3.44 or
-- later). The index is contentless with `contentless_delete`, whose deletes
-- only mark a row, so the option alone does not remove a deleted row's
-- words; a commit that deletes a private row also merges the index
-- (`search_index::merge`), which does.

ALTER TABLE jobs ADD COLUMN private_download INTEGER NOT NULL DEFAULT 0;

INSERT INTO jobs_fts (jobs_fts, rank) VALUES ('secure-delete', 1);
