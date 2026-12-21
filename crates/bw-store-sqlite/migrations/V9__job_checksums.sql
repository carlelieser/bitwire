-- Schema v9: checksums belong to the job, and are known before its
-- resource is (F-4.1): a user's checksum comes with `job.add`. The old
-- table was never written. A job counts the downloads a mismatch started
-- over, so the one automatic restart is known whatever its checksums hold.

DROP INDEX checksums_by_resource;
DROP TABLE checksums;

CREATE TABLE checksums (
    job_id       TEXT NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    position     INTEGER NOT NULL,
    -- NULL for the job's only resource; torrents (v0.3) name theirs.
    resource_id  TEXT REFERENCES resources (id) ON DELETE CASCADE,
    algorithm    TEXT NOT NULL,
    expected     BLOB NOT NULL,
    actual       BLOB,
    scope        TEXT NOT NULL,
    origin       TEXT NOT NULL,
    verified_at  INTEGER,
    PRIMARY KEY (job_id, position)
);

ALTER TABLE jobs ADD COLUMN mismatch_restarts INTEGER NOT NULL DEFAULT 0;
