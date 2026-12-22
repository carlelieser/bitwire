-- Schema v15: indexes for the job list's filters and sorts (FEATURES §5
-- "Sorting and order", F-3.4), each ending in id, so a page is read from
-- its cursor on. The state without its details and the size with unknown
-- below every known one are generated columns; the name as it sorts is
-- written with the row by bw_sort_name, as the engine folds it.

ALTER TABLE jobs ADD COLUMN state_name TEXT
    GENERATED ALWAYS AS (substr(state, 1, instr(state || ':', ':') - 1)) VIRTUAL;
ALTER TABLE jobs ADD COLUMN size_key INTEGER
    GENERATED ALWAYS AS (coalesce(total_bytes, -1)) VIRTUAL;
ALTER TABLE jobs ADD COLUMN name_key TEXT NOT NULL DEFAULT '';

UPDATE jobs SET name_key = bw_sort_name(name);

CREATE INDEX jobs_by_state ON jobs (state_name, id);
CREATE INDEX jobs_by_state_added ON jobs (state_name, created_at, id);
CREATE INDEX jobs_by_queue ON jobs (queue_id, id);
CREATE INDEX jobs_by_added ON jobs (created_at, id);
CREATE INDEX jobs_by_size ON jobs (size_key, id);
CREATE INDEX jobs_by_name ON jobs (name_key, id);
