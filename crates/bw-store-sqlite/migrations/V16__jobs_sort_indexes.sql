-- Schema v16: indexes for the job list's filters and sorts (FEATURES §5
-- "Sorting and order", F-3.4), each ending in id, so a page is read from
-- its cursor on. The state without its details, its rank in a job's life
-- (JobState::rank), and the size with unknown below every known one are
-- generated columns. The name as it sorts (bw_sort_name, as the engine
-- folds it) and what the job's checksums found (checksum_rank) are kept
-- by triggers, so no write can leave them stale.

ALTER TABLE jobs ADD COLUMN state_name TEXT
    GENERATED ALWAYS AS (substr(state, 1, instr(state || ':', ':') - 1)) VIRTUAL;
ALTER TABLE jobs ADD COLUMN state_rank INTEGER
    GENERATED ALWAYS AS (CASE state_name
        WHEN 'queued' THEN 0 WHEN 'starting' THEN 1 WHEN 'resolving' THEN 2
        WHEN 'active' THEN 3 WHEN 'waiting' THEN 4 WHEN 'paused' THEN 5
        WHEN 'verifying' THEN 6 WHEN 'post_processing' THEN 7
        WHEN 'failed' THEN 8 WHEN 'complete' THEN 9 END) VIRTUAL;
ALTER TABLE jobs ADD COLUMN size_key INTEGER
    GENERATED ALWAYS AS (coalesce(total_bytes, -1)) VIRTUAL;
ALTER TABLE jobs ADD COLUMN name_key TEXT NOT NULL DEFAULT '';
ALTER TABLE jobs ADD COLUMN checksum_key INTEGER NOT NULL DEFAULT 3;

CREATE TRIGGER jobs_name_key_insert AFTER INSERT ON jobs BEGIN
    UPDATE jobs SET name_key = bw_sort_name(NEW.name) WHERE rowid = NEW.rowid;
END;
CREATE TRIGGER jobs_name_key_update AFTER UPDATE OF name ON jobs
WHEN NEW.name IS NOT OLD.name BEGIN
    UPDATE jobs SET name_key = bw_sort_name(NEW.name) WHERE rowid = NEW.rowid;
END;

-- 0 when a checksum differs from the file, 1 while one is unverified, 2
-- when all are verified, 3 without one; a piece checksum of a job that
-- stopped checking Content-Digest is left out.
CREATE TRIGGER checksums_key_insert AFTER INSERT ON checksums BEGIN
    UPDATE jobs SET checksum_key = (
        SELECT CASE WHEN count(*) = 0 THEN 3
            WHEN max(c.actual IS NOT NULL AND c.actual <> c.expected) THEN 0
            WHEN min(c.verified_at IS NOT NULL) THEN 2 ELSE 1 END
        FROM checksums AS c
        WHERE c.job_id = jobs.id AND (c.scope = 'whole' OR NOT jobs.ignores_content_digest)
    ) WHERE id = NEW.job_id;
END;
CREATE TRIGGER checksums_key_update AFTER UPDATE ON checksums BEGIN
    UPDATE jobs SET checksum_key = (
        SELECT CASE WHEN count(*) = 0 THEN 3
            WHEN max(c.actual IS NOT NULL AND c.actual <> c.expected) THEN 0
            WHEN min(c.verified_at IS NOT NULL) THEN 2 ELSE 1 END
        FROM checksums AS c
        WHERE c.job_id = jobs.id AND (c.scope = 'whole' OR NOT jobs.ignores_content_digest)
    ) WHERE id IN (OLD.job_id, NEW.job_id);
END;
CREATE TRIGGER checksums_key_delete AFTER DELETE ON checksums BEGIN
    UPDATE jobs SET checksum_key = (
        SELECT CASE WHEN count(*) = 0 THEN 3
            WHEN max(c.actual IS NOT NULL AND c.actual <> c.expected) THEN 0
            WHEN min(c.verified_at IS NOT NULL) THEN 2 ELSE 1 END
        FROM checksums AS c
        WHERE c.job_id = jobs.id AND (c.scope = 'whole' OR NOT jobs.ignores_content_digest)
    ) WHERE id = OLD.job_id;
END;
CREATE TRIGGER jobs_checksum_key_update AFTER UPDATE OF ignores_content_digest ON jobs
WHEN NEW.ignores_content_digest IS NOT OLD.ignores_content_digest BEGIN
    UPDATE jobs SET checksum_key = (
        SELECT CASE WHEN count(*) = 0 THEN 3
            WHEN max(c.actual IS NOT NULL AND c.actual <> c.expected) THEN 0
            WHEN min(c.verified_at IS NOT NULL) THEN 2 ELSE 1 END
        FROM checksums AS c
        WHERE c.job_id = jobs.id AND (c.scope = 'whole' OR NOT jobs.ignores_content_digest)
    ) WHERE rowid = NEW.rowid;
END;

UPDATE jobs SET name_key = bw_sort_name(name), checksum_key = (
    SELECT CASE WHEN count(*) = 0 THEN 3
        WHEN max(c.actual IS NOT NULL AND c.actual <> c.expected) THEN 0
        WHEN min(c.verified_at IS NOT NULL) THEN 2 ELSE 1 END
    FROM checksums AS c
    WHERE c.job_id = jobs.id AND (c.scope = 'whole' OR NOT jobs.ignores_content_digest)
);

CREATE INDEX jobs_by_state ON jobs (state_name, id);
CREATE INDEX jobs_by_state_added ON jobs (state_name, created_at, id);
CREATE INDEX jobs_by_state_rank ON jobs (state_rank, id);
CREATE INDEX jobs_by_queue ON jobs (queue_id, id);
DROP INDEX jobs_category;
CREATE INDEX jobs_by_category ON jobs (category, id);
CREATE INDEX jobs_by_added ON jobs (created_at, id);
CREATE INDEX jobs_by_size ON jobs (size_key, id);
CREATE INDEX jobs_by_name ON jobs (name_key, id);
CREATE INDEX jobs_by_checksum ON jobs (checksum_key, id);
