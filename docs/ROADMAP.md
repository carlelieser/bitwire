# Bitwire — Roadmap

| Field   | Value       |
| ------- | ----------- |
| Status  | Final draft |
| Version | 1.0         |
| Updated | 2026-12-09  |

Milestones are scope-boxed: a milestone ships when its exit criteria pass.
Milestones are delivered in the order below. Each release is preceded by a
public beta that overlaps the next milestone's development. Every feature
belongs to exactly one milestone. Feature IDs (`F-*`) refer to
[FEATURES.md](FEATURES.md), requirement IDs to [SPEC.md](SPEC.md).

---

## Overview

| Milestone | Theme                         |
| --------- | ----------------------------- |
| M0        | Foundations                   |
| **v0.1**  | **MVP — fast, resumable HTTP**|
| v0.2      | Power users + plugin host     |
| v0.3      | Protocols + plugin registry   |
| v0.4      | Remote engine + HTTP/3        |
| v1.0      | Stabilization and API freeze  |

---

## M0 — Foundations

**Goal:** the skeleton every later milestone builds on, with the dependency
rules enforced from day one.

| Work item                                                              | Owner     |
| ---------------------------------------------------------------------- | --------- |
| Cargo workspace per [ARCHITECTURE §4](ARCHITECTURE.md#4-repository-layout); `xtask check-layers` lint | Platform |
| `bw-core`: domain types, job state machine, port traits                | Engine    |
| `bw-testkit`: fake ports, fault-injecting HTTP server, contract-test harness | Engine |
| `bw-store-sqlite` with migrations; schema v1                           | Engine    |
| CI: fmt, clippy, tests, `cargo-deny`, fuzz smoke on the six NFR-C1 targets | Platform |
| Benchmark harness (`xtask bench`) with baseline recording; committed baselines wait for the perf runners (v0.1 phase 4) | Platform |
| `bw-engine` composition crate; `bitwired` starts, locks its data dir, answers `api.hello` | Engine |
| Long-form records for ADR-0001…0012 in `docs/adr/`                     | All       |
| Tauri shell + shared Solid front end (`apps/ui`) connecting to a stub engine | Desktop |
| Release workflow and unsigned dry run; signing and notarization deferred to v0.1 phase 5 | Platform |

**Exit criteria**

- State machine has property tests covering every transition.
- Contract-test harness runs against at least one fake adapter per port.
- CI green on macOS arm64/x64, Windows x64/arm64, Linux x64/arm64.
- `xtask check-layers` fails a deliberately mis-layered test crate.

---

## v0.1 — MVP

**Goal:** prove Bitwire is faster than the browser, never loses progress, and
stands on the adapter architecture. Scope is fixed by [SPEC §7](SPEC.md#7-minimum-viable-product-v01).

### Scope

| Area          | Features                                                                     |
| ------------- | ---------------------------------------------------------------------------- |
| Transfer      | F-2.1 segmented HTTP(S), F-2.2 resume, F-2.3 retries, F-2.4 limits, F-2.5 proxies, F-2.6 request options |
| Adding        | F-1.1 URL add, F-1.2 clipboard, F-1.3 drag & drop, F-1.4 browser capture     |
| Organization  | F-3.1 queues, F-3.2 job controls, F-3.3 categories, F-3.4 history/search     |
| Integrity     | F-4.1 checksums, F-4.2 atomic finalize                                       |
| Interfaces    | F-5.1 desktop app, F-5.2 CLI, F-5.3 RPC API                                  |
| Platform      | F-6.1 adapter architecture, F-7.3 privacy controls                           |
| Release       | Signed/notarized installers, auto-update (beta + stable channels), pre-migration backup and restore |

### Work breakdown

| Phase | Engine                                         | App / API                                  | Desktop / extension                       | Platform                          |
| ----- | ---------------------------------------------- | ------------------------------------------ | ----------------------------------------- | --------------------------------- |
| 1     | HTTP adapter (h1/h2), probe, single-stream; basic `fs` storage | `bw-app` job actor, scheduler, add/pause/resume/remove; `job.*` core methods, `engine.status`, job events; OpenRPC export; Rust and generated TS clients | Job list (virtualized), add dialog        | Unsigned installers               |
| 2     | Segmentation, work stealing, disk writer, checkpointer | Remaining `job.*`, `queue.*`, `settings.*` methods; `engine.pauseAll`/`resumeAll` and `engine.shutdown` for the tray and updater | Detail pane, settings, tray        | Auto-update, crash test in CI     |
| 3     | Limiter, retries, per-host limits, proxies     | `engine.setLimits`                          | Extension (Chromium + Firefox), `bitwire-nmhost` | Store submissions                 |
| 4     | Checksums, finalize, sanitizer, quarantine     | Categories, history search; every method reachable from the CLI | CLI, completions, `bitwire watch`              | Perf runners, regression gate     |
| 5     | Hardening, perf tuning                         | `engine.diagnostics`; contract tests for every method and error code | Accessibility pass, i18n scaffolding      | Signing and notarization, beta program, docs site |

### Exit criteria

1. SPEC §7.3 acceptance passes on all desktop platforms, including every
   `MVP` feature's acceptance criteria.
2. NFR-P1, P3, P4, P5, P6, P8, P9 met in the benchmark harness.
3. NFR-R2 corruption test passes; NFR-R3, R4, S1–S3, S5–S7, C1, and C4
   verifications pass.
4. Fuzzers (headers, sanitizer) run 24 h with no crash.
5. Public beta with ≥ 200 users; no open P0/P1 bugs (a `bug` issue at QA severity S1 or S2 counts as P0/P1).
6. Extension approved on Chrome Web Store, Edge Add-ons, and AMO.
7. The public benchmark suite (SPEC §8) meets its v0.1 target: the median ratio to Chrome is at least 2.0 and no source's ratio is below 0.95.

---

## v0.2 — Power users and plugin host

**Goal:** make Bitwire the tool power users configure once and forget, and
open the platform to plugins (sideloaded; registry follows in v0.3).

| Area          | Features                                                                    |
| ------------- | --------------------------------------------------------------------------- |
| Organization  | F-3.5 scheduler, F-3.6 rules engine, F-3.7 filename templates               |
| Adding        | F-1.5 batch/pattern/Metalink import, F-1.6 link resolvers                   |
| Transfer      | F-2.8 mirrors and multi-source                                              |
| Integrity     | F-4.4 post-processing pipeline (move, extract incl. RAR, exec, notify, scan, plugin)  |
| Plugins       | F-6.2: `bw-plugin-host`, WIT `bitwire:plugin@1.0.0-rc.1` (resolver, request-signer, post-processor with scopes, notifier, event-handler, scheduled, ui with effects and sign-in, lifecycle with migrate/shutdown/uninstall; engine, http streaming bodies, exec spawn, progress, net imports), capability broker (incl. `url`-field host grants and private-address checks), declarative UI renderer, `bitwire-plugin` CLI, Rust + TS SDKs |
| First-party   | `bitwire.github-releases`, `bitwire.ntfy`, `bitwire.webhook`, `bitwire.feeds`, bundled with the app until the registry ships |
| De-risking    | libtorrent build and `cxx` bridge spike on macOS arm64 and x64 and Linux arm64 (ADR-0007) |

**Exit criteria**

- Plugin fault-injection suite: trapping, looping, memory-exhausting, and
  capability-violating plugins never affect other jobs (NFR-R5).
- Resolver dispatch adds < 5 ms p95 to `job.add` with 20 plugins installed.
- A cached request-signer adds < 1 ms p95 per range request; event delivery
  to 20 handlers never delays `job.progress` events.
- Every gap scenario in F-6.2's acceptance criteria passes, and each of the
  seven v0.2 extension kinds has a template in `bitwire-plugin new`.
- Two fresh agents with no knowledge of the project, given only the v0.2 build, the SDK, and `docs/plugins/` (no source, no other docs), each ship a working plugin of a kind they choose, doing something no guide does, packed and used on a second computer (a QA guest), without help; every place either got stuck or reached outside `docs/plugins/` is fixed before this is judged.
- Rules dry-run matches the executed rule in 100% of test fixtures.
- F-1.5, F-2.8, F-3.5, F-3.7, and F-4.4 acceptance criteria pass.
- The libtorrent spike links statically and passes a loopback transfer on macOS arm64, macOS x64 (under Rosetta), and Linux arm64 (in a VM); Linux x64 and Windows x64 and arm64 are not run, and this criterion makes no claim for them.

---

## v0.3 — Protocols and plugin registry

**Goal:** one queue for every common protocol; a safe place to find plugins.

| Area       | Features                                                                     |
| ---------- | ---------------------------------------------------------------------------- |
| Transfer   | F-2.9 FTP/FTPS/SFTP, F-2.10 BitTorrent, F-2.11 HLS/DASH                      |
| Plugins    | `protocol` and `verifier` extension kinds, `tls` import (WIT `1.0.0-rc.2`); Pulley fallback for platforms without runtime code generation; F-6.3 registry (index, signing, blocklist, in-app browse); Go SDK; conformance suite in `bitwire-plugin test` |
| First-party| `bitwire.ffmpeg-remux`, `bitwire.par2`                                       |

Built on ADR-0004 (`SwarmPort`), ADR-0007 (libtorrent-rasterbar backend,
de-risked by the v0.2 spike), and ADR-0009 (static signed registry index).

**Exit criteria**

- BitTorrent: interoperates with libtorrent, Transmission, and qBittorrent
  peers; v2/hybrid test torrents verify; bandwidth shared correctly with HTTP
  jobs under a global cap (±5%); no swarm traffic without a torrent job.
- FTP/SFTP pass the `ProtocolPort` contract suite against vsftpd, ProFTPD, OpenSSH.
- HLS/DASH: reference streams from the test corpus merge into playable files.
- Registry: signed index verified by the engine; a rolled-back index and a
  package with a wrong digest or signer are refused; blocklist disables a
  test plugin within one refresh cycle.

---

## v0.4 — Remote engine and HTTP/3

**Goal:** run the engine on a NAS or server and control it from anywhere.

| Area       | Features                                                          |
| ---------- | ----------------------------------------------------------------- |
| Interfaces | F-5.4 remote engine (TLS, scoped tokens, QR pairing) and web UI (shared front end, ADR-0008) |
| Interfaces | F-5.5 aria2 RPC shim                                              |
| Transfer   | F-2.7 HTTP/3                                                      |
| Platform   | Docker image, systemd units, musl and FreeBSD engine builds (NFR-C2), file vault for keychain-less hosts |
| First-party| `bitwire.s3`, `bitwire.webdav`                                    |

**Exit criteria**

- External security review of the remote API and auth flow; all high findings fixed.
- Web UI passes the desktop front-end E2E suite over the WebSocket transport.
- Popular aria2 front ends (AriaNg, at minimum) work unmodified against the shim.
- HTTP/3 falls back cleanly on UDP-blocked networks within 3 s.

---

## v1.0 — Stabilization

**Goal:** commit to stable interfaces and long-term support.

| Area          | Work                                                                  |
| ------------- | --------------------------------------------------------------------- |
| API           | Freeze RPC API v1 and WIT `bitwire:plugin@1.0.0`; deprecation policy published |
| Features      | F-2.12 network awareness (incl. auto limit), F-2.13 TLS client certificates, F-3.8 completion actions, F-3.9 tags, F-4.3 signature verification, F-7.1 import/export, F-7.2 portable mode |
| Quality       | Full accessibility audit (WCAG 2.2 AA), 10 locales, docs complete     |
| Security      | Third-party audit of engine, plugin host, extension; reproducible engine builds; SBOM + SLSA provenance |
| Performance   | NFR-P2 (10 Gbit/s) and NFR-P7 (10k jobs at 60 fps) met                |

**Exit criteria**

- All SPEC NFRs met and tracked in CI.
- Success metrics at v1.0 targets (SPEC §8) at the end of the beta.
- Zero known data-loss bugs; zero open high/critical security findings.
- Upgrade path tested from every 0.x release.

---

## Post-1.0

Prioritized by community demand after 1.0; listed in expected order.

| Item                                   | Notes                                                    |
| -------------------------------------- | -------------------------------------------------------- |
| Android app (F-5.6)                    | Tauri 2 mobile shell, in-process engine (ADR-0010)       |
| iOS remote client + share sheet (F-5.6)| Tauri 2 mobile shell, remote control only (platform background limits) |
| Feeds and watch folders (F-1.7)        | RSS/Atom with filters                                    |
| WASI 0.3 async plugins                 | Native async streams for protocol plugins                |
| Flatpak and Snap packages              | Needs a sandbox-compatible native-messaging and engine launch path |
| Engine clustering                      | Multiple engines behind one UI (homelab)                 |
| Enterprise policy pack                 | MDM/GPO templates, private registry mirror tooling       |

---

## Risks

| Risk                                                             | Likelihood | Impact | Mitigation                                                              |
| ---------------------------------------------------------------- | ---------- | ------ | ----------------------------------------------------------------------- |
| Browser store policy changes break capture (MV3 limits)          | Medium     | High   | Native messaging path; minimal permissions; maintain direct contact with store reviewers |
| UnRAR's non-free license blocks some distribution channels        | Medium     | Low    | Isolated behind the `rar` feature; official builds include it; Debian/Fedora-style packages build without it and document the gap |
| BitTorrent effort larger than estimated                          | Medium     | Medium | Mature backend (ADR-0007); build spike in v0.2; may slip to v0.3.x without blocking v0.4 |
| C++ dependency (libtorrent) weakens memory safety and build reproducibility | Medium | Medium | Confined to the feature-gated `bw-adapter-torrent`; vendored, pinned sources; FFI boundary fuzzed; engine builds without it stay pure Rust |
| WASM component tooling churn (WASI 0.2 → 0.3)                    | Medium     | Medium | Pin Wasmtime per release; support two WIT majors; adapter shims         |
| Plugin ecosystem abuse (malware, piracy tools)                   | Medium     | High   | Capability model, signing, review policy, signed blocklist              |
| Performance targets missed on Windows I/O                        | Medium     | Medium | Early perf runners on Windows; sparse part files by default; `storage.preallocate = "full"` as the alternative path |
| Notarization / code-signing delays                               | Low        | Medium | Certificates before the v0.1 beta (phase 5); unsigned dry runs every milestone until then |
| Scope creep into a media downloader                              | Medium     | Medium | Media extraction lives in plugins, not core; SPEC non-goals enforced in review |

## Governance

- Roadmap reviewed at the end of every milestone; changes recorded in this
  file's history and announced in release notes.
- A feature moves between milestones only with an updated exit-criteria list.
- Any change to SPEC goals or non-goals requires an RFC (`docs/rfc/`) with a
  two-week comment period.
