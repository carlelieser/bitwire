-- Schema v16: history search ignores every accent of a Latin letter
-- (FEATURES F-3.4), so "tieng" finds "Tiếng"; the default tokenizer kept
-- letters that carry two. The index is rebuilt from the jobs.

DROP TRIGGER jobs_fts_insert;
DROP TRIGGER jobs_fts_delete;
DROP TRIGGER jobs_fts_update;
DROP TABLE jobs_fts;

CREATE VIRTUAL TABLE jobs_fts USING fts5 (
    name, input, content = 'jobs', content_rowid = 'rowid', tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER jobs_fts_insert AFTER INSERT ON jobs BEGIN
    INSERT INTO jobs_fts (rowid, name, input) VALUES (new.rowid, new.name, new.input);
END;

CREATE TRIGGER jobs_fts_delete AFTER DELETE ON jobs BEGIN
    INSERT INTO jobs_fts (jobs_fts, rowid, name, input) VALUES ('delete', old.rowid, old.name, old.input);
END;

CREATE TRIGGER jobs_fts_update AFTER UPDATE OF name, input ON jobs BEGIN
    INSERT INTO jobs_fts (jobs_fts, rowid, name, input) VALUES ('delete', old.rowid, old.name, old.input);
    INSERT INTO jobs_fts (rowid, name, input) VALUES (new.rowid, new.name, new.input);
END;

INSERT INTO jobs_fts (jobs_fts) VALUES ('rebuild');
