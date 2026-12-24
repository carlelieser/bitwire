-- Schema v22: the order jobs completed in, and when each started to age in
-- the history by the time the engine trusts (FEATURES F-3.4), so retention
-- never goes by what the wall clock read as a job completed. Complete jobs
-- stored before this take their place in the order they were stored in,
-- not by a completion time that clock wrote, and have no ageing start: the
-- first retention pass that trusts a time starts them ageing then. The
-- partial indexes serve the retention pass, which reads only complete jobs.
-- `ageing_at` is the believed time a job's ageing started, before its own
-- completion time is applied: only a lost `history.highest` reads it.

ALTER TABLE jobs ADD COLUMN completion_seq INTEGER;
ALTER TABLE jobs ADD COLUMN ages_from INTEGER;
ALTER TABLE jobs ADD COLUMN ageing_at INTEGER;

UPDATE jobs SET completion_seq = ordered.seq
FROM (
    SELECT id, ROW_NUMBER() OVER (ORDER BY rowid) AS seq
    FROM jobs WHERE state = 'complete'
) AS ordered
WHERE jobs.id = ordered.id;

-- The last place handed out, an engine mark that only grows, so removing
-- the newest job never frees its place for another.
INSERT OR REPLACE INTO settings (key, value)
SELECT 'history.completions', CAST(COALESCE(MAX(completion_seq), 0) AS TEXT) FROM jobs;

CREATE INDEX jobs_complete_order ON jobs (completion_seq) WHERE state = 'complete';
CREATE INDEX jobs_complete_age ON jobs (ages_from, id) WHERE state = 'complete';
