-- Schema v15: how the server asked for the sign-in a failed job lacked,
-- the schemes it offered and its realm, as JSON, so a client can ask for
-- the right credentials (ARCHITECTURE §9.3). Jobs that failed before this
-- keep only their kind, message, and detail.

ALTER TABLE jobs ADD COLUMN error_challenge TEXT;
