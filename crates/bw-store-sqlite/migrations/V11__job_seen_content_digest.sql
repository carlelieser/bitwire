-- Schema v11: a job whose server sent a usable Content-Digest asks for
-- pieces from the first request of its next attempt (ARCHITECTURE §7.6).
-- Older engines never set it.

ALTER TABLE jobs ADD COLUMN has_seen_content_digest INTEGER NOT NULL DEFAULT 0;
