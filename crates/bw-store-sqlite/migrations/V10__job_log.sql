-- Schema v10: the job log (FEATURES F-5.1 "Detail pane", Log). Events
-- belong to their job and leave with it; the store bounds them per job and
-- overall (ARCHITECTURE §8.1), so the ring trigger goes. The old table was
-- never written. Each job's log starts with `added`, so a log whose oldest
-- entry is anything else lost its earlier entries.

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

INSERT INTO events (at, kind, job_id, data)
SELECT created_at, 'added', id, '{"kind":"added"}' FROM jobs ORDER BY created_at, id;
