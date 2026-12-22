-- Schema v11: what a failed job's failure was beyond its kind, such as a
-- credential store that was locked, so a client can word it (FEATURES §5
-- "Overview"). Jobs that failed before this keep only their kind and message.

ALTER TABLE jobs ADD COLUMN error_detail TEXT;
