-- Schema v19: an index on a job's input, so the duplicate check of an add
-- (and of the add dialog's preview) reads the jobs that have a link by it
-- instead of every job. Ends in id like the list's indexes.

CREATE INDEX jobs_by_input ON jobs (input, id);
