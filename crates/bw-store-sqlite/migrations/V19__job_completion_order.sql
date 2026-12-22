-- Schema v19: the order jobs completed in, and when each started to age in
-- the history by the time the engine trusts (FEATURES F-3.4), so retention
-- never goes by what the wall clock read as a job completed. Jobs that
-- completed before this are ordered by their completion time, then their
-- id, and age from that time, the only one known for them; a job without a
-- completion time gets neither, so it is never removed. The partial
-- indexes serve the retention pass, which reads only complete jobs.

ALTER TABLE jobs ADD COLUMN completion_seq INTEGER;
ALTER TABLE jobs ADD COLUMN ages_from INTEGER;

UPDATE jobs SET completion_seq = ordered.seq, ages_from = jobs.completed_at
FROM (
    SELECT id, ROW_NUMBER() OVER (ORDER BY completed_at, id) AS seq
    FROM jobs WHERE completed_at IS NOT NULL
) AS ordered
WHERE jobs.id = ordered.id;

-- The last place handed out, an engine mark that only grows, so removing
-- the newest job never frees its place for another.
INSERT OR REPLACE INTO settings (key, value)
SELECT 'history.completions', CAST(COALESCE(MAX(completion_seq), 0) AS TEXT) FROM jobs;

CREATE INDEX jobs_complete_order ON jobs (completion_seq) WHERE state = 'complete';
CREATE INDEX jobs_complete_age ON jobs (ages_from, id) WHERE state = 'complete';
