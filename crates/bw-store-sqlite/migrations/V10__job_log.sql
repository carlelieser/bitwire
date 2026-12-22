-- Schema v10: the job log (FEATURES F-5.1 "Detail pane", Log). An entry
-- of a job references it and leaves with it; an entry of no job has no
-- `job_id`. The store bounds the rows per job and overall (ARCHITECTURE
-- §8.1), so the ring trigger goes. The old table was never written. Each
-- job's log starts with `added`, so a log whose oldest entry is anything
-- else, or that is empty, lost its earlier entries.

DROP TRIGGER events_ring;
DROP TABLE events;

CREATE TABLE events (
    seq     INTEGER PRIMARY KEY AUTOINCREMENT,
    at      INTEGER NOT NULL,
    kind    TEXT NOT NULL,
    job_id  TEXT REFERENCES jobs (id) ON DELETE CASCADE,
    data    TEXT NOT NULL
);

CREATE INDEX events_by_job ON events (job_id, seq);

-- Rows per job, and of every entry under '*', so the bounds need no scan.
CREATE TABLE event_counts (
    scope   TEXT PRIMARY KEY,
    rows    INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TRIGGER events_counted AFTER INSERT ON events
BEGIN
    INSERT INTO event_counts (scope, rows) VALUES ('*', 1)
        ON CONFLICT (scope) DO UPDATE SET rows = rows + 1;
    INSERT INTO event_counts (scope, rows) SELECT NEW.job_id, 1 WHERE NEW.job_id IS NOT NULL
        ON CONFLICT (scope) DO UPDATE SET rows = rows + 1;
END;

CREATE TRIGGER events_uncounted AFTER DELETE ON events
BEGIN
    UPDATE event_counts SET rows = rows - 1 WHERE scope IN ('*', OLD.job_id);
    DELETE FROM event_counts WHERE scope = OLD.job_id AND rows = 0;
END;

-- The newest 10,000 jobs, the most rows the log keeps (ENTRIES_KEPT).
INSERT INTO events (at, kind, job_id, data)
SELECT created_at, 'added', id, '{"kind":"added"}'
FROM (SELECT id, created_at FROM jobs ORDER BY created_at DESC, id DESC LIMIT 10000)
ORDER BY created_at, id;
