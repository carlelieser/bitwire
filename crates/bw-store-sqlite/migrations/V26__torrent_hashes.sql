-- Schema v26: the info hashes each torrent job's input names (FEATURES
-- F-2.10, "One input per torrent"), so an add finds the jobs that share a
-- hash with its torrents through an index instead of reading every job.
-- `hash` is `v1:` or `v2:` and the hash in lowercase hex. Rows go with
-- their job; jobs added before this schema are indexed from their input,
-- which an add stores as `magnet:?xt=urn:btih:<40 hex>&xt=urn:btmh:1220<64 hex>`
-- or one of its two halves.

CREATE TABLE torrent_hashes (
    hash   TEXT NOT NULL,
    job_id TEXT NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    PRIMARY KEY (hash, job_id)
) WITHOUT ROWID;

CREATE INDEX torrent_hashes_by_job ON torrent_hashes (job_id);

INSERT INTO torrent_hashes (hash, job_id)
    SELECT 'v1:' || hex, id FROM (
        SELECT id, substr(input, instr(input, 'xt=urn:btih:') + 12, 40) AS hex FROM jobs
        WHERE input LIKE 'magnet:?%' AND instr(input, 'xt=urn:btih:') > 0
    )
    WHERE length(hex) = 40 AND hex NOT GLOB '*[^0-9a-f]*';

INSERT INTO torrent_hashes (hash, job_id)
    SELECT 'v2:' || hex, id FROM (
        SELECT id, substr(input, instr(input, 'xt=urn:btmh:1220') + 16, 64) AS hex FROM jobs
        WHERE input LIKE 'magnet:?%' AND instr(input, 'xt=urn:btmh:1220') > 0
    )
    WHERE length(hex) = 64 AND hex NOT GLOB '*[^0-9a-f]*';
