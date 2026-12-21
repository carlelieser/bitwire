-- Schema v6: the volume a disk_full pause found full and the bytes it
-- needs beyond what was free, for the detail pane's problem alert (F-5.1).
-- Jobs paused before this keep only their reason.

ALTER TABLE jobs ADD COLUMN disk_full_volume TEXT;
ALTER TABLE jobs ADD COLUMN disk_full_needed INTEGER;
