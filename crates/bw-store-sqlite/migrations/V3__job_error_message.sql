-- Schema v3: the message a failed job's error came with (F-5.1 detail
-- pane). Jobs that failed before this keep only their error kind.

ALTER TABLE jobs ADD COLUMN error_message TEXT;
