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
- The build and the `cxx` bridge are de-risked by a spike in v0.2 on macOS arm64 and x64 and Linux arm64. BitTorrent itself ships in v0.3.

## Consequences

Positive:

- It is the only maintained implementation that covers v2/hybrid, uTP, DHT,
  PEX, and LSD.
- Its pluggable disk interface fits `StoragePort` directly.
- A mature backend lowers the risk that BitTorrent takes more effort than
  estimated.

Negative / costs:

- A C++ toolchain is required to build the feature.
- The adapter's `libtorrent` feature pulls in Boost's headers; it needs no
  OpenSSL (see the addendum).
- C++ code weakens memory safety and build reproducibility. The roadmap
  mitigates this by confining it to one feature-gated crate, vendoring and
  pinning sources, and fuzzing the FFI boundary (the fuzz targets include the
  torrent FFI boundary).
- The spike must link statically and pass a loopback transfer on macOS arm64, macOS x64 and Linux arm64 before v0.3 work relies on it; Linux x64 and Windows are not run (Spike result, below).
- If BitTorrent effort runs over, the roadmap allows it to slip to v0.3.x
  without blocking v0.4.

Builds without the adapter's `libtorrent` feature stay pure Rust.

## Addendum: how the sources are vendored and built

Decided before the adapter is built; it replaces the Decision's "pulls in
Boost and OpenSSL" consequence. What follows is the design the adapter is
to follow: none of the files, commands, or checks it names exists yet.

**Pinned sources.** Two release archives from their official upstreams,
each to be checked against a SHA-256 recorded in the repository
(`crates/bw-adapter-torrent/vendor/sources.toml`, added with the adapter)
before a byte of it is unpacked:

| Source | Archive | Bytes | SHA-256 | License |
| --- | --- | --- | --- | --- |
| libtorrent-rasterbar 2.0.16 | `github.com/arvidn/libtorrent/releases/download/v2.0.16/libtorrent-rasterbar-2.0.16.tar.gz` | 4,797,821 | `8463b8d786141c3923dbf54ab34e5c3312af9913b591239cb0e30f66ead34b9b` | BSD-3-Clause, with parts under others (see Notices) |
| Boost 1.93.0, headers | `github.com/boostorg/boost/releases/download/boost-1.93.0/boost-1.93.0-b2-nodocs.tar.gz` | 75,910,393 | `cf649f7bb8113fcafbe5741727e70b39101c231247d20155a180de6c8f4ddb1d` | BSL-1.0 |

Each unpacked tree is pinned as well, by the SHA-256 of its manifest
(`tree_sha256`): `1ea2ff62076201530d018b81056dbcc699b7db78da6d72371862ad489030a715`
for libtorrent's 457 files, `91c3aafa797de58c369748a6a5e40d14601bd43e434bdbe929a324a83c12cce4`
for Boost's 16,625. Both were computed from the verified archives by the
xtask and, separately, by an independent script over the same trees.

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
system's library where there is one (CommonCrypto on macOS, CNG's
`bcrypt` on Windows 10 and later, as `_WIN32_WINNT` 0x0A00 selects in its
`config.hpp`) and with its built-in SHA-1 and SHA-256 elsewhere; peer
encryption (MSE/PE) uses its built-in RC4 and Boost.Multiprecision's
Diffie-Hellman, so no system crypto library is needed anywhere.
That encryption is obfuscation, not confidentiality: MSE authenticates
no one, its RC4 keys come from a Diffie-Hellman exchange that anyone on
the path can take part in, and libtorrent draws the exchange's secret,
peer ids, and padding from a thread-local `std::mt19937`
(`aux::random_bytes`), not from the system's secure generator. It hides
the BitTorrent handshake from simple traffic shaping and nothing more;
FEATURES F-2.10's "encryption preferred" means this. Without
TLS, libtorrent has no SSL torrents, no SSL peer connections, and no HTTPS
trackers or web seeds. It still has a plain HTTP client, used for HTTP
trackers, web seeds, and UPnP, so it is kept from making a request of its
own by what it is given and how it is set, not by the build: the adapter
never passes it a tracker or web seed URL (`SwarmJob` carries neither,
ADR-0004), and UPnP and NAT-PMP are off. Trackers are announced by the
engine in Rust, over HTTP(S) through the request rules, proxy settings,
and TLS stack every HTTP job uses, and over UDP (BEP 15) under the same
private-network rules; the peers they return are handed to the session
(`SwarmSession::add_peers`). Web seeds (BEP 19) are not fetched by
libtorrent, which would fetch them outside those rules (FEATURES F-2.10).
DHT, PEX, and LSD stay in libtorrent, off for a private torrent.

**Fetched once, built offline.** Neither archive is in the repository:
together they unpack to about 195 MB (189 MB of Boost headers, 6 MB of
libtorrent), which every clone would carry for a feature most builds leave
off, and Boost has no single repository a submodule could pin.
`cargo xtask vendor-torrent` reads the pins and downloads each archive
with the system's `curl`, run with `-q` first so no `~/.curlrc` is read,
over HTTPS only (redirects included, at most three), with
`--max-filesize` set to the pinned size and URL globbing off. A pinned URL
must be `https://`, on exactly one of the projects' own hosts
(`github.com`, `archives.boost.io`), below that project's release path,
with no user name, port, query, fragment, `%` escape, backslash, `..`, or
empty segment (`xtask/src/vendor/fetch.rs`). The archive is then read
once, into a private copy beside the tree (`.<name>.archive`, mode 0600)
whose size and SHA-256 are checked on the bytes copied; only that copy,
through the same open handle, is unpacked, so swapping or rewriting the
downloaded file after the check changes nothing. Only the pinned folders
are unpacked, into `.vendor/torrent/<name>` (ignored by git, or the folder
`BITWIRE_TORRENT_VENDOR` names). It takes plain files and folders only: a
link in a kept folder, or any entry whose path would leave the archive's
folder, refuses the whole archive. The tree is unpacked beside the old one
and listed: its manifest, one line per file sorted by path with its
SHA-256, size, and path (`xtask/src/vendor/tree.rs`), must hash to the
pinned `tree_sha256`, or nothing is replaced. The tree then takes the old
one's place and its manifest is recorded beside it (`<name>.manifest`)
last. A tree that is already the pinned one, with its manifest, is left
alone. With `--from <folder>` it takes the archives from a folder under
their file names, so a packager or a cache supplies them without a
network.

**Built by the `cc` crate.** The build script never touches the network
and runs nothing from the archives. Each time it runs it lists and hashes
every file of each tree it compiles from, the `.vendor/torrent` trees or
the folder `BITWIRE_TORRENT_VENDOR` names, with the same `tree.rs` the
xtask uses, and compiles nothing unless each manifest hashes to its pinned
`tree_sha256`; otherwise it fails naming the first file that is missing,
extra, or changed (from the recorded manifest, when that is the pinned
one) and the command to run. It asks cargo to run it again whenever a
file in the trees changes. The check costs about 2 to 5 seconds per run
(17,082 files, 195 MB, hashed on a 10-core M-series Mac); a run of the
build script with sccache serving every C++ object took 4.2 seconds in
all.
The check has one window it does not close: a process running as the same
user could rewrite a source file between the build script's hash pass and
the compiler reading it. The check protects against a poisoned cache or
archive, not against a hostile process of the same user.

It compiles every `.cpp` file of the folders libtorrent's CMake build
compiles (`src`, `src/kademlia`, `src/ed25519`, and the two files of
`deps/try_signal`), sorted, into one static library: 167 files (135 in
`src`, `pe_crypto.cpp` among them, 20 in `src/kademlia`, 10 in
`src/ed25519`, 2 in `deps/try_signal`). It uses CMake's definitions, with
these parts left out by libtorrent's documented switches: deprecated
calls (`TORRENT_NO_DEPRECATE`), I2P, logging alerts, torrents that share
files with other torrents, piece deadlines (`TORRENT_DISABLE_STREAMING`),
and memory-mapped storage (`TORRENT_HAVE_MMAP=0`). Piece deadlines are
`set_piece_deadline`, for streaming playback; F-2.10's sequential mode is
libtorrent's `sequential_download` flag, which picks pieces in order
through the piece picker and needs no deadline, so a preview works
without them; a feature that streams with deadlines turns the switch
back on. The adapter replaces libtorrent's storage with its own over
`StoragePort`; the disk backend that does so arrives in the next change of
the stack (#177), and this one installs no storage. Either way the
memory-mapped storage is never used; it is not compiled either: mmap is off (`TORRENT_HAVE_MMAP=0`) and, on Windows, so
is `MapViewOfFile` storage (`TORRENT_HAVE_MAP_VIEW_OF_FILE=0`, guarded by
`#ifndef` in `config.hpp` like the mmap switch), in every file the build
compiles. libtorrent's POSIX storage has no switch and stays compiled.
The definitions and file list
are in `build/compile.rs`. The flags set there do not follow the profile,
so debug and release builds compile the same objects: C++17, `-O2`, no
debug info, hidden symbols, `-ffile-prefix-map` over the vendored folder,
and on MSVC `/bigobj /permissive- /utf-8 /Zc:__cplusplus /EHsc`. The `cc`
crate still adds the compiler and flags the environment names (`CXX`,
`CXXFLAGS`, `CPPFLAGS`, and their per-target forms), so a packager can
choose the compiler; nothing in the repository sets them. libtorrent's
own warnings are silenced; the bridge is compiled with warnings as
errors. The system libraries linked are CMake's: CoreFoundation and
SystemConfiguration on macOS, `bcrypt`, `mswsock`, `ws2_32`, `iphlpapi`,
and `crypt32` on Windows. The `cc` crate compiles through sccache when
cargo runs under it, so a rebuild reuses the C++ objects.

**Hardened.** libtorrent parses what peers send, so its C++ and the
bridge are built with the checks that cost little at run time. With GCC
and Clang: `-fstack-protector-strong`; `_FORTIFY_SOURCE=2` (after
`-U_FORTIFY_SOURCE`, so a platform default does not clash), which the
`-O2` build makes effective; the standard library's cheap bounds checks,
`_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST` for libc++ (the
macro its `__configuration/hardening.h` documents; Apple clang 21's
libc++ refuses the older `_LIBCPP_ENABLE_ASSERTIONS` with an error) and
`_GLIBCXX_ASSERTIONS` for libstdc++, each ignored by the other library; and control-flow protection where the
compiler takes it, `-fcf-protection=full` on x86-64 and
`-mbranch-protection=standard` on Arm64 Linux, none on Apple targets,
whose arm64 ABI uses neither. CET and BTI are enforced only when every
object in the binary is marked, and stable Rust does not mark its own, so
on today's toolchain these two flags are inert in the final program and
are kept for when it does. On MSVC: `/guard:cf` and `/sdl`; control-flow
guard also needs the final link's `/guard:cf`, which a library's build
script cannot set. Measured on the same Mac, cold (every C++ object an
sccache miss): 57.4 seconds before these flags and switches, the first
build in its worktree, which also compiled the build script's Rust
dependencies; 39.2 seconds after, with those already built. The machine
was shared with other builds, so the two figures bound a cold build at
under a minute but do not isolate what the flags cost.

libtorrent's own asserts stay off (`NDEBUG`, so `TORRENT_USE_ASSERTS` is
0). Its build documentation calls the debug build's asserts and
invariant checks "pretty expensive" and has a release build turn them
off; its `production` mode only logs a failure, with a backtrace, to
`asserts.log` in the process's working folder and carries on, so it
would write a file the engine never writes and stop nothing. The
standard library's hardening above is the run-time checking kept.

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

**Notices.** cargo-deny sees only crates, so the C++ is listed by hand in
RELEASING, "Third-party notices", which a package built with the feature
carries in `THIRD_PARTY_LICENSES` (ARCHITECTURE §15). What each platform
compiles, read from the vendored sources:

| Code | License | Compiled on |
| --- | --- | --- |
| libtorrent | BSD-3-Clause | every platform |
| `src/puff.cpp` (Mark Adler's inflate) | zlib-style (`include/libtorrent/puff.hpp`) | every platform |
| `src/ed25519` | zlib (Orson Peters) and public domain | every platform |
| `deps/try_signal` | BSD-3-Clause | every platform |
| Boost headers | BSL-1.0 | every platform |
| `src/sha1.cpp`, `src/sha256.cpp` | public domain | Linux only: macOS hashes with CommonCrypto and Windows with CNG, and both files compile to nothing there |
| `include/libtorrent/aux_/route.h` | APSL-2.0 and 4-clause BSD (with the advertising clause) | Apple targets only |

BSD-3-Clause, BSL-1.0, zlib, and public domain code are compatible with
MIT distribution (SPEC §9). `route.h` is not settled. `src/enum_net.cpp`
includes it when `TORRENT_USE_SYSCTL` is set, which `config.hpp` sets on
Apple targets with no override, and picks it over the SDK's
`<net/route.h>` whenever `TARGET_OS_IPHONE` is defined, which macOS's
`TargetConditionals.h` does (as 0); a preprocessor run of `enum_net.cpp`
with the build's definitions confirms it. No documented libtorrent option
avoids it without changing behaviour: turning sysctl off drops the route
table libtorrent reads when it opens its listen sockets.
The SDK's own `<net/route.h>` is the same Apple header under the same
APSL-2.0. Linux uses netlink and Windows `GetIpForwardTable`, so neither
compiles it. Whether a macOS package may ship it is the maintainer's
decision before one does (TODO, "Needs the maintainer"); until then
`deny.toml`'s allow list, which covers crates only, does not name
APSL-2.0.

## Addendum: the bridge and the session

Built in `bw-adapter-torrent` (`src/ffi.rs`, `cpp`, `src/host`,
`src/session`, `src/disk`).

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
queued when its worker stops, and the one it is in the middle of when its
worker is dropped (with the runtime, say), complete as failures, and so do
reads held back while uploading is off. Such failures are not the
storage's, so none becomes the torrent's storage failure. Without this, a
session dropped mid-transfer never ends.

**Shutdown.** `Session::shutdown` removes each torrent, waiting until its
jobs are done and its parts flushed, then aborts libtorrent through its
session proxy and waits until the network thread has ended
(`Session::ended`). Removing a torrent whose files go waits for its disk
fence, so no write still queued in libtorrent lands after its parts are
deleted; it does not flush them, as they are deleted. Leaving and shutting
down flush the parts, and the flush's failure is the torrent's storage
failure. A session dropped without it waits for nothing: every
disk job fails at once, and the network thread is joined on a thread of
its own, not the blocking pool, since a runtime that is ending runs no new
blocking task (tokio drops one spawned after its shutdown began, on the
caller's thread). A flushing fence that fails is the torrent's storage
failure: libtorrent's fences take no error.

**The disk.** Each torrent's piece space maps onto the parts the core
gave it; padding, and the gaps v2 leaves before each file, read as zeros
and are never written. A byte of a file without a part is refused. v1
pieces hash with SHA-1 over the whole piece, and v2 blocks with SHA-256.
Clearing a failed piece, checking files, and setting file priorities
go through the worker in order, after the torrent's jobs before them. A
read or hash result of another size than libtorrent asked for fails its
job, and no allocation failure on the network thread lets an exception
out of the disk interface. Back-pressure follows libtorrent's own watermark: written bytes not yet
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
empty ones. Peers come only from `add_peers`. The peer id prefix (`-BV` and the
release, built by `identity` from the crate's version), the handshake's
client name `Bitwire <version>`, and the user agent `Bitwire/<version>`
are FEATURES F-2.10's "Peer identity"; libtorrent's extension names and
DHT version field still show. `max_metadata_size` and
libtorrent's own decode bounds are the core's (`torrent::limits`). The
interface outgoing connections bind to is a setting no caller sets yet.

**Rates.** libtorrent reads a limit of 0 as no limit, so `Some(0)` is
mapped explicitly: no download puts the torrent in upload mode, where no
piece is requested; no upload holds the reads peers ask for until
uploading is on again, so no payload byte is sent. Each held read keeps
its peer's connection in memory, so a torrent holds at most
`max_held_reads` (256) and refuses the oldest past it; libtorrent rejects
that request, and the peer may ask again later. A job never run, refused
or at the end, reaches libtorrent as aborted, so it pauses no torrent and
reports no error.

**Adding.** A torrent is added once: a second add is refused, and an add
whose caller stopped waiting removes its torrent again. libtorrent's
reading of the torrent must match the core's (piece length and count,
each file's size and place), or the add is refused: the layout and the
priorities are the core's. Calls on a running torrent never wait on the
network thread; the session keeps each torrent's file list itself.

**Selection.** A torrent with every piece it wants keeps its connections
to seeds (libtorrent would close them, and not dial them again for a
minute), since the core may select more files at any time. Local peers
may share one address, as several on one machine do; public ones may
not.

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

## Addendum: spike result

Recorded 2026-12-24 (Architect, A-153) from `docs/TODO.md` "Not verified yet" and the libtorrent tests on main. The v0.2 exit criterion is judged on the targets marked as judged. The others are not run on the project's host, and the criterion makes no claim for them (ROADMAP v0.2, exit criteria).

| Target | Judged | Status | Evidence |
| --- | --- | --- | --- |
| `aarch64-apple-darwin` | Yes | MET | libtorrent (`torrent_rasterbar`) and the bridge (`bw_torrent_bridge`) are each compiled with Apple clang into a static library and linked, and `bw-adapter-torrent`'s tests pass with the `libtorrent` feature, including transfers between two of its own sessions on 127.0.0.1 |
| `x86_64-apple-darwin` | Yes | NOT RUN | Not built for this target. Planned under Rosetta on the project's host (#369) |
| `aarch64-unknown-linux-gnu` | Yes | NOT RUN | The GCC and Clang flags are written from libtorrent's CMake build and never compiled. Planned in the Linux arm64 QA guest (#368) |
| `x86_64-unknown-linux-gnu` | No | NOT RUN | No x64 guest is run (ADR-0014) |
| `x86_64-pc-windows-msvc` | No | NOT RUN | No Windows SDK or Windows guest. The MSVC flags, definitions and system libraries are written, never compiled |
| `aarch64-pc-windows-msvc` | No | NOT RUN | As `x86_64-pc-windows-msvc` |

A row changes to MET only with the run's evidence: the commit, the date, the host or guest, and the test command. Each change is a new line in this addendum, never an edit of the line above.

Not part of the spike, and left to v0.3's exit: interoperation with Transmission and qBittorrent peers, and a public swarm (TODO "Not verified yet").
