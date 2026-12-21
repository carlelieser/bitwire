-- Schema v10: a job whose server sent a wrong Content-Digest, the same
-- range hashing alike twice, stops checking responses against it
-- (ARCHITECTURE §7.6). Older engines never set it.

ALTER TABLE jobs ADD COLUMN ignores_content_digest INTEGER NOT NULL DEFAULT 0;
