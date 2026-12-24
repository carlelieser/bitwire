-- Schema v27: `private_download`, whether a job is a private download
-- (FEATURES F-7.3). It is set when the job is added and no later write
-- changes it; any value but 0 reads as private. Rows from before hold 0.

ALTER TABLE jobs ADD COLUMN private_download INTEGER NOT NULL DEFAULT 0;
