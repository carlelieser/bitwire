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
- The `torrent` feature pulls in Boost's headers; it needs no OpenSSL (see
  the addendum).
- C++ code weakens memory safety and build reproducibility. The roadmap
  mitigates this by confining it to one feature-gated crate, vendoring and
  pinning sources, and fuzzing the FFI boundary (the fuzz targets include the
  torrent FFI boundary).
- The spike must link statically and pass a loopback transfer on all six
  desktop targets before v0.3 work relies on it.
- If BitTorrent effort runs over, the roadmap allows it to slip to v0.3.x
  without blocking v0.4.

Engine builds without the `torrent` feature stay pure Rust.

## Addendum: how the sources are vendored and built

Decided when the adapter was built; it replaces the Decision's "pulls in
Boost and OpenSSL" consequence.

**Pinned sources.** Two release archives from their official upstreams,
each checked against a SHA-256 recorded in the repository
(`crates/bw-adapter-torrent/vendor/sources.toml`) before a byte of it is
unpacked:

| Source | Archive | Bytes | SHA-256 | License |
| --- | --- | --- | --- | --- |
| libtorrent-rasterbar 2.0.16 | `github.com/arvidn/libtorrent/releases/download/v2.0.16/libtorrent-rasterbar-2.0.16.tar.gz` | 4,797,821 | `8463b8d786141c3923dbf54ab34e5c3312af9913b591239cb0e30f66ead34b9b` | BSD-3-Clause |
| Boost 1.93.0, headers | `github.com/boostorg/boost/releases/download/boost-1.93.0/boost-1.93.0-b2-nodocs.tar.gz` | 75,910,393 | `cf649f7bb8113fcafbe5741727e70b39101c231247d20155a180de6c8f4ddb1d` | BSL-1.0 |

The libtorrent sum is the one GitHub records for the release asset; the
Boost sum matches the `.sha256` file Boost publishes beside its archive.
2.0.x is the maintained stable series; 2.1 changes the disk interface the
adapter implements, so moving to it is a decision of its own.

**Headers only from Boost.** libtorrent 2.0 uses Asio, System,
Multiprecision, Multi-Index, Optional, Variant, CRC, Pool, Intrusive, and
their dependencies, all header-only since Boost 1.69: no Boost library is
built or linked. Only the archive's `boost/` folder and its license are
unpacked (189 MB on disk, never in the repository).

**No OpenSSL.** libtorrent is built without TLS. It hashes with the
system's library where there is one (CommonCrypto on macOS, CryptoAPI on
Windows) and with its built-in SHA-1 and SHA-256 elsewhere; peer
encryption (MSE/PE) uses its built-in RC4 and Boost.Multiprecision's
Diffie-Hellman. libtorrent therefore makes no HTTP request: trackers are
announced by the engine in Rust, over HTTP(S) through the request rules,
proxy settings, and TLS stack every HTTP job uses, and over UDP (BEP 15)
under the same private-network rules; the peers they return are handed to
libtorrent. Web seeds (BEP 19) are not passed to libtorrent, which would
fetch them outside those rules (FEATURES F-2.10). DHT, PEX, and LSD stay
in libtorrent.

**Fetched once, built offline.** Neither archive is in the repository:
together they unpack to about 210 MB, which every clone would carry for a
feature most builds leave off, and Boost has no single repository a
submodule could pin. An xtask command, `vendor-torrent`, downloads both
archives over HTTPS, checks their sums, and unpacks them into
`.vendor/torrent/` (ignored by git), refusing links and any entry that
would land outside that folder; with `--from <folder>` it takes archives
already on disk, so a packager or a cache supplies them without a network.
The build script never touches the network: it compiles from that folder
(or `BITWIRE_TORRENT_VENDOR`) only when the sums recorded there are the
pinned ones, and otherwise fails naming the command to run. Nothing in
either archive is run: the sources are compiled by the `cc` crate from a
file list and definitions kept in the adapter, never by their own build
files.

**Feature-gated twice.** `bw-adapter-torrent` is a workspace member, so its
Rust (the tracker client, the storage bridge, the settings map) builds and
is tested by the ordinary workspace run like any crate. Its C++ and the
`cxx` bridge build only with its `libtorrent` feature, which `bw-engine`'s
`torrent` feature turns on: the default build compiles no C++. The
feature's checks are a second, explicit run of the adapter's tests with
`--features libtorrent`. The `cc` crate compiles through sccache when the
build runs under it, so a warm feature build reuses the C++ objects.

**Notices.** cargo-deny sees only crates, so these two are listed by hand:
a package built with the feature carries libtorrent's `COPYING` and
Boost's `LICENSE_1_0.txt` in `THIRD_PARTY_LICENSES` (ARCHITECTURE §15).
Both licenses are compatible with MIT distribution (SPEC §9).

## Addendum: where the tracker client lives

Decided when the engine's announces were built; it corrects "Its Rust
(the tracker client, ...)" in the addendum above. The engine announces
through `TrackerPort` (ARCHITECTURE §6), which `bw-adapter-http`
implements as `TrackerClient`, not `bw-adapter-torrent`. Adapters do not
depend on one another (`xtask check-layers`), and an HTTP(S) announce
needs that adapter's TLS stack and name lookup, so the client sits beside
them, with the same certificate checks. It also builds in every engine,
with or without the torrent feature, and its tests run with the ordinary
workspace run. `bw-adapter-torrent` is not on this branch: it is built
by its own pull requests (the vendoring and build, the disk jobs over
`StoragePort`, and the session bridge), and the plan for it is to keep
the storage bridge, the settings map, and the `cxx` bridge, and to make
no tracker request. What exists here is the engine side: `SwarmPort`,
`TrackerPort`, and `TrackerClient` in `bw-adapter-http`.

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
