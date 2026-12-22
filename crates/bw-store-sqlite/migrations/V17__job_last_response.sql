-- Schema v17: the status and headers of a job's last probe, redacted of
-- anything that may be secret, as JSON, for the Request tab's Last response
-- (ARCHITECTURE §5). A table of its own, so reading jobs never loads it.
-- Jobs probed before this have none until probed again.

CREATE TABLE job_responses (
    job_id    TEXT PRIMARY KEY REFERENCES jobs (id) ON DELETE CASCADE,
    response  TEXT NOT NULL
);
