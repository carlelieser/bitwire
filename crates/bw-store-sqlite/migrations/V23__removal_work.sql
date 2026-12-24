-- Schema v23: file work a removal owes the jobs it took off the list
-- (ARCHITECTURE §9.2). A row is written in the transaction that deletes
-- its job and deleted once the work is done, so a start finishes what a
-- crash or a stop cut short. `kind` is `trash` (the finished file goes to
-- the Trash) or `discard` (the part is deleted); `path` is the file's
-- target path. No key ties a row to `jobs`: its job is gone by then.
-- `attempts` counts the starts whose disk refused the work; a start reads
-- rows by it, then by job, so refused rows wait behind untried ones.

CREATE TABLE removal_work (
    job_id    TEXT PRIMARY KEY,
    kind      TEXT NOT NULL,
    path      TEXT NOT NULL,
    attempts  INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX removal_work_by_attempts ON removal_work (attempts, job_id);
