# ADR-0004: Swarm protocols implement `ProtocolPort` + `SwarmPort`

- Status: Accepted

## Context

`ProtocolPort` models a transfer as "probe a source, then open byte-range
streams from it". The core plans segments, steals work between connections,
paces each chunk through token buckets, and writes through `StoragePort`.

BitTorrent does not fit that model. A torrent's data comes from many peers at
once, in pieces, with its own peer selection, pacing, and piece hashing.
Forcing it into single-source byte ranges would not work.

At the same time G4 requires HTTP, FTP, BitTorrent, and streams to share one
queue, one scheduler, and one bandwidth budget. G7 requires no network traffic
beyond what the user's jobs need. Both mean the swarm cannot run as an
independent subsystem.

## Decision

- A protocol adapter may also return a `SwarmPort` from
  `ProtocolPort::swarm()`. The default is `None`.
- `SwarmPort::join` takes the job and an `Arc<dyn StoragePort>` and returns a
  `SwarmSession`. The session emits events (`Metadata`, `PieceVerified`,
  `PieceFailed`, `Stats`, `Finished`, `Failed`, `StorageFailed`) and
  accepts `set_rates`, `set_file_priorities`, `add_peers`, and `leave`.
- **Discovery.** The engine announces to trackers itself and hands the
  peers to the session with `add_peers`; a session is never given
  trackers or web seeds.
- **Storage.** The swarm writes and reads every byte through `StoragePort`.
  The torrent adapter implements libtorrent's `disk_interface` on top of it.
- **Part store.** Bytes of a skipped file in a piece it shares with a
  selected file go to a part store the core owns and hands the session as
  a part, laid out by the core (`PartStoreLayout`), as libtorrent's own
  part file would keep them. A verified piece is therefore whole on disk
  and can be seeded; selecting the file later moves those bytes into it,
  and removing the job removes the store.
- **Progress.** `PieceVerified` sets the piece's bit in the job's bitfield
  of verified pieces, which is a torrent's progress in place of a
  `SegmentMap` (ARCHITECTURE §6.3). The piece hashes are the files'
  checksums, so `Verifying` only confirms that the bitfield holds every
  piece of the selected files.
- **Bandwidth.** The swarm paces itself. Once per second the core recomputes
  the job's share of its download and upload buckets and applies it with
  `set_rates`.
- **Scheduling.** Queue slots, pause/resume, and file selection stay in the
  core. The swarm session exists only while a swarm job is active or seeding.
- Seeding is not a job state. A `Complete` swarm job carries `is_seeding`
  until its ratio or time limit is reached, using upload buckets but no
  queue slot.
- `SwarmPort` is not exposed to plugins in 1.0.

## Consequences

Positive:

- Storage, scheduling, and budgets stay core-owned for every protocol.
- Swarm jobs share the bandwidth hierarchy with HTTP jobs. The v0.3 exit
  criteria require the combined rate under a global cap to stay within ±5%.
- No DHT, tracker, or peer traffic occurs unless a torrent job is active or
  seeding (G7).
- Progress display and resume read one bitfield of verified pieces per
  torrent, the form the session itself resumes from.

Negative / costs:

- There is a second, wider port to design, document, and test.
- Swarm sessions receive a rate, not tokens. Their share is enforced by a
  per-second recomputation, not per chunk like other adapters.
- Plugins cannot add swarm protocols in 1.0.
- Seeding needs special handling outside the state machine (`is_seeding`).

## Alternatives considered

- **Swarms behind `ProtocolPort` alone.** Rejected: peer swarms do not map
  onto single-source byte ranges.
- **A swarm library that owns its own storage, queueing, and limits.** Plainly
  ruled out by the rationale: storage, scheduling, and budgets must stay
  core-owned to meet G4 and G7.

## References

- [ARCHITECTURE §6.2 `ProtocolPort`](../ARCHITECTURE.md#62-protocolport)
- [ARCHITECTURE §6.3 `SwarmPort`](../ARCHITECTURE.md#63-swarmport)
- [ARCHITECTURE §5.1 Job state machine](../ARCHITECTURE.md#51-job-state-machine)
- [ARCHITECTURE §7.4 Bandwidth control](../ARCHITECTURE.md#74-bandwidth-control)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §2.1 Goals](../SPEC.md#21-goals)
- [PLUGINS §1 Goals (non-goals)](../PLUGINS.md#non-goals)
- [FEATURES F-2.10 BitTorrent](../FEATURES.md#f-210-bittorrent--v03--fr-t9)
- [ROADMAP v0.3](../ROADMAP.md#v03--protocols-and-plugin-registry)
- [ADR-0007](0007-bittorrent-libtorrent-rasterbar.md)
