-- Schema v30: a `disk_full` pause for the disk under Bitwire's own
-- database, not the download's. `disk_full_needed` is then always NULL.

ALTER TABLE jobs ADD COLUMN disk_full_data_folder INTEGER NOT NULL DEFAULT 0;
