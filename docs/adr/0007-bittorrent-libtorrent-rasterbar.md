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
Diffie-Hellman, so no system crypto library is needed anywhere. Without
TLS, libtorrent has no SSL torrents, no SSL peer connections, and no HTTPS
trackers or web seeds. It still has a plain HTTP client, used for HTTP
trackers, web seeds, and UPnP, so it is kept from making a request of its
own by what it is given and how it is set, not by the build: the adapter
never passes it a tracker or web seed URL (it is handed none, ADR-0004),
and UPnP and NAT-PMP are off. Trackers are announced by the engine in
Rust, over HTTP(S) through the request rules, proxy settings, and TLS
stack every HTTP job uses, and over UDP (BEP 15) under the same
private-network rules; the peers they return are handed to the session
(`SwarmSession::add_peers`). Web seeds (BEP 19) are not used yet (FEATURES
F-2.10). DHT, PEX, and LSD stay in libtorrent.

**Fetched once, built offline.** Neither archive is in the repository:
together they unpack to about 195 MB (189 MB of Boost headers, 6 MB of
libtorrent), which every clone would carry for a feature most builds leave
off, and Boost has no single repository a submodule could pin.
`cargo xtask vendor-torrent` reads the pins, downloads each archive with
the system's `curl` over HTTPS only (redirects included) from a URL that
must start with one of the projects' own release locations, checks its
size and SHA-256 before a byte of it is unpacked, and unpacks only the
pinned folders of it into `.vendor/torrent/<name>` (ignored by git, or the
folder `BITWIRE_TORRENT_VENDOR` names). It takes plain files and folders
only: a link in a kept folder, or any entry whose path would leave the
archive's folder, refuses the whole archive. The unpacked tree replaces the
old one only once every entry is out, and the archive's sum is recorded
beside it (`<name>.sha256`) last. With `--from <folder>` it takes the
archives from a folder under their file names, so a packager or a cache
supplies them without a network.

**Built by the `cc` crate.** The build script never touches the network
and runs nothing from the archives: it compiles only when every recorded
sum is the pinned one, and otherwise fails naming the command to run. It
compiles every `.cpp` file of the folders libtorrent's CMake build
compiles (`src`, `src/kademlia`, `src/ed25519`, and the two files of
`deps/try_signal`), sorted, into one static library, with CMake's
definitions and these left out: deprecated calls (`TORRENT_NO_DEPRECATE`),
I2P, logging alerts, and torrents that share files with other torrents.
The definitions and file list are in `build/compile.rs`. Every flag is
fixed rather than taken from the profile, so debug and release builds
compile the same objects: C++17, `-O2`, no debug info, hidden symbols,
`-ffile-prefix-map` over the vendored folder, and on MSVC `/bigobj
/permissive- /utf-8 /Zc:__cplusplus /EHsc`. libtorrent's own warnings are
silenced; the bridge is compiled with warnings as errors. The system
libraries linked are CMake's: CoreFoundation and SystemConfiguration on
macOS, `bcrypt`, `mswsock`, `ws2_32`, `iphlpapi`, and `crypt32` on
Windows. The `cc` crate compiles through sccache when cargo runs under it,
so a rebuild reuses the C++ objects: on an M-series Mac with 10 cores a
cold build of the 171 files takes about a minute, and a rebuild after
cleaning the crate about three seconds.

**Feature-gated twice.** `bw-adapter-torrent` is a workspace member, so its
Rust builds and is tested by the ordinary workspace run like any crate.
Its C++, and `cxx`, `cxx-build`, and `cc`, are optional dependencies of
its `libtorrent` feature: the default build compiles no C++. The
feature's checks are a second, explicit run (CONTRIBUTING, "The
libtorrent feature"):

```sh
cargo xtask vendor-torrent
cargo build -p bw-adapter-torrent --features libtorrent --all-targets --locked
cargo clippy -p bw-adapter-torrent --features libtorrent --all-targets --locked -- -D warnings
cargo nextest run -p bw-adapter-torrent --features libtorrent --locked --no-fail-fast
```

**Notices.** cargo-deny sees only crates, so these two are listed by hand:
a package built with the feature carries libtorrent's `COPYING` and
Boost's `LICENSE_1_0.txt` in `THIRD_PARTY_LICENSES` (ARCHITECTURE §15,
RELEASING "Third-party notices"). Both licenses are compatible with MIT
distribution (SPEC §9).

## Addendum: the bridge and the session

Built in `bw-adapter-torrent` (`src/ffi.rs`, `cpp/bridge.cc`,
`src/host.rs`, `src/session.rs`, `src/disk`).

**A narrow bridge.** Only plain records cross it: a session's settings,
a torrent to add (its bencoded info dictionary and piece layers, the
pieces already verified, file priorities, and peer addresses), per-torrent
rates, disk jobs and their results, and alerts copied out of libtorrent's
queue. No libtorrent type reaches Rust. Every C++ function is `noexcept`
and catches every exception, reporting it in its result; every Rust
function libtorrent calls only queues work and cannot unwind, since `cxx`
aborts on a panic there. A `Session` holds all of its state, so the crate
has no global state; the one static is a stateless allocator that frees
read buffers, which may outlive their session.

**Threads and ownership.** libtorrent runs one network thread per session.
It calls the disk interface and the alert wake-up there, and both only
queue work: a disk job goes over an unbounded channel to the torrent's
Rust worker, which runs jobs in order through `StoragePort` on the
engine's runtime. A worker's result is posted back to the network thread
through a shared object guarded by a mutex and an `aborted` flag, so
nothing is posted after the disk interface aborts. libtorrent's handler
tables are touched on the network thread only. Calls that wait for the
network thread (adding a torrent, reading its pieces or metadata) run on
the blocking pool. The session owns the Rust host the network thread
calls, and destroys it only after that thread has been joined.

**Every job completes.** libtorrent cannot finish shutting down while a
peer waits on a disk job, so every job it hands over completes: one
queued when its worker stops, or when the runtime is dropped, completes
as a failure, and so do reads held back while uploading is off. Without
this, a session dropped mid-transfer never ends.

**Shutdown.** `Session::shutdown` aborts libtorrent through its session
proxy, joins the network thread on the blocking pool, and then waits for
every disk worker to finish and flush its parts. A session dropped without
it does the same on the blocking pool, so traffic still stops.

**The disk.** Each torrent's piece space maps onto the parts the core
gave it; padding, and the gaps v2 leaves before each file, read as zeros
and are never written. A byte of a file without a part is refused. v1
pieces hash with SHA-1 over the whole piece, and v2 blocks with SHA-256.
Back-pressure follows libtorrent's own watermark: written bytes not yet
done count against `max_queued_disk_bytes`, and peers resume once the
count falls to half. A failed write or read reaches libtorrent as an
error code, and the storage's own `StorageError` is kept for the session
to report, so a full disk is the core's `NoSpace`. Moving, renaming, and
deleting files are refused; checking files trusts the core's verified
pieces, which libtorrent takes as resume data, and libtorrent's own part
file is never used.

**Settings.** Encryption is preferred, not required (RC4 preferred over
plaintext). uTP and TCP are on, UPnP and NAT-PMP off, and DHT and LSD as
the caller asks. A private torrent never uses DHT, PEX, or LSD. A torrent
gets no tracker or web seed. libtorrent is given only the info dictionary
the core checked and its v2 piece layers (`torrent_file::of`). The bridge
clears any tracker or web seed again anyway, and overrides both lists with
empty ones. Peers come only from `add_peers`. The peer id prefix is `-BW0000-` and the client name
`Bitwire` (FEATURES F-2.10, "Peer identity"); they hide Bitwire's release,
not libtorrent, whose extension names and DHT version field still show. `max_metadata_size` and
libtorrent's own decode bounds are the core's (`torrent::limits`). The
interface outgoing connections bind to is a setting no caller sets yet.

**Rates.** libtorrent reads a limit of 0 as no limit, so `Some(0)` is
mapped explicitly: no download puts the torrent in upload mode, where no
piece is requested; no upload holds every read for peers until uploading
is on again, so no payload byte is sent.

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
