# ADR-0006: SQLite + Roaring bitmaps for segment state

- Status: Accepted

## Context

G2 requires every download to resume after a crash, sleep, network change, or
reboot without re-fetching checkpointed bytes. NFR-R1 makes that concrete:
killing the engine at any point loses at most the last 2 s of progress per
job, with zero corrupt files. Principle 5 says every state transition is
defined by what is on disk.

Progress is tracked per resource as a `SegmentMap`: a bitmap of completed
64 KiB blocks plus in-flight ranges. Large files have many blocks, and the
map changes constantly while a download runs. The engine also stores jobs,
queues, sources, checksums, encrypted request contexts, host profiles,
plugins, tokens, settings, and searchable history.

G6 limits the engine's idle footprint, and the engine must run on desktops
and headless NAS boxes with no administration.

## Decision

- `StatePort` is implemented by `bw-store-sqlite`: one database per engine,
  `<data_dir>/bitwire.db`, in WAL mode with `synchronous=NORMAL`.
- `rusqlite` with bundled SQLite and FTS5; FTS5 indexes history search.
- Segment maps are Roaring bitmaps of block indices, stored in a `BLOB`
  column.
- The `Checkpointer` runs once per second. For every job with new blocks it
  syncs the part file, then commits all changed segment maps in one SQLite
  transaction. The persisted map never claims bytes the OS has not accepted
  as durable.
- One `StateWriter` thread is the only SQLite writer. Reads use a small
  read-only connection pool.
- Migrations are embedded (`refinery`), forward-only, and run in a
  transaction at startup. Before migrating, the engine writes a
  `VACUUM INTO` backup and keeps the two newest.
- The engine refuses to start on a newer schema than it knows.

## Consequences

Positive:

- Checkpoints are transactional and live in one file.
- Roaring bitmaps keep segment maps compact for large files.
- One file is easy to back up, restore (`bitwired --restore-backup`), and
  roll back with a release.
- No database server to install or operate.

Negative / costs:

- After power loss the database may roll back to its last WAL sync. This can
  only under-report progress, never over-report it.
- All writes go through one thread. The design depends on batching changes
  into one transaction per checkpoint.
- Migrations are release work: NFR-R4 requires a test from a fixture database
  of every prior release.
- A downgraded engine cannot open a newer schema; the user must restore a
  backup.
- `StatePort` is core infrastructure and is not pluggable.

## Alternatives considered

The docs name no alternative store. The decision rules out:

- Progress held only in memory.
- A separate database server or a multi-file state format.
- Clients or plugins writing engine state.

## References

- [ARCHITECTURE §1 Principles](../ARCHITECTURE.md#1-principles)
- [ARCHITECTURE §5 Domain model](../ARCHITECTURE.md#5-domain-model)
- [ARCHITECTURE §7.1 Concurrency model](../ARCHITECTURE.md#71-concurrency-model)
- [ARCHITECTURE §7.5 Disk I/O](../ARCHITECTURE.md#75-disk-io)
- [ARCHITECTURE §8.1 Engine state (SQLite)](../ARCHITECTURE.md#81-engine-state-sqlite)
- [ARCHITECTURE §13 Key dependencies](../ARCHITECTURE.md#13-key-dependencies)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §2.1 Goals](../SPEC.md#21-goals)
- [SPEC §6.2 Reliability](../SPEC.md#62-reliability)
- [PLUGINS non-goals](../PLUGINS.md#non-goals)
