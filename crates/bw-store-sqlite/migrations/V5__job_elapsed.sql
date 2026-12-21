-- Schema v5: how long a job has run, for the detail pane's elapsed time
-- and average speed (F-5.1). Earlier runs were not timed and count as 0.

ALTER TABLE jobs ADD COLUMN started_at INTEGER;
ALTER TABLE jobs ADD COLUMN elapsed_seconds INTEGER NOT NULL DEFAULT 0;
