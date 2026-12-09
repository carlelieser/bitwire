# ADR-0007: BitTorrent on `libtorrent-rasterbar` 2.0 via `cxx`

- Status: Accepted

## Context

FR-T9 requires BitTorrent v1, v2, and hybrid torrents, magnet links, DHT,
PEX, and encryption. F-2.10 adds trackers (HTTP and UDP), LSD, TCP and uTP
transports, file selection, seeding limits, and interoperability with
libtorrent, Transmission, and qBittorrent peers.

ADR-0004 fixes the shape: a swarm adapter implements `ProtocolPort` and
`SwarmPort`, and writes every byte through `StoragePort`. The backend must
therefore let Bitwire supply the storage layer.

The rest of the engine is Rust, chosen for memory safety (ADR-0001). SPEC §9
requires third-party code linked into the engine to be compatible with MIT
distribution.

## Decision

- The BitTorrent backend is `libtorrent-rasterbar` 2.0, called through a
  `cxx` FFI bridge.
- Its sources are vendored and pinned, and it is statically linked.
- It is confined to one crate, `bw-adapter-torrent`, behind the `torrent`
  Cargo feature.
- The adapter implements libtorrent's `disk_interface` on top of
  `StoragePort`, so storage stays in the core.
- The libtorrent session exists only while a swarm job is active or seeding.
- The build and the `cxx` bridge are de-risked by a spike in v0.2 on every
  target. BitTorrent itself ships in v0.3.

## Consequences

Positive:

- It is the only maintained implementation that covers v2/hybrid, uTP, DHT,
  PEX, and LSD.
- Its pluggable disk interface fits `StoragePort` directly.
- A mature backend lowers the risk that BitTorrent takes more effort than
  estimated.

Negative / costs:

- A C++ toolchain is required to build the feature.
- The `torrent` feature pulls in Boost and OpenSSL (for HTTPS trackers).
- C++ code weakens memory safety and build reproducibility. The roadmap
  mitigates this by confining it to one feature-gated crate, vendoring and
  pinning sources, and fuzzing the FFI boundary (the fuzz targets include the
  torrent FFI boundary).
- The spike must link statically and pass a loopback transfer on all six
  desktop targets before v0.3 work relies on it.
- If BitTorrent effort runs over, the roadmap allows it to slip to v0.3.x
  without blocking v0.4.

Engine builds without the `torrent` feature stay pure Rust.

## Alternatives considered

- **A Rust BitTorrent crate.** Rejected: no Rust crate covers v2/hybrid, uTP,
  and LSD.

## References

- [ARCHITECTURE §6.3 `SwarmPort`](../ARCHITECTURE.md#63-swarmport)
- [ARCHITECTURE §13 Key dependencies](../ARCHITECTURE.md#13-key-dependencies)
- [ARCHITECTURE §14 Testing strategy](../ARCHITECTURE.md#14-testing-strategy)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §9 Constraints](../SPEC.md#9-constraints)
- [SPEC §10 Decisions (D1)](../SPEC.md#10-decisions)
- [FEATURES F-2.10 BitTorrent](../FEATURES.md#f-210-bittorrent--v03--fr-t9)
- [ROADMAP v0.2](../ROADMAP.md#v02--power-users-and-plugin-host)
- [ROADMAP risks](../ROADMAP.md#risks)
- [ADR-0004](0004-swarm-protocols-swarmport.md)
