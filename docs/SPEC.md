# Bitwire — Product Specification

| Field    | Value                                   |
| -------- | --------------------------------------- |
| Status   | Final draft                             |
| Version  | 1.0                                     |
| Updated  | 2026-12-09                              |
| Audience | Contributors, reviewers, plugin authors |

Bitwire is a modern, fast, cross-platform download manager. It runs one
headless engine per user, exposes it to several thin clients (desktop app, CLI,
browser extension), and grows through sandboxed plugins rather than a
monolithic feature set.

## Document map

| Document                           | Answers                                                   |
| ---------------------------------- | --------------------------------------------------------- |
| [SPEC.md](SPEC.md)                 | What Bitwire is, for whom, and what "done" means          |
| [FEATURES.md](FEATURES.md)         | Every user-facing capability, with tier and acceptance    |
| [ARCHITECTURE.md](ARCHITECTURE.md) | How the system is built: layers, ports, adapters, data    |
| [PLUGINS.md](PLUGINS.md)           | How third parties extend Bitwire safely                   |
| [DESIGN.md](DESIGN.md)             | How every client looks: tokens and visual rules           |
| [ROADMAP.md](ROADMAP.md)           | When each piece ships and how each phase is exited        |

Requirement IDs defined here (`FR-*`, `NFR-*`) are referenced by the other
documents. Keywords **MUST**, **SHOULD**, **MAY** follow RFC 2119.

---

## 1. Vision

Downloading a file should be as reliable as copying one. Bitwire saturates the
link the user has, survives every interruption it can, verifies what it wrote,
and stays out of the way. Power users get a scriptable engine; everyone else
gets a fast, quiet app that just works.

### 1.1 Problem

Existing download managers tend to fall into one of three traps:

1. **Legacy desktop apps** — fast but Windows-only, closed, dated UX, ad-supported.
2. **Protocol-specific tools** — excellent at one protocol (aria2, qBittorrent,
   yt-dlp) but each with its own queue, UI, and configuration.
3. **Browser built-ins** — no segmentation, fragile resume, no scheduling,
   no verification.

### 1.2 Positioning

| Attribute     | Bitwire stance                                                   |
| ------------- | ---------------------------------------------------------------- |
| Platforms     | macOS, Windows, Linux first-class; Android and iOS after 1.0     |
| License       | Engine and clients open source (MIT); bundled third-party components (e.g. UnRAR for RAR extraction) keep their own licenses |
| Business      | No ads; telemetry and crash reports are opt-in only              |
| Extensibility | WebAssembly component plugins with capability-based permissions  |
| Interface     | One engine, many clients over a documented local API             |

## 2. Goals and non-goals

### 2.1 Goals

- **G1 Throughput.** Saturate links up to 10 Gbit/s on commodity hardware.
- **G2 Resilience.** Any download resumes after crash, sleep, network change, or
  reboot without re-fetching checkpointed bytes.
- **G3 Correctness.** Every completed file is verified when a checksum is
  available, and never reported complete if bytes on disk are wrong.
- **G4 Unified queue.** HTTP, FTP, BitTorrent, and media streams share one
  queue, one scheduler, one bandwidth budget.
- **G5 Extensibility.** New protocols, link resolvers, and post-processing steps
  are added as plugins without forking the core.
- **G6 Small footprint.** The engine idles near zero CPU and under 40 MB RSS.
- **G7 Privacy.** No network traffic other than what the user's jobs require,
  plus update and plugin-registry checks that carry no identifiers and can be
  disabled.

### 2.2 Non-goals

- A general web browser, scraper, or crawler.
- Circumventing DRM or access controls. Bitwire **MUST NOT** ship or host
  plugins whose purpose is DRM circumvention.
- Hosting or indexing content, or a built-in torrent search engine.
- Cloud sync of the user's queue (a remote-engine mode is in scope; a hosted
  service is not).
- Media playback beyond a quick preview hand-off to the OS player.
- Safari capture and enterprise proxy authentication (NTLM/Negotiate).

## 3. Users

| Persona             | Needs                                                           | Primary client          |
| ------------------- | --------------------------------------------------------------- | ----------------------- |
| **Everyday user**   | Click a link, file arrives, no configuration                    | Browser ext + desktop   |
| **Power user**      | Queues, schedules, per-site limits, categories, mirrors         | Desktop                 |
| **Developer / ops** | Scriptable downloads, CI artifact fetching, headless servers    | CLI + RPC               |
| **Homelab user**    | Engine on a NAS, controlled from laptop/phone                   | Remote desktop / web UI |
| **Plugin author**   | Stable ABI, good SDK, clear permission model, easy distribution | SDK + registry          |

## 4. Core concepts

| Term               | Definition                                                                                       |
| ------------------ | ------------------------------------------------------------------------------------------------ |
| **Engine**         | The headless daemon (`bitwired`) that owns all state and performs all I/O.                       |
| **Client**         | Any process that controls the engine over the Bitwire RPC API.                                   |
| **Job**            | A user-visible unit of work: one requested URL/magnet/file, its options, and its state.          |
| **Locator**        | What a job or source points at: a URL, a magnet URI, or a local `.torrent`/`.metalink` file.     |
| **Resource**       | A concrete remote file a job resolves to. A job has one or more resources (e.g. torrent files).  |
| **Source**         | One way to fetch a resource (a URL, a mirror, a peer swarm). A resource may have many sources.   |
| **Segment**        | A contiguous byte range of a resource fetched by one connection.                                 |
| **Request context**| Cookies, headers, referrer, user agent, and credentials attached to a job.                       |
| **Port**           | An interface the core defines and depends on (e.g. `ProtocolPort`, `StoragePort`).               |
| **Adapter**        | An implementation of a port: built-in (native Rust) or plugin-provided (WASM).                   |
| **Resolver**       | An adapter that turns a locator into resources (e.g. a file-host page into a direct URL).        |
| **Post-processor** | An adapter that runs after a resource is finalized (extract, move, rename, scan, convert).       |
| **Queue**          | A named, ordered set of jobs with its own concurrency and bandwidth policy.                      |
| **Category**       | A file-type class (Video, Archives, …) mapped by extension/MIME to a target directory.           |
| **Profile**        | A set of defaults (directory, limits, headers, proxy, post-steps) applied by matching rules.     |
| **Plugin**         | A signed `.bwx` package holding one WASM component that provides one or more adapters.           |

## 5. Functional requirements

Tier legend: **M** = MVP (v0.1), **1** = delivered by v1.0 (in v0.2–v1.0),
**L** = after 1.0. The exact milestone, details, and acceptance criteria of
each requirement live in [FEATURES.md](FEATURES.md).

### 5.1 Acquisition

| ID     | Requirement                                                                                  | Tier |
| ------ | -------------------------------------------------------------------------------------------- | ---- |
| FR-A1  | Add a job from a URL, a pasted list, a URL-list file, drag-and-drop, or the clipboard.       | M    |
| FR-A2  | Capture downloads from Chromium and Firefox browsers via extension and native messaging.     | M    |
| FR-A3  | Preserve request context from the browser: cookies, referrer, user agent, observable request headers. | M |
| FR-A4  | Batch add with patterns (`file[001-120].zip`) and import from Metalink/`.csv`/aria2 input files. | 1 |
| FR-A5  | Resolve page URLs into downloadable resources through resolver adapters.                     | 1    |
| FR-A6  | Watch folders and RSS/Atom feeds for new jobs.                                               | L    |

### 5.2 Transfer

| ID     | Requirement                                                                                  | Tier |
| ------ | -------------------------------------------------------------------------------------------- | ---- |
| FR-T1  | HTTP/1.1, HTTP/2, and HTTPS with segmented, multi-connection transfer.                       | M    |
| FR-T2  | Resume interrupted transfers using range requests and validators (ETag/Last-Modified).       | M    |
| FR-T3  | Dynamic segmentation: split slow or remaining work across idle connections.                  | M    |
| FR-T4  | Global, per-queue, and per-job bandwidth limits, changeable live.                            | M    |
| FR-T5  | Per-host connection limits and polite backoff on 429/503 with `Retry-After`.                 | M    |
| FR-T6  | HTTP/3 (QUIC) when the server advertises it.                                                 | 1    |
| FR-T7  | FTP, FTPS, and SFTP.                                                                         | 1    |
| FR-T8  | Multi-source transfer from mirrors (Metalink, user-supplied mirrors).                        | 1    |
| FR-T9  | BitTorrent (v1, v2, hybrid), magnet links, DHT, PEX, encryption.                             | 1    |
| FR-T10 | HLS and DASH on-demand stream downloads with segment merge (unencrypted or HLS AES-128 only). | 1   |
| FR-T11 | Proxy support: HTTP CONNECT, SOCKS5 (with remote DNS), system proxy, PAC.                    | M    |
| FR-T12 | Per-job request options: headers, cookies, user agent, referrer, HTTP authentication.        | M    |
| FR-T13 | Network awareness: metered/battery policies, per-network profiles, automatic bandwidth yield. | 1   |
| FR-T14 | TLS client certificates per host.                                                            | 1    |

### 5.3 Organization and control

| ID     | Requirement                                                                                  | Tier |
| ------ | -------------------------------------------------------------------------------------------- | ---- |
| FR-O1  | Pause, resume, retry, reorder, and remove jobs individually and in bulk.                     | M    |
| FR-O2  | Multiple named queues with independent concurrency limits.                                   | M    |
| FR-O3  | Automatic categorization (by extension / MIME) into target directories.                      | M    |
| FR-O4  | Scheduler: time windows, bandwidth schedules, start/stop queues on a timetable.              | 1    |
| FR-O5  | Rules engine: match URL/host/MIME/size → apply profile (dir, name template, limits, headers, post-steps). | 1 |
| FR-O6  | Search, filter, and sort across history; history retention policy.                           | M    |
| FR-O7  | Actions on job or queue completion: notify, sleep, shut down, run command.                   | 1    |
| FR-O8  | Free-form tags on jobs, usable in filters and rules.                                         | 1    |

### 5.4 Integrity and post-processing

| ID     | Requirement                                                                                  | Tier |
| ------ | -------------------------------------------------------------------------------------------- | ---- |
| FR-I1  | Verify against user-supplied or server-provided checksums (SHA-256, SHA-512, BLAKE3, SHA-1, MD5). | M |
| FR-I2  | Use `Repr-Digest`/`Content-Digest` (RFC 9530) and Metalink hashes when present.              | M    |
| FR-I3  | Never expose a partial file at the final path; finalize by atomic rename under a conflict policy. | M |
| FR-I4  | Post-processing pipeline: extract archives, move, rename, run command, hand to plugin.       | 1    |
| FR-I5  | Optional hand-off to the OS malware scanner (Windows Attachment Manager, macOS Gatekeeper via quarantine). | 1 |
| FR-I6  | Verify detached signatures (OpenPGP, minisign, Sigstore).                                    | 1    |

### 5.5 Interfaces

| ID     | Requirement                                                                                  | Tier |
| ------ | -------------------------------------------------------------------------------------------- | ---- |
| FR-U1  | Desktop app for macOS, Windows, Linux with tray/menu-bar presence.                           | M    |
| FR-U2  | CLI `bitwire` covering every engine operation, with JSON output.                                  | M    |
| FR-U3  | Versioned local RPC API (JSON-RPC 2.0 over Unix socket / named pipe).                        | M    |
| FR-U4  | Remote engine access over TLS with token auth; web UI served by the engine.                  | 1    |
| FR-U5  | aria2-compatible RPC shim for existing tooling.                                              | 1    |
| FR-U6  | Android client (local engine) and iOS remote-control client.                                 | L    |

### 5.6 Extensibility

| ID     | Requirement                                                                                  | Tier |
| ------ | -------------------------------------------------------------------------------------------- | ---- |
| FR-X1  | All built-in protocols and post-processors are adapters behind core ports.                   | M    |
| FR-X2  | Load third-party WASM component plugins with declared, user-approved capabilities.           | 1    |
| FR-X3  | Plugin registry with signed packages, versioning, and update checks.                         | 1    |
| FR-X4  | Plugins contribute declarative UI (settings, job columns and panels, actions, add-dialog fields, sign-in flows). | 1    |
| FR-X5  | Plugins react to engine events, run scheduled tasks, and manage jobs through a capability-gated engine API. | 1 |

### 5.7 Settings and data

| ID     | Requirement                                                                                  | Tier |
| ------ | -------------------------------------------------------------------------------------------- | ---- |
| FR-D1  | Privacy controls: forget a job, private jobs, telemetry and crash-report consent.            | M    |
| FR-D2  | Export and import settings, queues, rules, and the plugin list.                              | 1    |
| FR-D3  | Portable mode that keeps all data next to the binary (Windows, Linux).                       | 1    |

## 6. Non-functional requirements

Performance targets are measured by `xtask bench` on the **reference
desktop**: 8-core x86-64 or Apple-silicon CPU released 2022 or later, 16 GB
RAM, NVMe SSD, wired to the benchmark server on the same LAN. Each
requirement is enforced in CI from the milestone in its **Gate** column.

### 6.1 Performance

| ID      | Requirement                                                                          | Target                              | Gate |
| ------- | ------------------------------------------------------------------------------------ | ----------------------------------- | ---- |
| NFR-P1  | Single HTTPS download (10 GiB, TLS 1.3) on a 1 Gbit/s link, 16 connections           | ≥ 950 Mbit/s averaged over 60 s     | v0.1 |
| NFR-P2  | Aggregate HTTPS throughput on a 10 Gbit/s link, 8 jobs × 8 connections               | ≥ 9 Gbit/s averaged over 60 s       | v1.0 |
| NFR-P3  | Engine CPU (user + system) at 1 Gbit/s with TLS and SHA-256 verification             | ≤ 40% of one core                   | v0.1 |
| NFR-P4  | Engine idle CPU (no active jobs)                                                     | < 0.1% of one core over 60 s        | v0.1 |
| NFR-P5  | Engine idle RSS (no active jobs, no live plugin instances)                           | < 40 MB                             | v0.1 |
| NFR-P6  | Desktop app cold start to interactive, engine already running                        | < 800 ms (p95 of 50 launches)       | v0.1 |
| NFR-P7  | Scrolling a 10,000-job list while 100 jobs report progress                           | p99 frame ≤ 16.7 ms, none > 50 ms   | v1.0 |
| NFR-P8  | Time from browser capture event to first byte requested by the engine                | < 150 ms (p95, local)               | v0.1 |
| NFR-P9  | Write amplification for segmented downloads (bytes written / bytes downloaded)       | ≤ 1.01                              | v0.1 |

### 6.2 Reliability

| ID      | Requirement                                                                                  | Verification                                                         |
| ------- | -------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| NFR-R2  | No completed job is ever reported with bytes that fail its known checksum.                   | 10,000 downloads against the byte-corrupting fault server; zero `Complete` jobs with a mismatching digest |
| NFR-R3  | Transient network errors retry with exponential backoff and jitter; never a tight loop.      | Fault-server log shows ≥ 250 ms between attempts to one source and delays within the configured base/cap |
| NFR-R4  | Database schema migrations are forward-only, transactional, and backed up before they run.   | Migration test from a fixture database of every prior release        |
| NFR-R5  | A crashing or hung plugin cannot crash, block, or corrupt the engine.                        | Plugin fault-injection suite; unrelated jobs lose < 5% throughput and RPC p99 stays < 50 ms |

### 6.3 Security and privacy

| ID      | Requirement                                                                                  | Verification                                                         |
| ------- | -------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| NFR-S1  | TLS certificate validation on by default; per-host opt-out requires explicit confirmation.   | Expired, self-signed, and wrong-host test servers fail with `tls` unless the host is opted out |
| NFR-S2  | Credentials are stored only sealed in the database, under a key held only in the OS keychain (Keychain, Credential Manager, Secret Service). One key opens every job's secrets; there is no access control per credential in the keychain. Headless installs without a keychain **MAY** opt in to the engine's encrypted file vault. | Scan of database, config, and logs after a seeded run finds no plaintext secret |
| NFR-S3  | Local RPC is restricted to the owning OS user (socket permissions / pipe ACL) plus a token.  | A second OS user and a token-less client are both refused            |
| NFR-S4  | Plugins run in a WASM sandbox with deny-by-default capabilities.                             | Capability-violation cases in the plugin fault-injection suite       |
| NFR-S5  | Filenames from servers are sanitized; path traversal and reserved names are rejected.        | Fuzzer invariant: the final path is always inside the target directory |
| NFR-S6  | Downloaded files carry the OS origin marker (Mark-of-the-Web, `com.apple.quarantine`, `user.xdg.origin.url`). | Per-OS test reads the marker back from a finalized file |
| NFR-S7  | No telemetry without opt-in. Update and registry checks can be disabled and use no identifiers. | Packet capture of a fresh install idle for 10 min: only the update and registry hosts are contacted, without cookies or IDs; none when disabled |
| NFR-S8  | Release artifacts are signed and notarized per platform; engine builds are reproducible.     | Release pipeline verifies signatures (v0.1); two independent engine builds are bit-identical (v1.0) |

### 6.4 Portability and accessibility

| ID      | Requirement                                                                                  | Verification                                              |
| ------- | -------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| NFR-C1  | Engine and CLI: macOS 13+ (arm64, x64), Windows 10 22H2+ (x64, arm64), Linux glibc 2.31+ (x64, arm64). Desktop app: the same, except Linux requires WebKitGTK 4.1 (e.g. Ubuntu 22.04+, Debian 12+). | CI matrix builds and tests every listed target |
| NFR-C2  | Headless engine also builds for Linux musl and FreeBSD 14 (x64) for NAS use.                 | Build plus port contract suites on both targets (v0.4)    |
| NFR-C3  | Desktop UI meets WCAG 2.2 AA; full keyboard operation; screen-reader labels on all controls. | Automated axe checks per commit; manual VoiceOver, NVDA, and Orca audit (v1.0) |
| NFR-C4  | UI strings externalized (Fluent); RTL layouts supported.                                     | Pseudo-locale run shows no hard-coded string; RTL screenshot tests |

## 7. Minimum viable product (v0.1)

The MVP proves the three claims that matter most: Bitwire is **faster** than
the browser, **never loses progress**, and is **built on the adapter
architecture** so the rest of the roadmap is additive.

### 7.1 In scope

- Engine `bitwired` with SQLite persistence, crash-safe resume, and the
  JSON-RPC API (FR-U3).
- Built-in HTTP/HTTPS protocol adapter with HTTP/1.1 + HTTP/2, segmented and
  dynamically re-segmented transfer, resume, retries, per-host limits
  (FR-T1–T5), proxy support (FR-T11), per-job request options (FR-T12).
- Queues, categories, bulk controls, history search (FR-O1–O3, FR-O6).
- Checksum verification and atomic finalize (FR-I1–I3).
- Desktop app (Tauri) for macOS, Windows, Linux (FR-U1) and CLI `bitwire` (FR-U2).
- Browser extension for Chromium and Firefox with context-preserving capture
  (FR-A1–A3).
- Ports and adapter registry in place; all MVP features implemented as
  built-in adapters (FR-X1).
- Privacy controls (FR-D1).

### 7.2 Explicitly out of MVP

BitTorrent, FTP/SFTP, HLS/DASH, HTTP/3, third-party plugins, scheduler, rules
engine, post-processing, remote access, mobile. Each is designed now (see
[ARCHITECTURE.md](ARCHITECTURE.md) and [PLUGINS.md](PLUGINS.md)) so it lands
without core rework.

### 7.3 MVP acceptance

The MVP ships when all of the following hold on all three desktop platforms:

1. NFR-P1, P3, P4, P5, P6, P8, P9 met in the benchmark harness.
2. NFR-R2 met by its verification test.
3. Browser capture works on Chrome, Edge, Firefox for: plain links, redirects,
   cookie-authenticated downloads, and `Content-Disposition` filenames.
4. Every RPC method is reachable from the CLI and covered by contract tests.
5. Signed installers for each platform; auto-update channel live.
6. Every `MVP` feature in [FEATURES.md](FEATURES.md) passes its acceptance
   criteria.

## 8. Success metrics

| Metric                                                  | v0.1 target | v1.0 target | Source                              |
| ------------------------------------------------------- | ----------- | ----------- | ----------------------------------- |
| Downloads completing without manual retry               | ≥ 97%       | ≥ 99%       | Release soak and QA scenario runs (count stated) |
| Median speed vs. Chrome on the same file (≥ 100 MB)     | ≥ 2×        | ≥ 3×        | Public benchmark suite, 20 hosts    |
| Crash-free QA sessions                                  | ≥ 99.5%     | ≥ 99.9%     | Release soak (≥ 1,000 sessions and a 24 h run per platform) and QA scenario runs, count stated |
| Published third-party plugins                           | —           | ≥ 25        | Registry index                      |
| p95 issue first-response time                           | ≤ 3 days    | ≤ 2 days    | Issue tracker                       |

The public benchmark suite measures 20 public HTTPS sources, chosen by stated rules before any measurement and fixed per release (each a file of 100 MB to 5 GB that people fetch with a browser; at least 6 organizations and 3 regions; replaced only when a source stops serving its file). On the reference desktop, on a connection measured at 300 Mbit/s or more before and after each source, wired or Wi-Fi, stated with the result, each source is fetched 5 times by current stable Chrome with default settings and 5 times by Bitwire with default settings, alternating, timed from start to the whole file on disk. A source's ratio is Chrome's median time over Bitwire's; the suite's speed is the median of the ratios over at least 18 sources (one where either fails 3 of 5 runs is left out, with the reason). The target is met when that median reaches the table's value and no source's ratio is below 0.95. Every release publishes the raw times, ratios, exclusions, machine, connection, and versions. This is not built yet: until it is, the suite is not in the repository and the speed target is not measured.

Bitwire sends nothing about the people who use it. These metrics come from
runs the project makes itself: every release candidate is soaked on each
platform (at least 1,000 scripted sessions and one 24-hour session) and run
through QA's scenarios, and each result states how many sessions or downloads
it counts. A session is not crash-free when a Bitwire process ends without
being asked to, or the next start reports an interrupted run. Crash reports
people choose to attach on the issue page are counted per release, as a
signal, not a rate.

## 9. Constraints

- Core language is Rust (stable, MSRV pinned per release); UI is Tauri 2 with
  a TypeScript front end.
- The engine is the single writer of state; clients never touch the database.
- Plugins target the WebAssembly Component Model (WASI 0.2) and a versioned
  WIT package; native plugins are not supported.
- Browser extensions follow Manifest V3 and must pass Chrome Web Store, Edge
  Add-ons, and AMO review.
- Third-party code linked into the engine **MUST** be compatible with MIT
  distribution. The one exception is UnRAR, which is linked only behind the
  optional `rar` feature and ships under its own license (see
  [ARCHITECTURE §15](ARCHITECTURE.md#15-build-and-release)).

## 10. Decisions

The decisions below shape scope across all six documents.
Each is recorded as an ADR in
[ARCHITECTURE §16](ARCHITECTURE.md#16-architecture-decision-records).

| #  | Question                               | Decision                                                                                   | ADR  |
| -- | -------------------------------------- | ------------------------------------------------------------------------------------------ | ---- |
| D1 | BitTorrent backend                     | `libtorrent-rasterbar` 2.0 through a `cxx` FFI bridge, isolated in `bw-adapter-torrent`. It is the only maintained implementation covering v2/hybrid, uTP, DHT, PEX, and LSD (FR-T9). | 0007 |
| D2 | Web UI codebase                        | The web UI is the desktop front end built for the browser; only the transport differs.     | 0008 |
| D3 | Plugin registry hosting                | Git-reviewed, signed static index served from a CDN; no registry service to operate, trivially mirrored. | 0009 |
| D4 | Mobile UI                              | Tauri 2 mobile shells reuse the shared front end and link the engine in-process on Android. | 0010 |
| D5 | UI component library                   | Bitwire's own component layer on Kobalte primitives; TanStack Virtual for the job list. | 0012 |
