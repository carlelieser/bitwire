-- Schema v14: the search index holds each job's search words as the
-- engine computes them (bw_search_words, FEATURES F-3.4), space-separated,
-- so the ascii tokenizer only splits at those spaces and SQLite's Unicode
-- tables decide nothing. Every existing job is indexed again.

DROP TRIGGER jobs_fts_insert;
DROP TRIGGER jobs_fts_delete;
DROP TRIGGER jobs_fts_update;
DROP TABLE jobs_fts;

CREATE VIRTUAL TABLE jobs_fts USING fts5 (
    words, content = '', contentless_delete = 1, tokenize = 'ascii'
);

CREATE TRIGGER jobs_fts_insert AFTER INSERT ON jobs BEGIN
    INSERT INTO jobs_fts (rowid, words) VALUES (new.rowid, bw_search_words(new.name, new.input));
END;

CREATE TRIGGER jobs_fts_delete AFTER DELETE ON jobs BEGIN
    DELETE FROM jobs_fts WHERE rowid = old.rowid;
END;

-- Every write of a job sets name and input, so only a change to either
-- indexes it again.
CREATE TRIGGER jobs_fts_update AFTER UPDATE OF name, input ON jobs
WHEN old.name IS NOT new.name OR old.input IS NOT new.input BEGIN
    DELETE FROM jobs_fts WHERE rowid = old.rowid;
    INSERT INTO jobs_fts (rowid, words) VALUES (new.rowid, bw_search_words(new.name, new.input));
END;

INSERT INTO jobs_fts (rowid, words) SELECT rowid, bw_search_words(name, input) FROM jobs;
