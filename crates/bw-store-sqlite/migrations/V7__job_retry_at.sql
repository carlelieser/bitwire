-- Schema v7: when a waiting job's next attempt starts (F-2.3), for the
-- desktop's "retry in" countdown. Only jobs in Waiting carry a value.

ALTER TABLE jobs ADD COLUMN retry_at INTEGER;
