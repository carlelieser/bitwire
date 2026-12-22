-- Schema v14: each job's category (FEATURES F-3.3), whether the person set
-- it, and whether its folder is its category's. Jobs stored before this
-- get their category from the built-in rules when the store opens, so the
-- rules are written once, in the engine.

ALTER TABLE jobs ADD COLUMN category TEXT;
ALTER TABLE jobs ADD COLUMN is_category_chosen INTEGER NOT NULL DEFAULT 0;
ALTER TABLE jobs ADD COLUMN is_folder_by_category INTEGER NOT NULL DEFAULT 0;

CREATE INDEX jobs_category ON jobs (category);
