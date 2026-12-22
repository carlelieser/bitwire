-- Schema v19: an index on a job's input, so the duplicate check of an add
-- (and of the add dialog's preview) reads the jobs that have a link by it
-- instead of every job, and one on its stored state, which `job.counts`
-- counts from without reading a job row (an index on the generated
-- state_rank cannot cover a read).

CREATE INDEX jobs_by_input ON jobs (input, id);
CREATE INDEX jobs_by_stored_state ON jobs (state);
