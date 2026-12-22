-- Schema v17: the status and headers of a job's last probe, redacted of
-- anything that may be secret, as JSON, for the Request tab's Last response
-- (ARCHITECTURE §5). Jobs probed before this have none until probed again.

ALTER TABLE jobs ADD COLUMN last_response TEXT;
