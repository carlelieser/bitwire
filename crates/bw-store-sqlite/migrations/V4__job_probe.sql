-- Schema v4: what the last probe said about a job's source, for the
-- detail pane's Type and Resumable rows (F-5.1). Both stay empty until a
-- job is probed again.

ALTER TABLE jobs ADD COLUMN mime TEXT;
ALTER TABLE jobs ADD COLUMN has_ranges INTEGER;
