-- Schema v2: a job's place in its queue (F-3.1). Existing jobs keep the
-- order they were added in.

ALTER TABLE jobs ADD COLUMN position INTEGER NOT NULL DEFAULT 0;

UPDATE jobs SET position = (
    SELECT COUNT(*) FROM jobs AS earlier
    WHERE (earlier.created_at, earlier.id) < (jobs.created_at, jobs.id)
);

DROP INDEX jobs_by_queue;
CREATE INDEX jobs_by_position ON jobs (position, id);
