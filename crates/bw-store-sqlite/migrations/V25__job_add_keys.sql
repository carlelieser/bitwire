-- Schema v25: the add key of the `job.add` row that added a job, and the
-- SHA-256 of that row's canonical form (ARCHITECTURE §9.2), so a row sent
-- again after a lost reply is answered with its job. Both go with the
-- row; jobs added before this, or without a key, hold none. No job write
-- but the add's own sets them, so a later edit keeps the fingerprint.

ALTER TABLE jobs ADD COLUMN add_key TEXT;
ALTER TABLE jobs ADD COLUMN add_fingerprint BLOB;

CREATE UNIQUE INDEX jobs_by_add_key ON jobs (add_key) WHERE add_key IS NOT NULL;
