-- Schema v21: what a torrent job keeps beside its row (FEATURES F-2.10,
-- ARCHITECTURE §8.1). `torrents` holds the torrent, written when the job
-- is added or a magnet link's metadata arrives: a `.torrent` file's bytes
-- (`kind` 'torrent') or the info dictionary peers sent ('info'), and the
-- magnet link the job was added with, and where each file was placed
-- below the job's folder (`/` between components, each path ended by a NUL), so
-- a later change to name cleaning never moves a resumed torrent's files,
-- and one priority byte per file, rewritten alone when the selection
-- changes. `torrent_progress` holds what changes as the job runs, written
-- at checkpoints: the verified pieces as a BEP 3 bitfield, and the totals
-- sent and received, which never go down. Both go with their job.

CREATE TABLE torrents (
    job_id    TEXT PRIMARY KEY REFERENCES jobs (id) ON DELETE CASCADE,
    kind      TEXT,
    metainfo  BLOB,
    magnet    TEXT,
    placed     BLOB NOT NULL,
    priorities BLOB NOT NULL
);

CREATE TABLE torrent_progress (
    job_id          TEXT PRIMARY KEY REFERENCES jobs (id) ON DELETE CASCADE,
    pieces          INTEGER NOT NULL,
    have            BLOB NOT NULL,
    uploaded        INTEGER NOT NULL,
    downloaded      INTEGER NOT NULL,
    seeded_for_ms   INTEGER NOT NULL
);
