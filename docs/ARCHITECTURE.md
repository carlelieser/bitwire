# Bitwire — Architecture

| Field   | Value       |
| ------- | ----------- |
| Status  | Final draft |
| Version | 1.0         |
| Updated | 2026-12-09  |

This document describes how Bitwire is built. It is normative for contributors:
new code that does not fit the structure here needs an Architecture Decision
Record (ADR, [§16](#16-architecture-decision-records)) first. Requirement IDs
refer to [SPEC.md](SPEC.md), feature IDs to [FEATURES.md](FEATURES.md).

---

## 1. Principles

1. **Hexagonal core.** The domain (jobs, segments, scheduling, verification)
   depends only on ports it defines. Protocols, storage, OS integration, and
   plugins are adapters. The core never imports an adapter.
2. **One engine, many clients.** All state and all I/O live in the engine
   process. Clients are stateless views over the RPC API.
3. **Built-ins are adapters too.** The HTTP adapter uses the same port as a
   third-party protocol plugin. If a built-in needs a private hook, the port
   is wrong.
4. **Single writer.** One task owns each job's state; everything else sends it
   commands. No shared mutable job state behind locks.
5. **Durability is a design input.** Every state transition is defined by what
   is on disk, not what is in memory.
6. **Bounded everything.** Every channel, buffer, cache, and retry loop has an
   explicit bound.

## 2. System context

```text
 ┌──────────────┐  ┌───────────┐  ┌──────────────────┐  ┌──────────────┐
 │ Desktop app  │  │    CLI    │  │ Browser extension│  │ Web UI /     │
 │ (Tauri 2)    │  │ `bitwire` │  │ (MV3)            │  │ remote client│
 └──────┬───────┘  └─────┬─────┘  └────────┬─────────┘  └──────┬───────┘
        │ JSON-RPC       │ JSON-RPC         │ native messaging │ JSON-RPC over
        │ (local IPC)    │ (local IPC)      ▼                  │ WSS + token
        │                │          ┌──────────────┐           │  (v0.4)
        │                │          │ bitwire-nmhost    │           │
        │                │          │ (stdio relay)│           │
        ▼                ▼          └──────┬───────┘           ▼
 ┌─────────────────────────────────────────────────────────────────────┐
 │                         bitwired (engine)                           │
 │  API layer → Application services → Domain core → Ports → Adapters  │
 └───────┬──────────────┬────────────────┬──────────────┬──────────────┘
         │              │                │              │
     Network        Filesystem       OS services    Plugin host
  (HTTP, FTP, BT)  (downloads, DB)  (keychain, notif, (Wasmtime,
                                     power, proxy)    WASM components)
```

The engine runs as a per-user background process and holds an exclusive lock
(`<data_dir>/engine.lock`), so there is exactly one per data directory.

- **Desktop installs:** the app starts the engine on demand (and on login if
  enabled); the CLI starts it if absent unless `--no-spawn` is given. The
  engine exits after `engine.idle_exit` (default 10 min) with no connected
  client and no active, scheduled, or seeding job.
- **Headless installs:** a systemd user unit, a system unit with a dedicated
  account, or the Docker image; `engine.idle_exit` is `never`, which the
  unit or image sets (`--set engine.idle_exit=never` or
  `BITWIRE_ENGINE_IDLE_EXIT=never`).

**Detached start.** An engine a client starts, the desktop app or the CLI,
outlives the terminal the client was run from. On Unix its process calls
`setsid()` between fork and exec, so it leads a session and a process group
of its own with no controlling terminal, and its stdin is `/dev/null`; a
failed `setsid` fails the start with its errno. `bitwired` keeps the default
SIGHUP action, so one a person runs in a terminal still ends with it. On
Windows it starts with `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP` and
`CREATE_BREAKAWAY_FROM_JOB`; a job object that does not allow breakaway
refuses that start, and the client starts it again without breakaway,
saying once on stderr that the engine ends when the job does. Stated
limits: the engine does not leave the client's systemd scope or cgroup, so
stopping that scope, or a logout policy that ends the user's processes,
still stops it; and on Windows, inside a job that forbids breakaway,
closing the job ends it.

**Idle exit.** The engine is idle while no client is connected and it has
no work. Work is a job that holds a queue slot (`Starting` through
`PostProcessing`, `Waiting` for a retry or for the network included), a
job that would get one (`Queued` in a queue that is not paused, the gap
between one job ending and the next starting included), and a job's run
that has yet to let go of its part. A paused or finished job, a job queued
in a paused queue, and an open undo window wait for a client, so they are
not work. Seeding and scheduler windows (F-3.5) are work once built.

- Once idle for `engine.idle_exit` on the engine's clock, the engine stops
  as `engine.shutdown` stops it: it accepts no more connections,
  checkpoints and closes every job, releases `engine.lock`, and exits
  with 0. The server closes its endpoint, then sets the stop flag
  `engine.shutdown` sets; the process running the engine (`bitwired`, or
  any embedder of `bw-engine`) watches that flag and must then shut the
  engine down, or `engine.lock` stays held with no endpoint.
- A failed read of the engine's state while it decides tells nothing: the
  engine looks again after 1 second, doubling while reads keep failing
  to at most 1 minute, and logs the first failure of each streak as a
  warning.
- A client connecting, or a job's run starting or ending, during the wait
  starts it over from the full period.
- A connection counts as a client from the moment it is accepted, before
  `api.hello`, until it closes; a call in progress, such as `job.add`,
  keeps its connection open, so its work is stored before its client
  stops counting. The engine closes a connection that has not completed
  `api.hello` within 10 s (§9.2), so any process of the same user that
  holds a connection open after its hello keeps the engine running.
- The server decides between accepts and reads the client count last, so
  no connection is accepted once it has decided. A client still connecting
  then is refused: the endpoint is gone, or the connection the engine had
  not accepted is closed. An app that finds no endpoint, or whose
  connection closes or breaks before `api.hello` is answered, starts a new
  engine, which exits with 3 while the old one still holds `engine.lock`,
  and starts it again until it holds the lock. The CLI and the desktop
  wait by one rule (`bw_rpc_client::start::Wait`): a try every 100 ms
  for 30 s, each first following the engine started, and a start again
  500 ms after one that exited 3, the pause counted among those tries,
  so the wait never passes 30 s. The CLI reads a connection closed
  before the hello is answered as an engine on its way out, and starts
  one after the same pause. A hello the engine answers
  with a refusal (a wrong token, no common API version) is an error, not
  a reason to start another. The desktop's event connection, opened while
  its call connection holds the engine, reads a connection closed before
  the answer as an unreachable engine.
- Periodic maintenance, such as pruning history, is not work: it never
  keeps the engine running. A pass that is due runs at engine start, so
  an engine that idles out before a pass falls due misses none. A pass in
  progress when the engine stops is either one store transaction, so a
  stop leaves it done or not begun, or is awaited by the stop before the
  engine exits. Every periodic pass follows this rule. A removal or a
  restore batch is not periodic: the stop waits for its commit, but for
  its work on the disk and its jobs' transfers only a bounded time
  (§9.2), after which what is left of that work stays undone.

## 3. Layers

```text
┌──────────────────────────────────────────────────────────────┐
│ API layer            bw-rpc        JSON-RPC, auth, schemas   │
├──────────────────────────────────────────────────────────────┤
│ Application layer    bw-app        Use cases, orchestration  │
├──────────────────────────────────────────────────────────────┤
│ Domain core          bw-core       Entities, state machines, │
│                                    scheduler, segmentation,  │
│                                    rate buckets, port traits │
│                                    (no I/O)                  │
├──────────────────────────────────────────────────────────────┤
│ Adapters             bw-adapter-*  HTTP, FTP, BT, storage,   │
│                      bw-store-*    state, OS, plugins        │
├──────────────────────────────────────────────────────────────┤
│ Runtime              bw-runtime    Tokio, I/O executor,      │
│                                    clocks                    │
└──────────────────────────────────────────────────────────────┘
```

Dependency rule: arrows point **down to `bw-core`** only. Adapters depend on
`bw-core` (to implement its ports) and on `bw-runtime`. `bw-app` depends on
`bw-core` and receives adapters as trait objects at startup. `bw-rpc` depends
on `bw-app`. The composition root (`bw-engine`) is the only library crate that
depends on every adapter; the `bitwired` binary, the CLI's `--standalone`
mode, and the mobile shells embed it. One adapter is an executable's own:
`bw-integrate`, Bitwire's place in the OS outside its folders (the login
item), which the desktop shell alone may depend on, directly or through
another crate: `bitwired`, the CLI and the composition root may not, as
they have no login item (A-150). `check-layers` names each executable
allowed an adapter with that adapter, so a new one is named by the change
that needs it, and refuses every other crate's edge to that adapter; as
nothing may depend on an executable, none reaches it through another.
`cargo-deny` and a `cargo xtask check-layers` lint enforce this.

Platform layer: `bw-private` makes folders, files and pipes owner-only, checks
and repairs a folder already there, and reads each back; nothing else. It sits
below Core, for operating-system primitives: it depends on no workspace crate,
only std, `windows-sys` on Windows and `nix` (its `user` feature) on Unix;
Core, the adapters, `bw-rpc`, the client layer, the composition root and the
executables may depend on it (an executable may, as no edge to a crate that
depends on nothing reaches past a layer), and `bw-engine`, `bw-crash` and the
desktop shell do, for the data folder each checks itself (§9.1). What is
owner-only, what
becomes of a folder already there, and the Windows long-path prefix are pure
functions in it, tested on every system. The `bw-core` domain crate itself
stays free of I/O and does not use it.

## 4. Repository layout

```text
bitwire/
├── crates/
│   ├── bw-private/           Platform layer: owner-only folders, files and pipes, checked and read back
│   ├── bw-core/              domain types, ports, state machines (no tokio, no I/O)
│   ├── bw-app/               use cases: AddJob, Pause, Reorder, Verify, ...
│   ├── bw-runtime/           async runtime glue, clocks, disk writer
│   ├── bw-engine/            composition root: wires adapters into bw-app + bw-rpc
│   ├── bw-store-sqlite/      StatePort adapter (SQLite, WAL)
│   ├── bw-rpc/               JSON-RPC server, method registry, schema export
│   ├── bw-rpc-client/        typed client used by CLI, desktop, tests
│   ├── bw-crash/             panic hook and crash-report folder of bitwired, desktop, CLI
│   ├── bw-adapter-http/      ProtocolPort: HTTP/1.1, HTTP/2, HTTP/3 (feature, v0.4)
│   ├── bw-adapter-ftp/       ProtocolPort: FTP, FTPS, SFTP            (v0.3)
│   ├── bw-adapter-torrent/   ProtocolPort + SwarmPort: BitTorrent     (v0.3)
│   ├── bw-adapter-stream/    ResolverPort + PostProcessPort: HLS, DASH (v0.3)
│   ├── bw-adapter-resolve/   ResolverPort: direct, metalink (v0.2)
│   ├── bw-adapter-post/      PostProcessPort: move, extract, exec, scan (v0.2)
│   ├── bw-adapter-fs/        StoragePort: preallocation, sparse, rename; DrivesPort
│   ├── bw-adapter-digest/    VerifyPort: MD5, SHA-1, SHA-256, SHA-512, BLAKE3
│   ├── bw-adapter-os/        CredentialPort, NotifyPort, PowerPort, NetEnvPort per OS
│   ├── bw-integrate/         the OS login item per system, for the desktop shell
│   ├── bw-plugin-host/       Wasmtime host, WIT bindings, capability broker (v0.2)
│   └── bw-testkit/           fake ports, fault-injecting HTTP server, fixtures
├── bins/
│   ├── bitwired/             engine daemon
│   ├── bitwire/              CLI
│   ├── bitwire-nmhost/       browser native-messaging relay
│   └── bitwire-plugin/       plugin author CLI (v0.2)
├── apps/
│   ├── ui/                   shared TypeScript front end (SolidJS + Vite)
│   ├── desktop/              Tauri 2 shell
│   └── extension/            MV3 WebExtension (Chromium + Firefox)
├── api/                      generated: bitwire-rpc.json (OpenRPC), ui-schema-1.json
├── wit/                      plugin WIT package and its WASI dependencies
├── sdk/                      plugin SDKs: Rust, TypeScript (jco), Go (TinyGo)
├── docs/adr/, docs/rfc/      long-form decision records and RFCs
└── xtask/                    build, lint, release, benchmark tasks
```

## 5. Domain model

```text
Queue 1───* Job 1───* Resource 1───* Source
             │           │
             │           └──1 SegmentMap ───* Segment
             └──* Checksum
Job *───1 Profile
```

| Entity        | Key fields                                                                                   |
| ------------- | -------------------------------------------------------------------------------------------- |
| `Job`         | `id: JobId (ULID)`, `gid: u64` (random; aria2 shim handle), `queue_id`, `input: Locator`, `options`, `state`, `priority`, `is_private_download` (a private download, FEATURES F-7.3; a torrent's BEP 27 flag keeps `is_private` inside the torrent's own metadata types, so the two never share a type), `tags`, `meta` (namespaced key/value set by adapters), `category` (a category's id, FEATURES F-3.3), `is_category_chosen` (the person set it), `is_folder_by_category` (its folder follows the category until the file is named), `created_at`, `error` |
| `Resource`    | `id`, `job_id`, `name`, `relative_path`, `size: Option<u64>`, `mime`, `validator`, `state`, `is_selected` |
| `Source`      | `id`, `resource_id`, `locator`, `protocol` (adapter id), `health` (EWMA speed, error count), `request_context` ref |
| `SegmentMap`  | Per-resource bitmap of completed blocks (block = 64 KiB) plus in-flight ranges, and a bitmap of blocks whose bytes failed a per-chunk checksum and are not written again yet (never complete) |
| `Checksum`    | `algorithm`, `expected`, `actual` (the digest last computed), `scope` (whole file or piece range), `resource` (none for the job's only resource; jobs with several, such as torrents in v0.3, name theirs), `origin` (user, header, body, metalink, sidecar, plugin; `job.get` shows body as header), `verified_at`. Held by the job: the user's checksum arrives with `job.add`, before any resource exists |
| `Profile`     | Defaults: directory, name template, limits, headers, proxy, post-processing steps. v0.1 has one implicit default profile; rules select profiles from v0.2 |
| `HostProfile` | Per `scheme://host:port`: highest connection count that still raised throughput, range support, EWMA per-connection speed, last 429/503. Expires after 30 days unused; never written by private jobs |

**Last response.** The probe of each attempt stores the status and headers of
its response in its own table, `job_responses`, as JSON in the shape `job.get`
sends (`lastResponse`), replacing the previous one; only `job.get` with
`include: request` reads it, so job lists, searches, and checkpoints never
load it, and a stored value that no longer decodes reads as absent and is
reported on stderr; it is the response to the
probe's own `Range: bytes=0-0` request, after redirects. A probe that
fails with an answer (`401`, `403`, `404`, `429`, `5xx`, a refused sign-in)
stores that answer, redacted the same way, carried on the adapter's failure;
a probe that gets none (a refused connection, a timeout, a certificate
failure, too many redirects) clears the stored response. The stored response
is never older than the last attempt, so the tab shows the answer that failed
the job, not an earlier one. Response headers can carry secrets (`Set-Cookie`, the
parameters of `WWW-Authenticate`, a `Location` with a token, an echoed
`Authorization`), so the value of a header is kept only when its name is on a
fixed list of headers not known to carry one (`Accept-Ranges`, `Age`, `Cache-Control`,
`Content-Disposition`, `Content-Encoding`, `Content-Language`,
`Content-Length`, `Content-Range`, `Content-Type`, `Date`, `ETag`, `Expires`,
`Last-Modified`, `Retry-After`, `Server`, `Vary`; the file name of
`Content-Disposition` is already stored as the job's name, so showing it adds
nothing); every other header keeps its
name alone and a value that is not text is dropped. The redaction runs in the
adapter before the probe is returned, so no raw header reaches the engine, a
log, or the database, and the table, holding no secret, is a plain one. At
most 64 header names are kept, a name over 128 bytes is not, and a value over 256
bytes is cut on a character and flagged `isValueCut`. A name sent on several
lines is one entry, with its first value and `count` of its lines, and the
headers whose values are kept come before the rest, so a flood of one name
cannot push the headers that matter past the cap; the lines left out are
counted in `omittedHeaders`. When redirects ended on another site than the
link's, `answeredBy` names that site by its origin alone, never its path,
query, or login. The row goes with the job when it is removed or
forgotten, and a removed job brought back by `job.restore` has it back;
`job.refreshSource` and the move of a login out of a stored link clear it, as
the response belongs to the old link. A job probed before the table existed
has none, and `job.get` omits `lastResponse` instead of failing, until its
next probe.

**Request context.** Cookies, headers, referrer, user agent, and credentials
(a user name and password, or a bearer token, with whether they may go over
`http`) are stored in `request_ctx`, encrypted per row with
XChaCha20-Poly1305 under a random 24-byte nonce (the `nonce` column). The
`ciphertext` column is a 21-byte header, the format version (`2`), the
16-byte id of the key the row is sealed under, and the context's revision
(a big-endian `u32`, `0` as `job.add` stores it), then the sealed JSON of
the context. The associated data is `bitwire/request-context`, a zero
byte, the header, and the job id as text, so a row opens only for its own
job and revision under its own key, and a changed header fails like
changed ciphertext. Version 1 named no key and was never released; a row
in it is unreadable, and no migration reads it. The job keeps its
context's revision in the `jobs.context_revision` column, and a row opens
only when its header's revision matches it, so a stale row put back over a
newer one fails. A version above
the engine's is reported as written by a newer Bitwire; every field of the
JSON is optional, so a field added later leaves older rows readable. A job
whose context is empty has no row. The JSON's `origin` is the origin
(scheme, host, and port) of the job's link when the row was sealed: the
only one its cookies, headers, and every other secret reach
([§9.2](#92-protocol)); the user agent and the referrer, cut as below, go
anywhere. Every seal binds it to the job's link of that moment. A row
whose JSON holds no origin (only an unreleased Bitwire wrote one, so no
migration reads it) is bound to none: its secrets are dropped from the
opened context, never sent, and `job.get` reports none until
`job.update` gives them again. Opening such a row also erases it: what
is left is sealed again, under the row's own key so opening still makes
no key, bound to the job's link, under the next revision stored with the
job in the same transaction, or the row is deleted when nothing is left,
both through the delete-and-insert path below. The `job.update` and
`job.refreshSource` that open a row seal it again anyway; the erasing
waits for any of them in progress and is skipped when one already
replaced the row. The 256-bit key is held in the OS keychain
through `CredentialPort` (or the file vault, [§12.3](#123-security)) as hex
under the service `Bitwire` and the name `request-context-key-{key id}`.
A key id is 128 random bits, in hex in the name. The setting
`contexts.key_id` names the key new rows are sealed under (an erased
row above keeps its own); a row always
opens with the key its header names, whatever the setting says.
Because the id lives inside the data folder rather than coming from its
path, a moved data folder keeps its key, while a second install, portable
mode, `bitwired --data-dir`, and debug and release builds each have their
own; `engine.lock` keeps a second engine off a data folder, so no two
engines make one key at once. When the key the setting names is not in
the keychain, or there is no setting, sealing makes a key under a fresh id
and points the setting at it; the keychain call creates only, failing
when an entry of that name exists, so no key ever replaces another, and a
keychain that wrongly reports no key costs only a second key. Every
keychain call has 10 s on the engine clock to answer; one that does not
fails as the store being unavailable (`credentials_unavailable`) and is
never retried by itself (#554). A new key's id is first committed as the
engine mark `contexts.key_pending`; the create runs under that deadline,
and only once it answers Ok does one commit point `contexts.key_id` at the
id and clear the mark, so a create that fails or times out leaves no row
naming its key. A key it may still have stored is deleted, by its exact
name under the service `Bitwire` and never by pattern, at the next start
(inside the start pass's 10 s credential deadline, before any create) and
before any later create in the same run. A delete that succeeds clears the
mark; one that fails keeps it, warns of nothing, and is tried again then,
and while it is kept no new key is created, so the mark never loses an
id. A mark that names the key `contexts.key_id` names is cleared and its
key never deleted. Opening a
context never makes a key; a row whose key is missing fails alone.
An engine reaches the keychain as it starts only to delete a proxy
password its stored mark says is no longer trusted
([§12.3](#123-security)); one that never saved a password never does,
and a context reaches it only when one is stored or opened. Every
credential-store call the proxy password makes fails as
`credentials_unavailable` after 10 seconds on the engine's clock, and
none is made holding the settings lock.
Keychain calls run one at a time on a thread of their own, and fetches of
a key already being fetched share that call's result, so a keychain that
hangs on a system prompt parks that one thread, never the runtime's.
A call's wait in that queue counts inside its own 10 s deadline, so no
caller waits longer than 10 s in all, even behind a call still hung on
the keychain. A queued call whose caller has gone, at its deadline or
otherwise, does nothing when its turn comes, and a shared fetch does
nothing once every caller waiting on it has gone, so calls abandoned
behind a hung one never pile up and never run once the keychain answers
(#687): a skipped create leaves no entry, which the pending mark's delete
then finds missing and counts as done, and a skipped delete keeps the
mark.
The engine overwrites a context's secrets, its JSON before sealing and after
opening, and the key when it drops them, but not the copies others make:
the HTTP client's request buffers, the keychain's, buffers the allocator
moved or freed before the drop, swap, and core dumps. Deleting
a data folder leaves its key in the keychain, unused: no other folder has
its id, and Bitwire cannot tell the folder is gone, so removing the entry
is left to the uninstaller or the user. A copied data folder shares its
original's key, which both copies open; a copy that cannot find it makes
its own. Rows are
deleted when the job is removed or forgotten; while `job.restore` can bring
a removed job back, the engine holds its sealed row in memory with it. If
the keychain cannot be reached when an attempt starts, the job fails with
`storage` and `detail: credentials_unavailable` before any request is sent,
and **Retry** runs it once the keychain is available; if the key is lost or
the row does not open, it fails the same way with
`credentials_unreadable` ([§9.3](#93-errors)). A `job.add` whose context
the keychain cannot seal adds nothing and fails with `storage` and the same
`data.error.detail`. `job.update` opens the job's row under the revision
stored with the job, applies its change, and seals the result under the
next revision and a fresh nonce, storing that revision with the job in the
same transaction, so a row from before the change no longer opens. The
store deletes the old row and inserts the new one, so the old row is
overwritten and leaves the WAL as a removal's does ([§8.1](#81-engine-state-sqlite)).
A change that leaves nothing deletes the row and still advances the
revision. `job.update` finds or makes
its key as `job.add` does, and fails like `job.add` when the keychain
cannot open or seal; it then changes nothing.

### 5.1 Job state machine

```text
 add ─► Queued ─► Starting ◄─► Resolving
                     │
                     ▼          transient, no source can progress
                  Active ◄──────────────────────────► Waiting
                     │ all bytes on disk
                     ▼
                 Verifying ─► PostProcessing ─► Complete
                     │              │
                     ▼              ▼
                  Failed ◄──────────┘        Paused ◄─ pause from any
                                                       non-terminal state
```

| From                          | Event                                              | To                |
| ----------------------------- | -------------------------------------------------- | ----------------- |
| —                             | `job.add`                                          | `Queued`          |
| `Queued`                      | Scheduler grants a slot                            | `Starting`        |
| `Starting`                    | Input needs a resolver                             | `Resolving`       |
| `Resolving`                   | Resources resolved                                 | `Starting`        |
| `Starting`                    | Probe reports a MIME type a resolver accepts (not yet resolved) | `Resolving` |
| `Starting`                    | Probe succeeded                                    | `Active`          |
| `Starting`, `Resolving`, `Active` | Transient error and no source can progress; network down | `Waiting`  |
| `Starting`                    | The host is in a quiet period (`Retry-After`) before the probe | `Waiting`  |
| `Waiting`                     | Backoff or quiet period elapsed; connectivity restored | `Starting`    |
| `Active`                      | All bytes on disk                                  | `Verifying`       |
| `Starting`                    | All bytes already on disk (paused or stopped while verifying); not probed again | `Verifying` |
| `Verifying`                   | Digests match or none known; file finalized        | `PostProcessing`  |
| `Verifying`                   | Mismatch after the one automatic restart           | `Failed`          |
| `PostProcessing`              | All steps succeeded (or none configured)           | `Complete`        |
| `PostProcessing`              | A step failed                                      | `Failed` (file kept) |
| Any non-terminal              | Fatal error; retries exhausted                     | `Failed`          |
| Any non-terminal              | `job.pause`; disk full; adapter disabled; plugin needs input | `Paused` (with reason) |
| `Paused`                      | `job.resume`; `job.answer` (reason `input_required`) | `Queued`        |
| `Paused` (in `PostProcessing`) | `job.resume`; `job.answer`                        | `PostProcessing` (from the paused step) |
| `Failed`                      | `job.retry`; `job.refreshSource`                   | `Queued`          |
| `Failed` (in `PostProcessing`) | `job.retry`                                       | `PostProcessing` (from the failed step) |
| Any                           | `job.remove`                                       | (row deleted)     |
| (row deleted)                 | `job.restore` within the undo window               | Its state before; a state that holds a slot becomes `Queued` |

- Per-connection retries happen inside `Active`; `Waiting` means the whole
  job is idle on a timer. A connection's failure ends the attempt only
  when no other connection runs and no range a connection gave back to
  wait out a quiet period ([§7.6](#76-verification)) is still in line.
- A job that waits to retry after a failed attempt keeps that failure
  (kind, message, detail, challenge), and its view shows it as `lastError`
  while it is `Waiting` with a `retryAt` (#680). The failure stays through
  the retried attempt (`Starting` to `PostProcessing`, a host's quiet
  period included) and through the restart that requeues an interrupted
  job; the attempt's outcome replaces it (`Failed`, or a new wait) or
  clears it (`Complete`). `Paused`, any other move to `Queued`, a wait for
  the network, and `job.restore` clear it. `job.retry` and `job.resume`
  stay refused on `Waiting` and leave it.
- `Paused` carries one reason: `user` (`job.pause`), `all`
  (`engine.pauseAll`), `queue` (`queue.pause`), `disk_full`,
  `adapter_disabled`, or `input_required` (a plugin returned `needs-input`;
  [PLUGINS.md §5.5](PLUGINS.md#55-errors)). `engine.resumeAll` resumes only
  jobs with reason `all`; `queue.resume` only those with reason `queue`;
  `job.answer` stores the answers and resumes a job with reason
  `input_required`.
- `Complete` and `Failed` rows are the history. Seeding is not a state: a
  `Complete` swarm job carries `is_seeding` until its ratio or time limit is
  reached, and uses upload buckets but no queue slot.

Transitions are pure functions in `bw-core::job::transition(state, event) ->
Result<(State, Vec<Effect>), TransitionError>`. Effects (start connection,
write checkpoint, emit event) are executed by `bw-app`. This makes the state
machine exhaustively unit-testable without I/O.

## 6. Ports

Ports are Rust traits in `bw-core::ports`. They are used as trait objects, so
async methods are declared with `#[async_trait]` (boxed futures); the
allocation is negligible at chunk granularity (≥ 16 KiB).

| Port              | Responsibility                                                  | Built-in adapters                      |
| ----------------- | --------------------------------------------------------------- | -------------------------------------- |
| `ProtocolPort`    | Probe a source, open byte-range streams                         | `http`, `ftp`, `sftp`, `bittorrent`    |
| `ResolverPort`    | Turn a locator (page URL, Metalink, playlist) into resources    | `direct`, `metalink`, `hls`, `dash`    |
| `StoragePort`     | Allocate, write and read at offset, flush, finalize, delete; open a finished regular file below a job's folder to read for seeding, through no link in any component (openat(2) with `O_NOFOLLOW` per component on Unix; each folder held open, never a reparse point's target, on Windows), with its size, modification time, and identity (device, inode, and change time on Unix; volume serial number, file id, and `ChangeTime` on Windows) so the engine rechecks a file replaced after it finished, even by one of the same size and time | `fs`                                   |
| `StatePort`       | Persist jobs, segment maps, history; transactional              | `sqlite`                               |
| `CredentialPort`  | Store and fetch secrets by reference                            | `keychain`, `credman`, `secret-service`, `vault` |
| `RequestSignerPort` | Sign outgoing HTTP requests for matching sources; refresh expired URLs | none (plugins only)          |
| `VerifyPort`      | Compute checksum algorithms; check signature schemes            | `digest` (MD5, SHA-1, SHA-256, SHA-512, BLAKE3), `openpgp`, `minisign`, `sigstore` |
| `PostProcessPort` | Run a step on a finalized resource, a whole job, or a batch     | `move`, `extract`, `exec`, `notify`, `scan`, `merge` |
| `NotifyPort`      | User notifications                                              | `os`, `none`                           |
| `TrackerPort`     | Announce a torrent to an HTTP(S) or UDP tracker on the public internet; the engine hands the peers to the swarm (ADR-0007) | `http` (it shares that adapter's TLS stack, as adapters do not depend on one another; its network, `TrackerNetwork`, is injected so tests reach a loopback tracker as a public one, and every address it gives is checked against `bw_core::special_addresses`; name lookups run four at a time for every torrent together, each bounded by its announce's deadline on the clock, though a lookup the system has not answered keeps its place until the call returns, so the engine gives each torrent a fair share of the announces in flight) |
| `DrivesPort`      | Whether a drive letter is local, on another machine (a mapped network drive), or not known, so a file on another machine is never opened as a link (`GetDriveTypeW` on Windows; no drive letters elsewhere) | `fs`, `fake` (tests) |
| `NetEnvPort`      | Whether the machine is online; proxy resolution (incl. PAC), network change, metered state | `os`                  |
| `PowerPort`       | Inhibit sleep during transfers; battery state; completion actions | `os`                                 |
| `ClockPort`       | Monotonic and wall time, timers; time since boot that counts through sleep (`CLOCK_BOOTTIME`, `mach_continuous_time`, the Windows interrupt time) | `tokio`, `fake` (tests) |
| `RandomPort`      | Random fractions for retry backoff jitter                        | `SystemRandom` (bw-runtime), `SeededRandom` (bw-testkit, tests) |
| `EventSink`       | Publish domain events to the API layer and notifiers            | `broadcast`                            |

Plugins provide further `ProtocolPort`, `ResolverPort`, `RequestSignerPort`,
`VerifyPort`, `PostProcessPort`, and `NotifyPort` adapters, subscribe to
`EventSink`, and run scheduled tasks on `bw-app` timers
([PLUGINS.md §2](PLUGINS.md#2-plugin-kinds)).

### 6.1 Shared types

```rust
pub enum Locator { Url(Url), Magnet(MagnetUri), File(PathBuf) }

pub enum Handles { No, Scheme, Host }           // ordered: a host match beats a scheme match

pub enum Validator { StrongEtag(String), LastModified(Timestamp), InfoHash(InfoHash), Opaque(String) }

pub struct SourceRef { pub id: SourceId, pub resource: ResourceId, pub locator: Locator }

pub struct RequestOptions { pub read_timeout: Option<Duration> }   // per attempt, from settings; never stored

pub struct RangeRequest {
    pub source: SourceRef,
    pub context: RequestContext,
    pub options: RequestOptions,
    pub range: Range<u64>,                       // end == u64::MAX when the size is unknown
    pub validator: Option<Validator>,
}

pub enum ConflictPolicy { Rename, Overwrite, Skip, Fail }
```

`TargetPath` is a sanitized absolute path; `PartHandle` identifies an open
part file; `FinalPath` is the path after finalize (it differs from the target
under `ConflictPolicy::Rename`).

### 6.2 `ProtocolPort`

```rust
#[async_trait]
pub trait ProtocolPort: Send + Sync {
    fn id(&self) -> AdapterId;                          // "http", "ftp", "bittorrent", ...
    fn handles(&self, locator: &Locator) -> Handles;
    fn swarm(&self) -> Option<&dyn SwarmPort> { None }

    async fn probe(&self, source: &SourceRef, context: &RequestContext, options: RequestOptions)
        -> Result<Probe, ProtocolError>;

    async fn open(&self, request: RangeRequest)
        -> Result<Box<dyn ByteStream>, ProtocolError>;

    /// The attempt or probe that used `source` ended: drop what the
    /// adapter kept for it, such as how its server asked for a sign-in.
    fn release(&self, source: SourceId) {}
}

pub struct Probe {
    pub size: Option<u64>,
    pub has_ranges: bool,
    pub validator: Option<Validator>,
    pub suggested_name: Option<String>,
    pub mime: Option<Mime>,
    pub digests: Vec<Checksum>,                  // whole file: Repr-Digest, else Digest
    pub max_connections_hint: Option<u16>,
}

#[async_trait]
pub trait ByteStream: Send {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError>;
    /// This response's own digests and the bytes of the resource they
    /// cover: Content-Digest, else Content-MD5.
    fn content_digests(&self) -> Option<&ContentDigests> { None }
    /// The URL that answered, after redirects; `None` when the adapter
    /// cannot tell. A sidecar file is labelled with it.
    fn answered_by(&self) -> Option<&Url> { None }
}
```

`ProtocolError` carries a `Retry` classification (`Transient`,
`TransientAfter(Duration)`, `ChangeSource`, `Fatal`) so retry policy lives in
the core, not in each adapter.

### 6.3 `SwarmPort`

BitTorrent does not map onto "open a byte range from one source". A protocol
adapter may therefore also return a `SwarmPort` (ADR-0004):

```rust
#[async_trait]
pub trait SwarmPort: Send + Sync {
    async fn join(&self, job: SwarmJob, storage: Arc<dyn StoragePort>)
        -> Result<Box<dyn SwarmSession>, ProtocolError>;
    fn listen_port(&self) -> Option<u16> { None }    // what trackers are told; None: none
}

#[async_trait]
pub trait SwarmSession: Send {
    async fn next_event(&mut self) -> SwarmEvent;   // Metadata(Bytes), PieceVerified, Durable,
                                                    // PieceFailed, Stats, Finished, Failed,
                                                    // StorageFailed
    fn set_rates(&self, down: Option<u64>, up: Option<u64>);
    fn set_file_priorities(&self, priorities: &[FilePriority]);
    fn add_peers(&self, peers: &[SocketAddr]);       // at most MAX_ADDED_PEERS (200) a call
    fn allow_discovery(&self);                       // DHT, PEX, LSD from now on, unless private
    async fn leave(self: Box<Self>) -> Result<(), StorageError>;
}

pub struct SwarmJob {
    pub job: JobId,
    pub info_hashes: InfoHashes,
    pub torrent: Option<Arc<Metainfo>>,     // info dictionary bytes + v2 piece layers
    pub parts: Vec<Option<PartHandle>>,     // one per file; None: padding, link, skipped
    pub part_store: Option<PartHandle>,     // edge bytes of files without a part
    pub priorities: Vec<FilePriority>,
    pub have: PieceSet,                     // BEP 3 bitfield of pieces wholly on disk
    pub down: Option<u64>,
    pub up: Option<u64>,
    pub is_discovery_allowed: bool,         // DHT, PEX, LSD from the join
}
```

- **Joining.** `SwarmJob` is what a session needs to join and to join
  again after leaving, and what the resume state keeps: the info hashes;
  the torrent when its metadata is known (`Metainfo` owns the info
  dictionary's bytes as they were hashed, v1's piece hashes within them,
  and the v2 piece layers a `.torrent` gave; a v2 torrent fetched for a
  magnet link has none, and its session gets them from peers each time
  it joins); one part per file; the part store; the priorities; the pieces
  already verified (`PieceSet`); and the starting rates. It never carries
  trackers or web seeds: `Metainfo::parse_with_sources` returns them
  apart (`Sources`), the engine announces to the trackers itself under the
  HTTP request rules (FEATURES F-2.10), and hands the peers they return,
  and a magnet link's `x.pe`, to `add_peers`; a call takes at most
  `MAX_ADDED_PEERS` and ignores the rest. The core prepares the parts, so
  it alone decides where bytes go. A job without metadata joins with no
  parts: its first event is `Metadata`, the info dictionary as peers sent
  it, which the core checks with `Metainfo::from_fetched_info` (hashed
  before it is decoded, and refused unless it carries every hash the job
  names); the core then leaves, lays the files out, and joins again. A
  skipped file selected later has no part, so the core joins again to
  give it one; other priority changes go through `set_file_priorities`.
- **Part store.** Pieces shared with files not selected take slots in
  the part store as they are first written; its header names each slot
  before any of the slot's bytes are written. It is never preallocated,
  and the free-space check counts its bound, the shared pieces of the
  selection at the piece length. A piece can hold bytes of a skipped file
  and of a selected one. The session then writes the skipped file's bytes
  into the part store, one part the core prepares in the job's folder and
  gives as a handle (never a path). `bw_core::torrent::SlotTable` says
  where each byte goes: after the header's room
  (`PartStoreLayout::header_len`, ten bytes and four per shared piece),
  slots of a piece's length; a piece two or more written files share
  takes the next slot when it is first written there, a byte at its
  offset in the piece.
  - *Header.* Little-endian throughout: the mark `BWPS`; the version, a
    u16, = 1; the count of named slots, a u32; then `count` entries of a
    u32 piece index each, entry *i* the piece slot *i* holds, in slot
    order. Slots are named in order, so the named slots are the lowest
    `count`, and the count is the commit point. On load the store is
    damaged unless the mark matches, the version is 1, the store's size
    (not the bytes read) is at least `10 + 4 × count` and the entries fit
    the header's room (a count above the room's capacity is damage), and
    the indexes are distinct and each a piece two written files share (so
    below the torrent's piece count). Bytes past the counted entries are a
    torn append of an entry not yet counted: they are ignored, and the next
    entry is written over them at `10 + 4 × count`. The file is not cut
    back there, as slots follow the header's room.
  - *Join.* The session reads the header before its first slot
    (`SwarmJob::store_slots`), from the store's size (`StoragePort::size`)
    and its bytes `0..min(size, room)`, the room being
    `PartStoreLayout::header_len`: a healthy store is often shorter than
    the room, and a read past its end fails on disk. The rule, whole:
    - no valid header (the store is absent, has size 0, or holds fewer
      than ten bytes, as a creation cut short): new only if no piece of the
      job is verified, and the session then writes the empty header and
      flushes it before any slot; with a piece verified, `internal`;
    - ten bytes or more with a wrong mark (zeros too), an unknown version,
      or entries failing the checks above: damage, `internal`, whatever
      the record holds;
    - every verified piece with bytes of a file that has no part must have
      a named slot that starts before the store's end, else `internal`;
    - a slot named for a piece that is not verified is kept: a crash
      between the name's flush and `Durable` leaves one, and the piece is
      fetched again into it;
    - a size or read that fails is `storage` (`StorageFailed`).

    Damage fails the session with `Failed`, kind `internal`, never
    retried, and the store is never read in part, guessed at, or
    rewritten.
  - *Creation.* The core creates a store exclusively (`create_new`),
    writes the empty header (`SlotTable::new(..).header()`), flushes the
    file, then flushes its folder (fsync on the directory, as finalize
    does), and only then the record claims it and the core joins with it.
    A crash between any two steps leaves no store, an empty one, or one
    with an empty header. `StoragePort::create_part` does the four steps
    as one call and fails with `AlreadyExists` where a part is there. The
    store's path is the job's own, so the record claims a store by its
    path: before it joins, the attempt reads the store it created or
    adopted as the session will (`SwarmJob::store_slots`), so a store
    missing or torn while a piece in it is verified fails the job
    `internal` before the swarm sees it. A store shorter than a header
    gets the empty header written over its start; nothing past ten bytes
    is there to truncate.
  - *A leftover store.* The store's path is the job's own, so a file
    there that the record does not claim is this job's, left by a crash
    between creation and the claim. `create_new` stays the first attempt;
    "exists" leads to adopting the file, never to a failure, and the file
    is never deleted. If the record holds no verified piece, the core
    resets it (truncates it to 0, writes the empty header, flushes the
    file, fsyncs the folder), then the record claims it. If the record
    holds verified pieces but claims no store, the record contradicts
    itself: `internal`.
  - *Naming.* §7.5's order, per slot, when its piece is first written:
    the slot is taken (`SlotTable::take`); its entry is written and
    flushed; the count is raised to take it in, written and flushed; only
    then does any byte of the piece enter the slot. Namings are
    serialized, one at a time and in slot order, taking and naming
    together, even with pieces in flight in parallel: an entry is written
    only while its slot is the next to count, and the count rises by one,
    written only once that entry and every lower one are flushed. So the
    count never covers an entry that is not on disk, and never falls.
    Within a session a slot is named once, and the contract checks the
    order per session; a
    slot named in an earlier session is written again when its piece is
    fetched again (*Join*). So no byte lands in a slot the header does not
    name: after a crash a slot is either counted or holds none of its
    piece's bytes, and one not counted is taken again. A piece that hashed
    wrong keeps its slot and is fetched into it again.
  - *Verified apart from naming.* `Durable` for a piece needs only its
    own slot named and its own bytes flushed, never anything of another
    slot, so a stalled piece holds its slot and blocks no other. A piece
    that stops being wanted keeps its named slot; after a reopen it is a
    named slot of a piece not verified, kept, and fetched into again if
    wanted. The cost: one named slot, a piece's length, per piece ever
    started, kept until the job ends. So `have` always means that every
    byte of the piece is on disk, in its file's part or in the store
    (padding aside), and the piece can be seeded.
  - *Bound.* `PartStoreLayout::bound`: the header and one slot per piece a
    selected file shares with a written file that is not. Slots are never
    given back, so it bounds the store's growth under a selection, not its
    size after the selection changed or after pieces stopped being wanted.
  - When a skipped file is selected, the core prepares its part and moves
    into it the store's bytes for its verified pieces
    (`SlotTable::spans_of_file`, from the header as read) before joining
    again; a file that had a part keeps it. Removing the job discards the
    store. A torrent whose files all start on a piece (v2, a padded
    hybrid) never uses it.
- **Durable.** A piece is recorded verified only once its bytes are
  durable (A-90). `PieceVerified` says a piece hashed right and is
  written; the session then flushes every part holding its bytes and,
  only once that flush has returned, sends `Durable { pieces }`, which the
  core alone records from (`SwarmEvent::durable_pieces`). A piece is
  reported durable only after it was reported verified in the same
  session, and never once it failed there; a piece of `have` is not
  reported again. The contract reads the storage's log when the event
  arrives, so an event sent before its flush returns is a fault even when
  the log happens to show the flush. A crash between the hash and that flush
  costs a fetch, never a piece recorded whose bytes are gone; the part
  store's check at join is the second line. The libtorrent adapter sends
  it after `flush_cache` and its `cache_flushed_alert`, then an fsync of
  the files written.
- **Session rules.** `next_event` is cancel-safe: dropping its future
  loses nothing. `Metadata`, `PieceVerified`, `Durable`,
  `Finished`, and `StorageFailed` are never dropped; `Stats` may be merged. `set_rates`
  with `Some(0)` moves no payload in that direction (`None` is
  unlimited). Dropping a session without `leave` stops all of its traffic
  and lets go of the storage before the drop returns. A private torrent's
  session (BEP 27) never uses DHT, PEX, or LSD and connects only to peers
  given through `add_peers`.
- **Stats.** An active session sends `Stats` at least once a second on
  its clock, even when nothing changed.
- **Before metadata.** A magnet link with trackers joins with only them
  and its `x.pe` peers; the core allows DHT, PEX and LSD
  (`allow_discovery`) once every tracker has answered its first announce
  without a usable peer, or 60 s after the job started, whichever is
  first, and at once when metadata shows the torrent is not private. A
  magnet link with no tracker may use them from the start. A session
  whose torrent is private never uses DHT, PEX or LSD; when a `Metadata`
  shows it is, the session stops them at once and closes connections to
  peers found through them.
- **Join and leave.** `join` refuses, with a `ProtocolError` that is never
  retried (`SwarmJob::check`), a job whose parts or priorities are not one
  per file of its torrent or whose torrent does not carry its
  `info_hashes`. `leave` returns the `StorageError` of a flush that
  failed; the core then fails the job, and the stored bitfield stays the
  one of the last flush that succeeded.
- **Failures.** `Failed` carries a `ProtocolError` with its retry advice,
  as `ProtocolPort` does; `StorageFailed` carries the `StorageError` the
  session hit writing or reading a part, so `NoSpace` pauses the job with
  `disk_full` like any other job.
- **Tests.** `bw_testkit::contract::swarm` is the suite every `SwarmPort`
  passes, through the port alone and with every wait bounded by a count of
  events; the fixture gives the swarm's peers and a `Leecher` that asks
  sessions for pieces. A wait that sees 30 `Stats` without its event
  fails and names the event. `bw_testkit::fakes::FakeSwarm` passes it with
  scripted swarms (corrupt pieces, failures, uploads, lying metadata) that
  move one step per event, its quiet sessions' `Stats` following its
  clock, and checks a seeded torrent's contents against its piece hashes.

- **Storage.** The torrent adapter implements libtorrent's `disk_interface`
  on top of `StoragePort`, so every byte is written and read through the core.
- **Progress.** A torrent's progress is its bitfield of verified pieces
  (`PieceSet`, stored in `torrent_progress`), not a `SegmentMap` per file:
  a piece is the smallest unit whose bytes are known good, it can hold the
  ends of several files and bytes in the part store, and the session
  resumes from the same bitfield it reports (`SwarmJob::have`), so a map
  per file would only restate it. `PieceVerified` sets the piece's bit
  once its bytes are flushed; the job's completed bytes are the bytes of
  selected files in verified pieces, and its total is the selected
  files' size. The piece hashes are the files' checksums, so `Verifying`
  only confirms that every piece holding a byte of a selected file is in
  the bitfield.
- **Run path.** At its first run a torrent job lays its files out below
  its folder with the job's name as their first component (so a name the
  add numbered moves every file), and keeps each placed path in
  `TorrentRecord::placed`, which later changes to name cleaning never
  move; its part store is `<job name>.parts` beside them, and the folder
  and the store are one claim no other job shares
  ([§7.5](#75-disk-io)). Parts and files below a job's folder are opened
  through `StoragePort` beneath that folder, never through a link
  (`prepare_beneath`, [§6.4](#64-storageport)). It refuses to
  join, pausing with `disk_full`, when the volume cannot hold the selected
  bytes not yet verified. The bitfield is checkpointed on the job's
  checkpoint interval and whenever the attempt ends. An attempt that
  flushed new pieces before its session failed restarts its retry count,
  as bytes do for other jobs; one that flushed none counts against it, so
  a session that keeps failing without giving a piece runs out of
  retries. Having no peers is not a failure: a session with none sends
  no event, so it ends no attempt and uses no retry. The rule that frees
  its queue slot (`Waiting` for peers after `torrent.stalled_after`)
  enters FEATURES F-2.10 and §5.1 with the slice that builds that state;
  until then the job stays Active in its slot. Once every selected piece
  is verified the session leaves, each file is finalized under the job's
  conflict policy (a renamed one keeps its new placed path), and the part
  store is closed and kept, as the job may seed from it; under
  **Skip** the attempt fails before it joins when the job's root or a
  selected file already exists, and a selected file with no placed path
  is a damaged record (`StateErrorKind::Corrupt`), never a default path.
  Each verified piece costs the attempt the same at any size: what the
  selection asks of each piece is worked out once per attempt, and the
  pending pieces, the count of selected pieces still missing, and the
  completed bytes are kept as they change. Pause, removal, Undo, and restart act as for
  any job: removal deletes every part and the store (that of a finished
  job too), deleting only parts that are there, removal with data
  moves each finished file to the Trash and Undo brings each back,
  Re-download empties the bitfield but keeps the selection and the totals
  sent and received, and a torrent job's link cannot be replaced
  (`job.refreshSource` refuses it), since it names the torrent.
- **Trackers.** While a session is joined, the job's announcer (`bw-app`
  `torrent::announce`) runs beside it on the engine's clock through
  `TrackerPort`, as FEATURES F-2.10 "Announces" sets out: it hands the
  peers trackers return to `add_peers`, and gives `x.pe` peers once at
  join to a torrent not known to be private. A tracker's failure only
  changes that tracker's backoff: it never fails or retries the job.
  `SwarmPort::listen_port` says which port to announce; an adapter that
  listens on none, or does not say, has nothing announced for it.
  `Engine::torrent_trackers` reads each tracker by origin with what it
  last said while the job runs.
- **Move guard.** Moving or renaming a torrent job is to move every
  placed file, its parts, and its part store as one claim set through
  `edit::relocate`, keeping the bitfield; FEATURES F-2.10 gains the rule
  with that slice. Until it is built, `job.update` refuses a new name or
  folder for a torrent job with `TorrentRefusal::PlaceFixed`. This is a
  temporary guard, not a product limit: moving only `<name>.bwpart` would
  leave the parts behind while the bitfield is kept, and the job would
  complete with zero-filled pieces.
- **Bandwidth.** The swarm owns its own pacing. The core recomputes the job's
  share of its download and upload buckets every second and applies it with
  `set_rates` ([§7.4](#74-bandwidth-control)).
- **Scheduling.** Queue slots, pause/resume, and file selection stay
  core-owned. The libtorrent session exists only while a swarm job is active
  or seeding, so DHT and tracker traffic never occurs otherwise (G7).

### 6.4 `StoragePort`

```rust
#[async_trait]
pub trait StoragePort: Send + Sync {
    async fn prepare(&self, target: &TargetPath, size: Option<u64>) -> Result<PartHandle, StorageError>;
    async fn prepare_beneath(&self, file: &Beneath, size: Option<u64>, preallocate: Preallocate) -> Result<PartHandle, StorageError>;
    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError>;
    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError>;
    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError>;
    async fn finalize(&self, part: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError>;
    async fn discard(&self, part: PartHandle) -> Result<(), StorageError>;
    async fn trash(&self, file: &TargetPath) -> Result<Trashed, StorageError>;
    async fn restore(&self, trashed: &str, file: &TargetPath) -> Result<(), StorageError>;
    async fn name_folding(&self, folder: &Path) -> Result<NameFolding, StorageError>;
}
```

`name_folding` says how the volume holding a folder compares names:
whether it ignores case, and whether it holds a name's composed and
decomposed Unicode forms as one. `bw-adapter-fs` learns case from the
volume, looking up the deepest existing folder on the path with its
letters' case swapped and comparing device and inode; normalization
follows the platform (ignored on Apple file systems, compared bytewise
elsewhere). Two names are one where their `NameFolding::key`s are equal:
on a volume that ignores case the key upper-cases each character alone,
as NTFS does through its `$UpCase` table, then applies full Unicode case
folding, as APFS does, so it is at least as coarse as either (`ς` and
`σ`, `ß` and `ss`, `ı` and `i` are one name); on one that ignores
normalization it compares the composed form. A category's default folder,
whose volume is not known, compares by the strictest folding
(`NameFolding::STRICTEST`, both at once). Windows may also give a
long name an 8.3 short name (`REPORT~1.PDF`) that opens the same file,
and no other volume does; rather than learn those names, the sanitizer
never lets a name take that shape (§12.3), so a new name never opens an
existing file through its short name.

`prepare_beneath` opens a part as `prepare` does, at a path given
beneath a folder, and `create_part` makes a part store the same way: it
never resolves outside the folder and never follows a link beneath it.
The folder itself is opened by its path once, following links, since
the download folder (a category's or the job's chosen folder) is the
person's choice and is often a link the system or they made; it is the
containment root, and the open handle is what every later step uses.
Beneath it, every folder on the way is made and opened one name at a
time with no link followed (`cap-fs-ext`'s `open_dir_nofollow`), each
beneath the last, and the part's own name is opened with
`FollowSymlinks::No`; a torrent's metainfo never makes a link, so a link
anywhere in its tree came from outside. A `..`, an absolute path, or an
empty name fails with `NotFound`, and a link at any folder on the way or
at the part's own name fails with `PermissionDenied`, wherever it
points; so the torrent's own folder beneath the download folder is never
a link, and a link there is `file_in_the_way` (§7.5). A torrent fails
only where it would open that part: a link at a skipped file's part is
left alone as it resumes, never opened or followed, and that file's
bytes go to the part store, while one at a wanted file's part stops the
resume with `storage` (A-113). A new part is
created exclusively (`create_new`), so it is never an existing hard
link, and a name already there is a reopen; a reopened part with more
than one link, read from the open handle (`nlink` on Unix,
`nNumberOfLinks` from `GetFileInformationByHandle` on Windows), is never
written and fails with `part_linked`, since the engine has no path yet
that fetches a lost torrent part again. `bw-adapter-fs` builds it on
`cap-std` and `cap-fs-ext`; `bw_testkit::contract::storage::beneath`
holds the cases both it and `MemoryStorage` pass, on Windows with
directory junctions for folder links.

`finalize` never replaces a file, under any policy: a taken name fails
with `AlreadyExists` except under `Rename`, which numbers around it. A
refused finalize keeps the part, which `prepare` on the same target
reopens with its bytes, as after `close`.
`trash` takes a link itself, never what it points to, and refuses a
folder with `IsFolder` (`is_folder` on the wire). `remove_dir_if_empty`
removes a folder only when it holds nothing: it is a non-recursive
removal, and the system's refusal of a folder that is not empty
(`NotEmpty`, `not_empty` on the wire) is the check, so nothing in it is
ever removed. One already gone needs nothing, and a link or a file at
its name fails with `PermissionDenied`, never followed. No folder goes
to the Trash (A-113).

`trash` says how the file can come back: `Restorable` with a handle that
names where the Trash put it and a stamp telling it from a later file the
Trash keeps under the same name (the file's device and inode on Unix, the
deletion time on Windows), or `Final` when the Trash did not say where it
went. `restore` never replaces a file that has the name by then. On
macOS, `bw-adapter-fs` trashes through `NSFileManager`, which reports
where the file went, and moves it back with the no-replace mover. On
Windows and freedesktop systems the `trash` crate restores the item into a
folder made for it beside the old name, and the no-replace mover takes it
the last step; a file that finds the name taken goes back to the Trash.

### 6.5 `ResolverPort`, `PostProcessPort`, `RequestSignerPort`, and `VerifyPort`

```rust
#[async_trait]
pub trait ResolverPort: Send + Sync {
    fn id(&self) -> AdapterId;
    fn handles(&self, locator: &Locator) -> Handles;
    fn handles_mime(&self, mime: &Mime) -> bool { false }
    async fn resolve(&self, request: ResolveRequest)    // locator, context, probed MIME, depth
        -> Result<Resolution, ResolveError>;         // resources, each with its sources
}

#[async_trait]
pub trait PostProcessPort: Send + Sync {
    fn id(&self) -> AdapterId;
    fn scope(&self) -> StepScope { StepScope::Resource }   // Resource, Job, Batch
    async fn run(&self, step: StepInput) -> Result<StepOutput, PostProcessError>;   // files in, files out
}

#[async_trait]
pub trait RequestSignerPort: Send + Sync {
    fn id(&self) -> AdapterId;
    fn handles(&self, locator: &Locator) -> Handles;
    async fn sign(&self, request: OutgoingRequest) -> Result<SignedRequest, ProtocolError>;
    async fn refresh(&self, request: OutgoingRequest) -> Result<Option<Url>, ProtocolError>;
}

#[async_trait]
pub trait VerifyPort: Send + Sync {
    fn id(&self) -> AdapterId;
    fn algorithms(&self) -> &[String];
    fn signature_schemes(&self) -> &[String];
    async fn hasher(&self, algorithm: &str) -> Result<Box<dyn Hasher>, VerifyError>;
    async fn hash(&self, hasher: Box<dyn Hasher>, chunks: Vec<Bytes>) -> Box<dyn Hasher>;
    async fn verify_signature(&self, check: SignatureCheck) -> Result<Signer, VerifyError>;
}
```

A resolver that returns `ResolveError::NotApplicable` passes the input to the
next candidate; `direct` (the URL is the resource) is always last. A resolver
may return `ResolveError::NeedsInput(form)`, and any plugin-backed port may
return a typed job error kind
([PLUGINS.md §5.5](PLUGINS.md#55-errors)). Resolution rules (relative paths,
nested resolution, expiry refresh, opaque source state) are in
[PLUGINS.md §5.2](PLUGINS.md#52-resolution-and-sources); post-processing
scopes in [§5.3](PLUGINS.md#53-post-processing-scopes).

The built-in `http` adapter consults `RequestSignerPort` adapters for
matching sources before each range request and on 401, 403, or 410. The
verifier (§7.6) uses `VerifyPort` for every algorithm and signature scheme,
and feeds each hasher through `hash` on the adapter that made it, so the
adapter decides where the CPU work runs: the built-in `digest` adapter runs
it on the blocking pool.

**Streams.** The `hls` and `dash` resolvers turn a manifest into one resource
per media segment of the chosen variant. Each is an ordinary HTTP resource,
so resume, retries, limits, and segment maps apply unchanged; they are
finalized into the job's hidden work directory. The built-in `merge` step
then decrypts (HLS AES-128 only), concatenates them into the output file, and
removes the work directory.

### 6.6 Adapter registry

At startup the composition root registers adapters with an `AdapterRegistry`
keyed by port and id. Selection for a locator:

1. A user rule may pin an adapter for a host or scheme; a pin always wins.
2. Otherwise collect `handles()` from all candidates and pick the highest
   (`Host` over `Scheme`).
3. Among equals: user priority, then built-in over plugin.
4. If no resolver claimed a URL and the probe reports a MIME type that a
   resolver's `handles_mime` accepts, the job returns to `Resolving` with that
   resolver (once per job).

Built-ins answer `Scheme` for the schemes they implement. Plugin adapters
answer from their manifest `match` globs without being instantiated: `Host`
when the glob names a host, `Scheme` for a scheme-only glob such as `ipfs://*`.
Plugin resolvers also answer `Locator::File` by file extension and
`Locator::Magnet` when they declare `magnet = true`, and `handles_mime` from
their `mime` list.
They register through `bw-plugin-host`, which wraps each WASM export in a
struct that implements the same trait (see
[PLUGINS.md §5](PLUGINS.md#5-host-integration)).

## 7. Transfer engine

### 7.1 Concurrency model

- **Tokio multi-threaded runtime** for network I/O.
- **One `JobActor` task per active job.** It owns the job's state, segment
  map, and connections; it receives `JobCommand`s over a bounded `mpsc`.
- **`Scheduler` task** owns queue ordering and decides which jobs are active:
  per queue, by position, up to the queue's concurrency limit, inside its
  schedule window.
- **`DiskWriter` pool** (dedicated threads, not the async runtime) performs
  positional writes. Each job gets a bounded write queue (16 MiB);
  backpressure from a slow disk throttles network reads instead of growing
  memory.
- **`Checkpointer` task** runs once per second while a job writes (with
  none it sets no timer, so an idle engine never wakes): for every job with new
  blocks it syncs the part file, then commits all changed segment maps in one
  SQLite transaction. The write queue is drained first.
- **`StateWriter` thread** is the only SQLite writer; reads use a small
  read-only connection pool.

### 7.2 Segmentation

```text
resource: [████████████░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░]
                       ▲ conn A          ▲ conn B          ▲ conn C
idle conn D arrives → split the largest remaining range at its midpoint,
                      aligned to block size, if remaining ≥ min_segment (1 MiB)
```

1. **Probe** the source: size, range support, validator, digests. Requests
   send `Accept-Encoding: identity` so ranges and digests refer to file bytes.
   The adapter follows `301`, `302`, `303`, `307`, and `308` redirects, up to
   ten in a row, and resolves a relative `Location` against the URL that sent
   it. Every hop carries the same `Range` and `If-Range`. An eleventh redirect
   fails the request with a fatal `http_status` error; a loop ends the same
   way. Cookies and extra headers go only to the origin they were captured
   for ([§12.3](#123-security)), so a hop to the same host over `http`
   carries none; so do credentials, sent only once a hop of that origin
   answers `401` ([FEATURES F-2.6](FEATURES.md#f-26-custom-request-options--mvp--fr-t12)).
   A Digest server's `rspauth` (`Authentication-Info`) is not checked:
   with `qop=auth` it covers no byte of the body, so it cannot tell a
   file sent by the server from one swapped on the way; the job's
   checksums and `Content-Digest` ([§7.6](#76-verification)) are what
   check the bytes. The user agent goes to every hop, and the referrer as a
   browser's default policy, `strict-origin-when-cross-origin`, sends it:
   whole to its own origin, only its origin (`https://example.com/`) to
   any other, and nothing from an `https` referrer to an `http` URL.
2. **Initial plan**: `n = min(per_job, host_budget, ceil(size / min_segment))`,
   where `per_job` is the job's own `maxConnections`, else `connections.per_job`
   equal segments. If ranges are unsupported, the size is unknown, or the
   server applies a content coding anyway, the job uses a single stream.
   After an interruption it restarts from zero, unless the source serves
   ranges and the stored validator still matches: then it resumes from
   the last byte written ([§7.3](#73-resume-and-validation)).
3. **Work stealing**: when a connection finishes, it takes the second half of
   the largest unfinished segment (largest *remaining time* when per-segment
   speed is known), both measured past the pieces its connections' requests
   may hold under a content check ([§7.6](#76-verification)), so a segment
   held whole leaves the next largest to split. The donor stops at the split point: an
   HTTP/2 or HTTP/3 stream is reset there; an HTTP/1.1 connection is
   closed there.
4. **Slow-connection replacement**: a connection below 25% of the job median
   speed for 10 s is closed and its range is re-split.
5. **Silent connections**: a connection that has received nothing for
   `connections.stall_after` (10 s), counted from its request until the
   first byte, is `stalled` in `job.get` connections, as of the speed
   sample each second; it stays open, and is `downloading` again once
   bytes arrive. A request whose server sends nothing for
   `connections.read_timeout` (30 s), while its response or the next body
   bytes are due, fails with a transient `network` error, and the
   connection is retried like any failed one ([§5.1](#51-job-state-machine)),
   from the last byte written. The timeout runs per wait, so a slow
   body that keeps sending never trips it. The engine passes the value in
   each request's `RequestOptions`, read from settings as the attempt
   starts, and adapters time it on `ClockPort`: running connections keep the
   value they started with, and the next attempt uses a changed one. The
   stall interval is fixed per attempt the same way.
6. **Adaptive connection count**: increase connections while aggregate speed
   rises by ≥ 5% per added connection; stop and drop one when the server
   returns 429/503 or speed falls. The result is stored in the `HostProfile`
   so the next download starts at the learned value.
7. **Endgame**: in the last 2% the slowest range may be raced by a second
   connection; the first to finish wins and the loser is cancelled before its
   bytes reach the writer.

A "connection" is one concurrent range request. Over HTTP/2 and HTTP/3 the
adapter multiplexes requests on one transport connection and opens another
only when adaptive probing shows it raises throughput.

Every request the engine sends through a protocol adapter, for a job or
for `job.probe`, counts as a connection under `connections.per_host` and
`connections.global`: a job's probe, its range requests and their retries,
a sidecar checksum lookup
([FEATURES F-4.1](FEATURES.md#f-41-checksum-verification--mvp--fr-i1-fr-i2)),
and `job.probe`'s probe. A request counts against the host of the link it
was sent for, wherever a redirect takes it. Requests the engine does not
send through an adapter for a job have bounds of their own and do not
count: the BitTorrent slice's tracker announces and peer connections,
which its swarm bounds ([§6.3](#63-swarmport)), and the requests plugins
send over `bitwire:plugin/http`, which the plugin host bounds by its
instance limits ([PLUGINS §3.2](PLUGINS.md#32-limits)).

The engine reaches its protocol adapters, built-in or plugin, only through
one gateway, which sends a probe or opens a range only under a permit: a
place under both caps, granted for one source. The request goes to the
permit's source, so a permit counts for one host, and the gateway borrows
the permit for as long as the request or its response lasts, so one
permit backs one request at a time. A reply with `Retry-After` quiets the
host before the gateway hands the permit back, so no request waiting for
that place sends before the quiet period is in force. Quiet periods are
kept in memory and end with the engine; a restart starts every host free
to send (FEATURES F-2.3). A request waits for its place first come,
first served, behind every request, of any job or `job.probe`, that
asked before it, so no job on a host waits for ever while others start.
It waits for the host's cap and then the global one; every request takes
its places in that order, so the two caps cannot hold each other up. A
job's probe lets go of its place as the probe returns, before the job
plans its ranges, so it never waits on its own connections, which then
queue like any other request. A pause, stop, or removal while a job's
request waits for its place ends the wait at once, as the client hanging
up or the engine's stop ends a `job.probe`'s ([§9.2](#92-protocol)),
which waits at most 5 seconds.

While a job wants a place under a cap and holds none there (it waits in
line for one, or its probe returned and its first range has not opened),
no other job that holds a place there takes another, and one granted a
place while it does gives the place back, unless enough places stand free
for every such job. Each job keeps what it holds; the next place to come
free, at the latest when another job's range ends, goes to the job
without. A place counts for its job only once the request holds both:
one held while the request waits for the other cap holds no job back. A
lowered limit retires places as they come back, and a request holding
the host's place while it waits for a global one gives its host place up
as retired once the global one comes, then asks for both again, behind
every request waiting by then; so no request is sent past a lowered
limit, and those open go on. A job counts
in the speed limiter's shares ([§7.4](#74-bandwidth-control)) from the
start of its attempt, before its probe waits, so the jobs under a limit
trim to make room for it.

### 7.3 Resume and validation

Range requests carry `If-Range` with the stored validator (strong ETag, else
Last-Modified); the adapter also checks the `Content-Range` total against the
known size. A `200` reply, a different total, or a changed validator means the
remote changed. Behavior then follows `resume.on_remote_change`: `restart`
(default), `fail`, or `trust` (user-forced, also required when the server
offers no validator).

A resumed job trusts its stored segment map only as far as its part on
disk reaches: before it fetches, it asks the storage how long the part is
(`StoragePort::part_size`), and a part that is missing, or shorter than
the last byte the map says is written, starts the download over, so no
file is finished with bytes it never received.

`job.refreshSource` replaces an expired URL (403/410 → `Failed` with
`link_expired`). Progress is kept when size and validator match the stored
ones; otherwise `resume.on_remote_change` applies. Saved secrets stay on
their origin ([§9.2](#92-protocol)): while the job has any, credentials
included (sealed, or a login its stored link still holds), a new URL on
another origin is refused (`invalid_input`, `data.field` naming the first
secret held, `credentials` for credentials), so they never follow the
link to a site they were not given for; reading them needs the credential
store, whose failure is the error returned.

A job stored before a link's user name and password moved into its
credentials still holds them in its link. Before `Engine::start` returns,
the engine moves each into the job's sealed context, unless it has
credentials of its own: it strips the link and bumps the context revision
in one commit, which also writes the engine mark `credentials.scrub_owed`
([§8.1](#81-engine-state-sqlite)). The mark is set in that erasing
transaction, so a move whose checkpoint is busy is still stored and
counted as moved, never as `link_logins_not_moved`. The pass's credential work shares one
10 s deadline on the engine clock (A-105). It stops at the first job the
credential store does not answer for, or at the deadline. The logins left
stay in their links, are counted in the typed warning
`link_logins_not_moved {count}`, and are moved at the next start. Jobs
without a stored login are served as usual. An attempt moves its own
job's login before it plans a request, and fails with
`credentials_unavailable` while the store does not answer, sending
nothing; the login then stays only in the stored link. Every view, event,
message, and `Debug` format shows the link without it: `Debug` shows the
user as `Some(<redacted>)` or `None` and the password as `<redacted>`. A
login no job could send is dropped with it.

After a move commits, the engine settles the store's files in this order:
1. A checked `wal_checkpoint(TRUNCATE)`, retried after 100 ms, 400 ms and
   1.6 s on the engine clock.
2. The purge.
3. A scrub of each pre-migration copy `bitwire.db.pre-<N>`. The moved jobs'
   links there are stripped, and their sealed context and revision are
   replaced with the live ones, so a restored copy still signs in. A
   replaced sign-in is scrubbed like a moved one: no backup keeps a
   credential the live store no longer holds in that form, so the backup
   scrub copies the live sealed row and its revision into that job's row
   in each backup, exactly as for moved logins. The copied row carries the
   live key id, so a restore opens it with the current key, which is the
   key the keychain holds. A restored backup gets the current sign-in for
   that job, not the one it held when it was taken. That is intended: old
   credentials aren't kept. Copying the revision with the row keeps the
   context-revision check consistent. A copy that holds no row for the job
   gains none. A sealed context the live store has no row for, as a
   removed job's or a cleared sign-in's, is deleted from the copy. Then
   the copy gets a checked TRUNCATE and a VACUUM. The copy is never
   deleted.

The mark is cleared only when all three succeed, by the scrub's own
commit; the store never clears it. The same scrub settles the mark a
commit that erases a sealed context sets, soon after that commit
([§8.1](#81-engine-state-sqlite)). Otherwise the start goes
on and the scrub is owed, with the typed warning
`credentials_scrub_owed`. It is tried again at each checkpoint interval,
at the next start, and soon after the next commit that sets the mark. A
clean exit runs a pending scrub. "Owed" means the durable mark is set,
not only that a scrub has already failed: the exit reads the mark, so a
clean exit within 1 s of a commit that set it runs the scrub too, within
the same bounded retries (100/400/1600 ms, at most 2.1 s), and clears
the mark only when it succeeds. An exit forced by a signal or by the
system skips it, and the mark stays owed for the next start, which runs
it. Once the engine begins to stop, by either exit, no other scrub starts
or tries again: the scrub soon after a commit and the one at each
checkpoint interval read the stop under the lock the exit's scrub holds
for its whole run, so none starts after it. One already under way ends
the attempt it is in, waits for no further retry and stays owed; the
exit's scrub then runs its own full retries, which are the last, so a
clean exit waits out at most that one attempt and its own sequence
(#676).
A start whose own checkpoint is busy or leaves frames behind still opens
the store, and the scrub stays owed (§8.1). A copy written before schema 13
has no context revision, so a restore of it opens with the job's context
unreadable. The freed blocks of the file system and the drive stay out of
reach ([§8.1](#81-engine-state-sqlite)).

### 7.4 Bandwidth control

Hierarchical token buckets, one tree for download and one for upload:

```text
Global bucket ─┬─ Queue "default" bucket ─┬─ Job bucket ─┬─ connection
               │                          │              └─ connection
               └─ Queue "night" bucket    └─ Job bucket
```

The buckets (`bw-core`) keep byte positions: a reservation is the position
its last byte reaches and passes once the bucket has earned that far. The
limiter (`bw-app`) paces what each connection reads, after the adapter
hands a chunk over and before it is written, so the job's speed and ETA
measure what passed and `connections.read_timeout` never counts time spent
waiting for it. Probes and sidecar files are not paced; they read no body
or a few bytes. A job's bucket holds its own `downloadLimit`
([§9.2](#92-protocol)), unlimited when it has none; it exists while an
attempt of the job runs, starts with no credit, and stays with the job
when it moves to another queue.

- **Pieces.** A chunk passes a piece at a time: a quarter second of the
  tightest rate above the job, but no more than 64 KiB or a millisecond of
  that rate, whichever is larger, since a wait lasts whole milliseconds.
  An idle bucket keeps credit for one piece or 20 ms
  of its rate, whichever is larger, so a wait that ends late loses nothing
  and the full range up to 100 GB/s holds.
- **Fairness.** A job's connections take turns, one piece each, and a
  connection passes the piece it paid for over as many chunks as it takes,
  so they share the job's rate by bytes whatever their chunk sizes; what a
  stream that ended had paid for and not passed goes to the others. Each
  bucket is paid in blocks of its own piece size, the same for every job
  under it, so jobs share it by bytes whatever their connection count; the
  next block is reserved ahead, so waiting at one level overlaps the pace
  of another and a job limited by its queue still gets its queue's rate.
- **Changes.** A rate change applies at once: the bucket keeps what it
  earned and drops every reservation beyond that, the jobs under it forfeit
  what they paid and reserved in it at the old rate (credit in other
  buckets stays) and what their connections paid and have not passed,
  their waiting pieces look again, and a piece is sized at the rate in
  effect after each wait. Jobs under other buckets keep their credit and
  are not woken. A
  job moved to another queue waits on that queue's bucket from its next
  piece. A job's queue and own limit reach the limiter under the lock its
  record's commit takes, and a transfer joins the limiter from the record
  read under that lock, so no change lands between and the limiter never
  holds an older value than the store. What a job paid or reserved and will not pass goes back to the
  bucket when its attempt ends, a read waiting for it is dropped with it,
  or the job leaves the bucket's queue, so the next reservation gets it.
- **Connections.** Under a limit a job runs no more connections than its
  share keeps receiving: its share is each limited bucket's rate split
  among the jobs under it, the smallest of these (its own bucket has it
  alone). A job under the bucket takes an even share or its own limit,
  whichever is less, and what one leaves goes to the others: a queue at
  64 KB/s with one job held at 1 KB/s by its own limit gives another
  63 KB/s. It runs as many as still each receive a piece at least every
  half of `connections.stall_after`, so none shows as stalled; at least
  one runs.
  While a piece of the job waits for the limiter its speeds are the
  limit's, so no connection is replaced as slow, the endgame races none,
  and the adaptive count holds; once no piece waits the count probes
  upward again ([§7.2](#72-segmentation)).
- **No limit.** Unlimited levels short-circuit; with no limit anywhere a
  chunk passes without taking a lock.
- **Learning.** An attempt that waited for the limiter does not store its
  connection count in the host's profile ([§7.2](#72-segmentation)): it
  says nothing about the host.

- **Plugin protocol adapters** are paced by the same wrapper as the
  built-in ones: the limiter wraps the protocol port an attempt uses,
  whichever adapter is behind it, so `bw-plugin-host` takes no part.
- **Swarm sessions** receive a rate, not tokens ([§6.3](#63-swarmport)).
- **Auto mode** (F-2.12, v1.0) yields to interactive traffic: the engine
  times a TCP handshake to an active download host every 2 s, tracks the
  10-minute minimum as the base delay, and when the smoothed sample exceeds
  base + 50 ms multiplies the global download rate by 0.8; otherwise it adds
  5% per second up to the configured limit (delay-based, after RFC 6817).

### 7.5 Disk I/O

- Writes go to `<name>.<job-id-prefix>.bwpart` in the target directory (same
  filesystem, so finalize is an atomic rename).
- Preallocation follows `storage.preallocate`:

  | OS      | `auto` (default)                                               | `full`                                   |
  | ------- | -------------------------------------------------------------- | ---------------------------------------- |
  | Linux   | `fallocate(2)`; sparse `ftruncate` if unsupported              | same as `auto`                           |
  | macOS   | `fcntl(F_PREALLOCATE)` (contiguous, then any) + `ftruncate`    | same as `auto`                           |
  | Windows | Sparse file (`FSCTL_SET_SPARSE`) + `SetEndOfFile`              | `FileAllocationInfo` reservation; NTFS zero-fills gaps before out-of-order writes |

  A volume without sparse files (FAT, exFAT, some network shares) answers
  `FSCTL_SET_SPARSE` with `ERROR_INVALID_FUNCTION` or `ERROR_NOT_SUPPORTED`
  and gets a plain resize; any other failure fails the job's preparation.
  `SetFileValidData` is never used: it needs `SE_MANAGE_VOLUME_NAME` and can
  expose stale disk contents. `none` skips preallocation everywhere.
- Positional writes (`pwrite` / `WriteFile` with an `OVERLAPPED` offset) from
  the writer pool. Buffers are coalesced up to 1 MiB per write.
- The part file is synced before each checkpoint commit (`fdatasync` on
  Linux, `fsync` on macOS and FreeBSD, `FlushFileBuffers` on Windows), so the
  persisted segment map never claims bytes the OS has not accepted as durable.
  The checkpointer runs on the checkpoint interval only while a job is
  running; with none it waits for one, so an idle engine never wakes for it.
- A job's conflict policy is fixed when it is added: its own from
  `job.add`, else `storage.conflict` as it is then. It is stored with the
  job, so a later change to the setting never changes what a queued or
  running job does to an existing file; only `job.update` changes it. A
  job stored before jobs kept their policy keeps `Rename`, under which it
  was always placed. A stored policy this version does not know never
  makes the job unreadable: the job acts under `Fail`, the safest, and the
  value is saved back as it was read. Two jobs never
  share a name: a name another job holds is numbered under every policy.
  A name a file has is numbered at add, and again after the probe, only
  under `Rename`. The policy applies to the wanted name alone: a numbered
  name (`name (1).ext` on) skips every file and every other job's name
  under every policy. Anything
  at a name holds it, a link included, even one that points nowhere: the
  check never follows a link. A job's
  name also holds its part's, `<name>.bwpart`: no job takes another's
  part name, nor a name whose part name another job holds, and a name
  whose part name a file already has is numbered, so a new job never
  opens or deletes that file as a stale part; these hold under every
  policy. A torrent job holds one claim set as long as it exists,
  finished or not: its folder (or single file) with every path below it,
  and its part store `<name>.parts` with that store's part. A job whose
  own name or part would fall in a torrent's set is numbered around it,
  a torrent whose folder would hold another job's name or part is
  numbered, and a job whose folder lies inside a torrent's folder is
  refused (`invalid_input`, `data.field` `directory`, `data.path` where
  the params give the folder, `data.jobId` the torrent), since no
  numbered name is free there. Numbering stops at `(9999)`: past it an
  add is refused, and a torrent's root at its first run fails the job
  with `file_exists` and `names_exhausted`. A torrent's root is settled again
  at its first run, in the folder its category gives it then, which is
  fixed from that moment, so its claims and its writes name one place. A
  removed torrent keeps its set while Undo can bring it back, and a
  torrent's set holds the files it placed outside its root too. Claims compare paths component by component, each folded by
  `NameFolding::STRICTEST`, whatever the volume: two jobs never write
  paths that any volume would hold as one. A check against a file
  already on disk folds by the volume's own rule. A torrent's conflict policy applies to its root as to a file's name:
  Skip skips the job, Fail refuses it, Rename numbers the root at first
  run, and Overwrite writes into an existing folder, replacing only the
  files the torrent places; a link or a non-folder at the root is refused
  under every policy, with `file_exists` and the detail
  `file_in_the_way`, at the first run and at every run after it. Parts and files below a job's folder are opened
  through `StoragePort` beneath that folder, never through a link. `job.add`
  leaves out an entry under `Skip` whose own name a file has, listing it
  in `notAdded` (reason `file_exists`). Under `Skip` and `Fail`, each attempt checks the name after the probe and, when a
  file has it, fails the job with `file_exists` before fetching; under
  `Skip` the attempt checks again at each progress sample and stops
  fetching once a file has the name. Finalize applies the policy again,
  so a file that appears during the download is numbered around
  (`Rename`), replaced once the download is complete and verified
  (`Overwrite`), or kept with the job failed as `file_exists` (`Skip`,
  `Fail`). The failure's `detail` names the policy that stopped the job:
  `conflict_skip` or `conflict_fail`. A refused finalize keeps the
  part, so `job.retry` once the name is free, or after a rename, places it
  without fetching it again; a download the server gave no size for has
  its size and a complete segment map stored once every byte is on disk,
  so this holds for it too.
- `Overwrite` replaces in two steps once the download is verified: the
  file with the name goes to the Trash (`StoragePort::trash`; a link goes
  itself, never what it points to), then the part takes the free name
  with the same no-replace move as every policy. A folder with the name
  is never replaced: the job fails with `file_exists`, `detail`
  `folder_in_the_way`. A file the Trash will not take stays, and the job
  fails with its `storage` error: `permission_denied` for a locked file
  or a folder no file can leave. Either way the part is kept. A folder no
  file can enter refuses the move the same way under every policy. An engine
  that stops between the steps leaves the old file in the Trash and the
  part in place, and the next attempt, which finds the name free, places
  the part without fetching it again; a file that takes the name between
  the steps is kept, and the job fails with `file_exists`.
- A finished job whose file `Overwrite` replaces stops owning the name
  before the file goes to the Trash, in a commit of its own, so no moment
  has two owners: the job is marked `fileReplaced` (stored in its options
  JSON, so no migration), and removing it with its data, **Open**, and
  **Reveal** leave the new file alone. When the file stays (a folder, or
  a Trash that will not take it), the mark is taken back. A torrent job
  that replaces a finished job's file marks that job the same way, and a
  finished torrent job one of whose selected files another job replaces
  is marked as a whole: removing it with its data then trashes none of
  its files, since which ones are still its own is not recorded per file.
- Finalize renames without clobbering under every policy
  (`renameat2(RENAME_NOREPLACE)`, `renamex_np(RENAME_EXCL)`, `MoveFileExW`
  without `MOVEFILE_REPLACE_EXISTING`; `link` + `unlink` where neither
  exists), then applies the origin marker (NFR-S6).
  - Where the volume has neither (exFAT and FAT on macOS), finalize claims
    the name: an exclusive create (`O_CREAT | O_EXCL`, `CREATE_NEW`) makes
    the final path hold a short tag naming the part file, the tag is synced,
    and the part is renamed over it. A file that exists when the claim is
    made is never replaced. Unlike the atomic paths, a process that deletes
    or replaces the claim between the create and the rename loses its file
    to the rename, and the claim is visible at the final path meanwhile.
  - A claim left by an interrupted finalize is taken over by the next
    finalize of the same part. A claim whose part is gone (discarded or
    moved) does not hold its name: `exists` reports it free, and the next
    finalize or move onto that name removes it. A crash before the tag
    reaches the disk can leave an empty file at the name, which counts as
    someone else's file.
  - A name that holds its own part, `<name>.bwpart`, claimed there or
    linked there by a `link` + `unlink` finalize that stopped before the
    `unlink`, holds the job's own bytes: `exists` reports it free, so no
    policy fails the job with `file_exists`, and the next finalize takes
    it over, unlinking the part when it is already linked, so no part is
    left behind. Windows tells linked files apart by file index, which the
    standard library does not expose, so there a linked name counts as
    taken (Windows finalizes with `MoveFileExW`, which leaves no link).
- Free space is checked before start and at every checkpoint; the job moves
  to `Paused` with reason `disk_full` rather than failing.

### 7.6 Verification

Hashing runs incrementally as contiguous prefixes complete, so most of the
cost is paid during transfer. Remaining ranges are hashed on a blocking pool
at the end. The hasher reads the prefix back from the part file in 4 MiB
chunks, so no write waits for it. Every attempt hashes from the first byte:
a download resumed after the engine restarts is still verified whole. While
hashing, the job is `verifying` and `job.progress` reports `verifiedBytes`. BLAKE3 uses its SIMD path; SHA-2 uses platform-accelerated
implementations where available.

- Digest fields, one parser for all:
  - `Repr-Digest` (RFC 9530) and the obsolete `Digest` (RFC 3230, an
    instance digest) describe the whole file and join the probe's
    checksums. `Content-Digest` (RFC 9530) and the obsolete `Content-MD5`
    (RFC 1864) describe the content of one response, so on a `206` they
    cover only its `Content-Range`, and on a `200` its whole body, to the
    end of the stream when it gives no `Content-Length` (checked when the
    stream ends). They cover the content as sent, any `Content-Encoding`
    included; the adapter asks for `identity` and decodes nothing, so
    that is what is written and checked.
  - An obsolete field is read only when its replacement is absent:
    `Digest` without `Repr-Digest`, `Content-MD5` without
    `Content-Digest`.
  - Several field lines are joined with `,` (RFC 9110 §5.3). `Repr-Digest`
    and `Content-Digest` are parsed as RFC 8941 dictionaries: one that
    does not parse (an upper-case key, a stray character, a trailing
    comma) is ignored whole; of duplicate keys the last counts; members
    that are not byte sequences, and every parameter, are skipped. Byte
    sequences are read with or without `=` padding, as RFC 8941 §4.2.7
    asks. `Digest` is read only
    for `md5`, `sha`, `sha-256`, `sha-512`, and their `id-` forms, whose
    values are digests too; `sha` is SHA-1.
  - Probes send `Want-Repr-Digest` and ranges send `Want-Content-Digest`,
    both `sha-256=10, sha-512=5`.
- A response with a content digest is hashed as it is read, every byte,
  on the verifier's hashers in batches of up to 1 MiB, each fed through
  the verifier's `hash` (on the blocking pool, for the built-in one), and
  checked when its last covered byte is read. Its bytes are written as
  they arrive, but none of them counts as complete, in memory or in any
  checkpoint, until the check passes. A response that ends sooner, for
  any reason (pause, stop, crash, a failed connection, a racer that took
  its segment's last bytes, a slow connection replaced, another range
  failing the job while its check still hashes), leaves its bytes
  to be fetched again: within the attempt they go back in line, once any
  write to them has landed; a later attempt finds them missing. Each
  connection counts only the bytes it wrote itself, after its own
  response passed, so what is on disk is what was hashed. A stream that
  ends before the last byte its digests cover, unless they cover a body
  to its end, was cut short rather than failed: it is retried as a
  dropped connection and uses none of the check's budget.
- So that a held response is never large, checked ranges are asked for in
  pieces. Pieces lie on a grid of `Tuning::checked_piece` bytes from the
  file's start (a tuning value like the other §7.2 tunables, not a
  setting; a whole, non-zero number of segment-map blocks, or the engine
  refuses to start, so every piece ends on a block boundary; 16 MiB, 256
  segment-map blocks: a drop costs at most 16 MiB,
  and at the 12 MB/s one of eight connections gets on a 100 MB/s link a
  piece lasts over a second, so its one extra request costs a few
  percent). Once any response of the attempt gives a content digest worth
  checking, each request of a source that serves ranges asks for the rest
  of the piece it starts in. A job that already holds a checksum its
  server sent (a piece, or a whole-file digest from its headers) and
  still checks content digests asks so from its first request, since its
  server is expected to send them again. A response that still covers more than a
  piece, such as the first of a segment, is closed once its headers
  arrive, before any body byte is read, and asked for again a piece at a
  time. Each piece that passes counts at once, so it is progress: it
  resets the connection's retries as any written byte does, a pause
  keeps it, and the segment map and `job.progress` move a piece at a
  time. Each piece is a new request: a connection that would send the
  next one, or its first, or ask again after a response closed at its
  headers, while
  the job or its host is quiet after a `Retry-After` (F-2.3) ends
  instead, and the rest of its range waits in line, holding no
  connection permit, until the period is over. A `Retry-After` in reply
  to a piece request quiets the job and its host the moment it arrives,
  so no other connection's next piece goes out; one in reply to a whole
  segment does so when the coordinator handles the failed connection,
  as before content checks, so a connection that finished just before
  still takes half of the refused range. Once requests go by piece, a connection keeps the piece it asks
  for from a split from the moment the request goes out until its
  headers show no content check, and for the whole of a checked
  response; an idle connection splits only what lies past it. Before
  that, and always for a server that sends no digest, a request is
  split like any other (§7.2), headers or not, so such a download makes
  the requests it made before content checks; a checked response whose
  segment a split shortened before its headers came is read only to
  where the segment now ends, and its bytes are fetched again. Racing and slow-connection
  replacement follow §7.2 alike for checked and unchecked connections;
  either costs a checked connection at most the piece under way. A
  racer claims only bytes no connection has claimed, and each byte is
  judged by the response that delivered it: a racer whose response gives
  no digest, as a node of a CDN that mixes them may send, counts its
  bytes as any unchecked response does, even inside a piece another
  connection holds under check, while that connection's own claims
  still wait for its check. Keeping a racer out of a held piece would
  leave the stalled piece the race exists for unraced.
- A source that cannot be asked for pieces (no ranges, or no known size)
  sends one body per attempt, on one connection. A body from byte 0
  covers the whole file, so its content digest is kept as a whole-file
  checksum (origin `body`), stored on the job before any byte of the
  body counts; the bytes count as they arrive, as without the header,
  and the file is checked when it verifies, with the restart rule below.
  A body resumed from a later byte, which only a source that serves
  ranges of unknown size sends, covers the rest of the file alone: its
  digest is neither kept nor checked, and its bytes count as they arrive.
  Each attempt's probe replaces the header checksums of the attempt
  before, except after a whole-file mismatch restart (below). The first
  body's digest stays while an attempt resumes the file, since a resume
  needs the validator to still match, so the resumed file is checked
  against it as well as against the checksums the job holds besides,
  such as the user's, a sidecar's, or the probe's; an attempt that
  starts again from byte 0 drops it for the new body's. A job paused while it
  verifies keeps the first body's digest, since it resumes without a
  probe. On a source that serves ranges of a known size the whole-file
  response is checked as one piece when it is no larger than one, and
  closed at its headers otherwise: a whole-file checksum there would have
  to outlive later probes that do not report it, while the resumed bytes
  it covers stay on disk. By source and attempt:

  | Source | First attempt | Resume (pause, stop, drop, crash) | Restart after a mismatch | Re-download |
  | --- | --- | --- | --- | --- |
  | Size known, ranges | pieces, each checked | the missing pieces, each checked | from byte 0, in checked pieces | from byte 0, in checked pieces |
  | Size known, no ranges | one body from byte 0, its digest kept as the file's | from byte 0 again, its digest kept as the file's | from byte 0, its digest added to those the first file failed | from byte 0, its digest kept as the file's |
  | Size unknown, ranges | one body from byte 0, its digest kept as the file's | from the last byte written, its digest neither kept nor checked; the file checked against the first body's | from byte 0, its digest added to those the first file failed | from byte 0, its digest kept as the file's |
  | Size unknown, no ranges | one body from byte 0, its digest kept as the file's | from byte 0 again, its digest kept as the file's | from byte 0, its digest added to those the first file failed | from byte 0, its digest kept as the file's |

- A response
  whose digests cover bytes outside the range asked for (a `200` to a
  closed range, a larger `206`) cannot be checked from what is read; it
  is closed at its headers, nothing of it counts, and the same request is
  sent again at once, using no retry. A second such reply to a request
  from the same byte shows the server answers so: as for a digest found
  wrong, the job stops checking `Content-Digest` and `Content-MD5`
  (`ignores_content_digest`), stored with the digest, scoped to the bytes
  it covers and with no computed digest, before any byte counts, and
  reads its responses unchecked, as it would without them, with or
  without a whole-file checksum, which still applies. Requests stop
  going by piece once the job ignores content digests.
- When the check fails, only the bytes the failing connection claimed
  from that response are queued again, to the byte, at once; the blocks
  they touch that are not complete are marked failed in the segment map.
  A complete block holds bytes that passed their own check and is never
  dropped, so a refetch never reaches into a neighbouring range another
  connection holds. The refetch asks for those bytes in one request, and
  no connection takes part of them first, so its check covers the bytes
  of the one that failed. A content check has its own budget, apart from the
  retry policy and the attempt's, kept on bytes, not on the ranges digests
  cover: bytes that fail a digest are fetched again once within an
  attempt. A failure of any response that covers some of them again is
  their second, however a split, racer or handover has cut the range
  since, and decides, on any number of connections:
  - anything but the same range, digest algorithm and hash as before
    (another range over them, or the same range hashing otherwise): the
    server is sending bad bytes; the job fails with
    `checksum_mismatch` (fatal), without the job-level retry loop;
  - the same range hashing as before in the same algorithm, so the same
    bytes served again, on a job with a whole-file
    checksum a verifier computes: the digest is taken to be what is
    wrong. The job stops checking `Content-Digest` and `Content-MD5`
    (`ignores_content_digest`), and that flag and the failed piece are
    stored on the job before those bytes, or any byte after them, count;
    the whole-file checksum still applies, so a wrong file still fails
    verification;
  - the same range hashing as before, on a job without one: a cache or
    proxy serving one bad copy twice looks the same, and nothing would
    catch it later, so the job fails with `checksum_mismatch` (fatal).
  Either way the job keeps the failed digest as a `Range`-scoped
  checksum with what the bytes hashed to, for the Integrity tab; a
  verdict on the whole file looks only at whole-file checksums. On part
  of the file, a content digest equal to a whole-file checksum of the
  same algorithm is a mislabeled `Repr-Digest` and is not checked.
  Re-download, and the restart after a whole-file mismatch, check
  content digests again and drop the piece checksums: the file failed,
  so a digest the job ignored may have been right. A plain retry drops the pieces that failed, since their
  bytes are fetched and checked again, and keeps an ignored digest and
  its pieces. The file never takes its final
  name with failed blocks: they are missing, so the transfer is not
  complete. Failed blocks are cleared as they are written again, and by
  Re-download, which starts from an empty map. Hashing during the
  transfer reads only bytes that count as complete, so it never hashes
  bytes a check rejects.
- Sidecar discovery (F-4.1) answers within the `job.probe` reply rather
  than in a later notification: the reply already carries the probe, and
  the add dialog fills its field from it. So the lookup has an overall
  deadline of 2 seconds on the injected clock, and `job.probe` waits for
  it no longer. Its requests take connection permits and honor the
  host's quiet period as a job's requests do.
- Metalink and torrent piece hashes, and demoting the source of a failed
  chunk among several sources, come with multi-source jobs (F-2.2).
- A whole-file mismatch restarts the resource once. A second mismatch fails
  the job with `checksum_mismatch`; the part file is kept for inspection and
  never renamed to the final path. The computed digest is stored as
  `actual`. The job counts its restarts (`mismatch_restarts`), so the one
  restart is known across engine restarts and whatever later probes
  report; the restart clears `actual`, and the new download reads as not
  yet verified. After a restart the source's checksums are only added to:
  a digest the first file failed stays enforced. Re-download (`job.retry`
  with `isRestart`) clears `actual` and the count, so the fresh download
  gets its own restart; a plain retry verifies the kept bytes again.
- A job paused, or left by an engine that stopped, while it verifies has
  every byte on disk; it resumes from `Starting` straight to `Verifying`
  without probing, so an expired link or a changed validator cannot fail
  or discard a complete file.
- A checksum changed with `job.update` while the job runs applies to the
  verification that follows, or to the one under way: the verdict is
  taken against the checksums the job has when hashing ends, and hashing
  starts over when an algorithm is new.
- Algorithms and signature schemes come from `VerifyPort` adapters; plugin
  verifiers hash after the transfer completes, not incrementally. A checksum
  whose algorithm no adapter provides is shown as unsupported and not
  enforced. An adapter that lists an algorithm but cannot hash with it
  fails the job with `plugin_fault`; the check is never skipped.

## 8. Persistence

### 8.1 Engine state (SQLite)

- One database per engine: `<data_dir>/bitwire.db`, WAL mode,
  `synchronous=NORMAL`, checkpoint on idle. After power loss the database may
  roll back to its last WAL sync; this only under-reports progress.
  `secure_delete=ON` overwrites what a delete frees in the database file,
  but the WAL keeps the older frames until a checkpoint. Storing a sealed
  request context deletes the job's row first, so replacing one is a
  delete too, and a commit that deletes a row (a removed job, a
  `job.update` that replaces or clears the context) then runs
  `wal_checkpoint(TRUNCATE)`, and so does every open, for a commit a crash
  cut off before its checkpoint. The old context then leaves the database
  file and the WAL before the commit returns; a commit that only adds a
  row leaves the WAL to the idle checkpoint. A commit that deletes a
  private download's row (FEATURES F-7.3), known through `DELETE …
  RETURNING private_download`, erases as one that deletes a sealed
  context does, with a request context or none: it merges the search
  index, sets the mark below in its transaction, and runs the checkpoint.
  No backup a migration writes holds a private download (below), so the
  backup scrub has none to delete. A checkpoint that cannot
  finish, because it is busy or leaves frames behind, is never ignored.
  At open it does not refuse the open: the store opens, a scrub owed
  stays owed with its warning `credentials_scrub_owed`, and it is retried
  on its schedule. A checkpoint that fails with an I/O or corruption
  error, rather than busy, still refuses the open, as any other open
  error does. A commit that erases a sealed context sets
  `credentials.scrub_owed` inside the same transaction, so the mark is
  durable before the checkpoint runs, and a crash between the two leaves
  it set for the next start's scrub. The commit returns the transaction's
  result: a checkpoint after it that is busy, doesn't truncate, or fails
  with an I/O or corruption error is not an error for the caller, and the
  mark stays owed. `commit` stays Ok for the caller's writes. It also
  reports what happened to its checkpoint:
  `Checkpoint::{NotNeeded, Done, Busy, Failed(kind)}`, as a field of the
  commit's success value. The store's `rusqlite` error kind is mapped to a
  `StorageErrorKind`, with no path and no SQL: `no_space` for SQLite's
  `SQLITE_FULL`, `io` for `SQLITE_IOERR*`, as a failing disk is a
  distinct case worth telling apart, `permission_denied` for a refused or
  read-only file, and `other` for anything else, corruption included. A
  commit that erases nothing reports `NotNeeded`, sets no mark and runs no
  checkpoint. The engine logs `Failed` once, as
  `store_checkpoint_failed {kind}`, so a full disk logs
  `store_checkpoint_failed {kind: no_space}` and a SQLite I/O error logs
  `store_checkpoint_failed {kind: io}`. `Busy` is not logged; it is normal and
  the retry handles it. The store never clears the mark. Only the engine's
  scrub does: a truncate after a deletion empties the WAL, but the
  `bitwire.db.pre-<N>` backups still hold the deleted sealed row until the
  engine's backup scrub deletes it there. The engine's scrub runs the
  TRUNCATE checkpoint and then the backup scrub. When both succeed, it
  clears the mark in its own commit. That is the one place it clears
  ([§7.3](#73-resume-and-validation)). The engine runs its scrub at the
  next idle moment after a commit that set the mark (any outcome but
  `NotNeeded`), within 5 s, off the request path: once 1 s has passed on
  the engine clock with no other commit that set it, and never later than
  5 s after the first. This raises no warning; `credentials_scrub_owed` is
  still raised only when a scrub fails. No other commit gains a
  checkpoint. An open whose checkpoint is busy with no mark set does not
  set it: the WAL then holds no erased secret, and no warning is raised.
  Backups written before the
  delete still hold it, sealed, until the engine's scrub deletes it there
  ([§7.3](#73-resume-and-validation)). These overwrite the pages SQLite frees,
  not the blocks the file system or the drive frees. A copy-on-write file
  system (APFS, Btrfs), local snapshots, an SSD's wear levelling and the
  file system's journal may keep an old block, a moved login's included,
  until it is reused. Only full-disk encryption covers those (A-104).
  `secure_delete` costs nothing measurable
  on the checkpoint benchmark; the checkpoint adds about 0.6 ms to
  removing a job with a context (0.83–0.93 ms against 0.21–0.24 ms
  without, release build, macOS, 200 removals) and about 0.2 ms to a
  `job.update` commit that replaces one (0.29–0.34 ms against
  0.11–0.12 ms without, same conditions, 200 updates). The search
  index's merge (`optimize`) that a private download's delete makes costs
  about 50 ms and writes about the index's size at 100,000 rows; it stays,
  to be revisited past about 250,000 rows.
- A store write that meets `SQLITE_FULL` is `StateErrorKind::NoSpace`
  (#634); `SQLITE_IOERR*` stays `Io`, and a checkpoint that meets either
  is only logged, as above. The engine names a full disk under the store
  by the volume of the store's folder (`StatePort::folder`, asked of the
  storage port), absent when it can't be read. A job's write the store
  has no room for (its progress, a change of state, a retry's wait)
  pauses it with `disk_full` and `DiskFull { volume, needed_bytes: None,
  is_data_folder: true }`, stored as `jobs.disk_full_data_folder`; the
  wire's `DiskFullView.dataFolder` is set for it alone, and it never
  says the room needed. When the pause's own write has no room either,
  the job is held paused in memory with no transfer: the engine keeps
  the latest state per job (a newer one replaces an earlier), reads and
  schedules each held job as it is held, and writes the held states
  first, in the order they were made, ahead of the next write that
  finds room. Resume is the person's, as for any `disk_full` pause. The
  engine never stops, and a job never stays running. A restart applies
  the last stored state, so a job held while running is queued again
  ([§7.3](#73-resume-and-validation)). Shutdown tries the held states
  once and logs `store_pending_lost {count}` when it can't. A person's
  call that meets a full store is refused as `storage` `no_space`, with
  `data.volume` naming the data folder's volume when it was read, and
  nothing changes in memory; a read that meets it is refused the same,
  without the volume.
- Migrations embedded and versioned (`refinery`), forward-only, run in a
  transaction at startup. Before migrating, the engine writes
  `bitwire.db.scrub-<schema>` with `VACUUM INTO` and opens that copy with
  its journal in `DELETE` mode and `secure_delete` on. It deletes every
  private download's rows from it (`jobs.private_download` not 0; every
  table keyed by job id goes with the row), VACUUMs it, closes it, removes
  any side file, writes it to disk, renames it `bitwire.db.pre-<schema>`,
  and writes the folder to disk; it keeps the two newest. Only then does
  it migrate, so a restore of that backup lacks the private downloads that
  were in flight. A copy that cannot be scrubbed is deleted and the
  migration refused, and every open first deletes any `bitwire.db.scrub-*`
  a crash left. A copy from before schema v31 holds no private download.
  A link login's move scrubs the kept backups in place and never deletes
  one ([§7.3](#73-resume-and-validation)).
- Migrations are numbered 1, 2, 3, … without a gap. A new migration takes
  main's highest number plus one at the time it merges, renumbered if main
  gained one meanwhile; numbers are never reserved for work in flight. The
  runner applies only versions above the newest applied, so the engine
  refuses a database whose applied versions skip one, and a build whose
  own do, rather than leave a migration out.
- The job list's sort indexes add about 40 MB per 100,000 jobs, so the
  database roughly doubles. The migration that builds them takes about
  0.9 s at 100,000 jobs and 9 s at 1,000,000, in one transaction at
  startup after the backup copy. A list page holds the store's single
  connection for its whole read, about 26 ms at worst at 100,000 jobs, so
  an engine commit waits that long.
- Schema v19 adds an index of the input (`jobs_by_input`, on the input
  alone: a lookup reads the few jobs of one link and sorts them itself, so
  an `id` after it only costs space) and one of the stored state, to
  databases of 100,000 and 1,000,000 jobs whose links are about 200 bytes
  long. At 1,000,000 jobs the database is 939 MB at schema 18; the index
  of the input adds 216 MB (23%) and that of the state 17 MB (2%), 232 MB
  (25%) together. At 100,000 jobs they add 22 MB (23%) and 1 MB, to 93 MB.
  The migration, backup copy included, takes 0.4 s at 100,000 jobs and 3.8
  s at 1,000,000 (store benchmark `migrate`, release build, macOS, 10
  cores shared with other builds, load average 5.3 when it began). An
  index of the input being under a quarter of the database, a stored hash
  of the input, which would be smaller, is not kept: it would be a column
  that every write of a job's link must also write.
- The engine refuses to start on a newer schema than it knows. A downgraded
  engine that finds a matching backup offers to restore it
  (`bitwired --restore-backup`); part files then resume from the older map.
- Segment maps are stored as Roaring bitmaps of block indices in a `BLOB`
  column, updated by the Checkpointer: the completed blocks and, only when
  there are any, the failed blocks after them, so a map without failures is
  stored as before.

| Table           | Purpose                                               |
| --------------- | ----------------------------------------------------- |
| `queues`        | Queue definitions and policies                        |
| `jobs`          | Job rows, state, options (JSON; a save rewrites the keys this version reads, through the SQL function `bw_kept_options`, and keeps every other key, so a newer version's options outlive a save by an older one), tags, meta, timestamps, the job's place in the order jobs completed in (`completion_seq`, which only grows and never follows the clock: the last place handed out is the engine mark `history.completions`, written in the batch that completes the job, so a removed job's place is never handed out again; a mark the store cannot read goes on from the highest place a job holds or the clock belief's marks and readings name, which the engine log reports, and only then can the place of a removed newest job above all of those be handed out again) and when it started to age in the history (`ages_from`, set as it completes while the engine trusts the time through a hold of that run, otherwise by the first hold whose reading was first watched or followed after it completed, never earlier than `history.highest` or than its own `completed_at`, and `NULL` until then; `ageing_at`, the believed time that ageing started, before its own `completed_at` is applied, written with `ages_from` and read only to rebuild `history.highest` (a scan, as only store damage needs it); rows from before schema v22 are placed in the order they were stored and left `NULL`, so they start ageing at the first hold; FEATURES F-3.4) beside `completed_at`, the wall time it completed as people are shown it: both are stored because retention must not go by a wall clock that was wrong, and the display must not show a time the clock never read; two partial indexes over complete jobs, on the order and on the age, serve the retention pass, which reads only a job's id, order, and age, and only of the jobs past the policy, whether the job ignores `Content-Digest` (§7.6), and its category, whether the person set it, and whether its folder still follows it (FEATURES F-3.3); a row a migration left without a category gets one from the built-in rules as the store opens, and reads as those rules sort it should it still have none; `state_name` (the state without its details), `state_rank` (its place in a job's life, as `JobState::rank`), and `size_key` (the total size, -1 when unknown) are generated columns; `name_key` (the name as it sorts, through the SQL function `bw_sort_name`) and `checksum_key` (what the job's checksums found, as `checksum_rank`) are kept by triggers on `jobs` and `checksums`, so no write leaves them stale. A change to how names fold for sorting ships a migration that fills `name_key` again. Each filter and sort of the job list has an index ending in `id` (state, state then time added, state rank, queue, category, time added, size, name, checksum, and `jobs_by_position` from schema v2), so a page is read from its cursor on; the input has one too (`jobs_by_input`, schema v19), which the duplicate check of an add reads, and from schema v25 the add key (`add_key`, the key of the `job.add` row that added the job, with `add_fingerprint`, the SHA-256 of that row's canonical form, §9.2), under the partial unique index `jobs_by_add_key` where the key is not null; only the add's own write sets them, so no later save of the job changes them, and they go with the row; from schema v31 whether the job is a private download (`private_download`, FEATURES F-7.3), which likewise only the add's own write sets, and any value but 0 reads as private; and `job.counts` reads the indexes of the stored state (`jobs_by_stored_state`, schema v19, as an index of the generated `state_rank` cannot cover a read), queue, and category; filters that keep 2,000 jobs or fewer read their own index and sort what they keep. Ones that keep more walk the order's index, testing each job, in rounds of 4,000 jobs and then four times the last; before each next round the page counts its matches past the cursor up to that round's length, and when they are no more it reads them through their own index and sorts them instead. A page of a walk reads each round's first `n` index entries twice, to find its boundary and then to read its rows (`n` is 4,000, then 16,000, then 64,000); before each next round it counts the page's matches up to that round's length and one more (`n`+1 rows). A page that sorts reads its `M` matches twice more, once to count them and once to sort them: from the cursor where the order's column lets the filters' index seek it (id; time added or size when the filters bound it), otherwise from the index's start, so a match before the cursor is read again each time. A page that sorts after its first round reads at most `P` + 8,000 + 2`M` rows, `P` being the probe's, which reads the filters' index until it has 2,001 matches (none for a page whose filter index holds the order); each further round adds 3`n`+1. Every read of a search first reads all its matches from `jobs_fts`, so a search sorts them after its first round: it reads `P` + 8,000 rows and then the jobs it sorts (FEATURES F-3.4). A list (`job.list`) reads its page through the same walk one job past its limit, to learn whether more follow, and its cursor holds the key the store sorted its last job at; a page of ids alone (`fields: "ids"`) runs the same rounds, reading `id` and the order's column rather than the job rows and their checksums. A list with `ids` never walks and runs no probe: it reads the named rows by their primary key, in key order when listed by id and otherwise sorted in the order asked, so it reads about as many rows as it names |
| `jobs_fts`      | Contentless FTS5 index of each job's search words (FEATURES F-3.4), space-separated, so the `ascii` tokenizer splits only where the engine did; triggers write it through the SQL function `bw_search_words`, which the store registers on its connection. A change to that rule ships a migration that indexes every job again. A `job.list` with `ids` reads the named rows by id and tests each query word against `bw_search_words` of the row, the words the index holds, as FTS5 merges a prefix term's whole doclist even for one rowid. A contentless index (`contentless_delete`) only marks a deleted row, and keeps its words until its segments merge, which FTS5's `secure-delete` option, on from schema v31 (SQLite 3.44 or later), does not change; so a commit that deletes a private download's row also merges the index into one segment (`optimize`), about 50 ms for a synthetic index of 100,000 rows (SQLite 3.54.1, macOS), and the backup's scrub does too |
| `resources`     | Resource metadata and validators                      |
| `sources`       | Sources and health stats                              |
| `segment_maps`  | Roaring bitmap per resource                           |
| `checksums`     | Expected and computed digests, per job and in order, with the resource each covers (`NULL`: the job's only one) and its scope (the whole file, or the byte range of a failed content digest); written only when they change, never by a checkpoint |
| `request_ctx`   | Encrypted request contexts                            |
| `removal_work`  | File work a removal owes a job it took off the list (§9.2) from schema v23: the job's id, `trash`, `discard`, or `torrent`, the target path (a torrent's: the job's folder), and `attempts`, the starts whose disk refused it. Written with the job's deletion, deleted once the work ends; the next start finishes what a crash or a stop left, reading rows by `attempts`, then id, and keeps a row the disk refuses for the start after, one attempt more |
| `removal_work_files` | A torrent removal's file work, one row a file (§9.2, A-113, schema v28): the job's id, the file's ordinal, its path as the system's own bytes tagged by their encoding, its `action` (`trash` or `delete`), its state (`pending`, `trashed`, `deleted`), and `trash_ref`, what the Trash named it. Written `pending` with its `removal_work` row, each set in a transaction of its own as its work returns, and deleted with that row |
| `job_responses` | The last probe's redacted response (§5), one row per job, read only by `job.get` with `include: request`; deleted with its job |
| `torrents`      | A torrent job's torrent (schema v24): the `.torrent` file's bytes, or the info dictionary peers sent for a magnet link (none until then), the magnet link the job was added with, whose trackers, peers, and `so` the job keeps while its input holds the hashes alone (FEATURES F-2.10), and where each file was placed below the job's folder, so a later change to how names are cleaned never moves a resumed torrent's files; written at the add and when metadata arrives, never by a checkpoint; one priority byte per file (`skip`, `low`, `normal`, `high`), set by the torrent's first write and afterwards rewritten alone when the selection changes, so a later torrent write never undoes a selection; deleted with its job |
| `torrent_progress` | What a torrent job has done: the verified pieces as a BEP 3 bitfield with their count, each recorded only from the swarm port's `durable { pieces }` event, which follows a flush of its bytes to disk, the payload bytes sent and received over its life, which never go down, and the time it has seeded; written at checkpoints; deleted with its job. A torrent job's own options (`seedRatio`, `seedTime`, `uploadLimit`, `sequential`) and where it is with seeding (`seeding`) are in its options JSON, so the `jobs` table has no column for them |
| `torrent_hashes` | The info hashes each torrent job's input names, `v1:` or `v2:` and the hash in hex (schema v27), written by the store whenever a job's input is, so an add finds the jobs that share a hash with its torrents through the index (`StatePort::jobs_sharing_hashes`) instead of reading every job; deleted with its job |
| `host_profiles` | Learned per-host connection/speed data                |
| `plugins`       | Installed plugins (PLUGINS §8) from schema v20: the manifest and `.bwx` package as installed, its digest, whether its signature was verified, why it is disabled (`user`, `faults`, `failed`; none while enabled), granted capabilities, settings (JSON), and, from schema v21, `kv_bytes`, the running total of its `plugin_kv` rows. Listing plugins never reads the package column. Schema v1's placeholder, which no engine wrote, is replaced |
| `plugin_kv`     | Per-plugin key-value store (PLUGINS §3.2, §6 `kv`): bytes per key, with an optional expiry; deleted with its plugin. An expired key reads as absent and counts for nothing; a write drops the plugin's expired keys and checks its quota (key bytes, value bytes and 64 bytes per row of its live keys) against `plugins.kv_bytes`, which it keeps, in one transaction, and a refused write still drops them, so instances writing at once cannot overrun it and no write reads the plugin's other rows; expired keys are found through `plugin_kv_by_expiry` |
| `tokens`        | Remote access tokens (SHA-256 hashes, scope, label)   |
| `settings`      | Key/value settings with schema version; also the engine's own marks (`queues.default`, `contexts.key_id`, `contexts.key_pending`, `history.started`, `history.seen`, `history.highest`, `history.pending`, `history.read`, `history.ageing`, `history.completions`, `capture.connected`, `capture.recent`, `credentials.scrub_owed`), which the store lists as `ENGINE_MARKS`; `credentials.scrub_owed` is written in the transaction of every commit that erases a sealed request context, a link login's move included, and cleared only by the engine's scrub, in a commit of its own, once the store's files and its backups are scrubbed (§7.3, §8.1), so it needs no migration; a test that drives a first start, a download with a request context, a browser connection and a stop fails when the engine writes a key that is neither a setting nor listed there, and another when a listed key is a setting; `capture.connected` holds a JSON map from each browser whose extension has connected to this engine (`chrome`, `edge`, `brave`, `vivaldi`, `opera`, `chromium`, `firefox`, or `other` for any it does not name) to `{ lastAt, extensionId }`: the wall time of its last connection, and the extension id the browser gave (a Chromium extension's 32 letters `a` to `p`, or a Firefox add-on's id as Firefox takes one: a GUID in braces, or `name@domain` of letters, digits, `-`, `.`, and `_`, at most 80 characters; any other is refused and not quoted back); it keeps at most 16 entries, dropping the one with the oldest `lastAt`, for the welcome flow's browser step (FEATURES F-5.1), and one the store cannot read counts as none, which the engine log reports at each read, until the next connection rewrites it; `capture.recent` holds a JSON list of the ids of the jobs a `capture`-scope call added, newest first, at most 50, written in the add's own commit, and one the store cannot read counts as none, which the engine log reports at each read, until the next capture rewrites it; `capture.listRecent` leaves out a job since removed; schema v26 gives a data folder that already holds a job, a setting row whose key is none of the marks the engine writes whatever the person does (`queues.default`, `history.seen`, `history.highest`, `history.pending`, `history.read`, `history.ageing`, `history.completions`; so `history.started`, `contexts.key_id` and `capture.connected`, which mark a download once added, a request context sealed for one and a browser's extension connected, count as use), a queue other than the default one `queues.default` names, or an installed plugin `welcome.version` 1, so no one who used Bitwire before sees the welcome flow, and a new data folder keeps the key absent; that list of marks is frozen with the migration (`ENGINE_MARKS_AT_V26`), and a later mark grows `ENGINE_MARKS` only; a start that cannot read `history.read` counts as one behind the last reading (FEATURES F-3.4); a start that cannot read `history.highest` rebuilds it from the latest of `history.seen`, the time `history.ageing` holds, and the latest `ageing_at` of a complete job, writes it back, and reports it in the engine log, so the floor is never lowered past what the store still shows was believed |
| `events`        | Bounded audit log (ring, default 10k rows)            |

**Job log.** Every entry in `events` today belongs to a job and makes up
its log (FEATURES F-5.1, Log): a typed entry with the wall time from
`ClockPort`, ordered by `seq`, which only grows and is never reused. An
entry of a job references it (`job_id`, `ON DELETE CASCADE`), so
`job.remove` and `job.forget` take the job's log along, and Undo puts it
back with its `seq`; `job_id` may be empty, for an entry that belongs to no
job, though none is written yet. `job.forget` also removes lines naming
the job's id, input, or name from `<data_dir>/logs/nmhost.log`; a failed
check is dropped and the forget still succeeds.

- **Bounds.** The ring's default size, and today its only one, is 10,000
  rows in all; each job keeps its newest 500. No setting changes either
  yet. An entry appended or put back past either bound drops the oldest
  rows, the job's first, then the ring's. Triggers keep the row counts in
  `event_counts`, so neither bound scans the table, and opening the store
  counts them again from `events`, so a count that drifted never drops
  rows the bounds keep.
- **Repeated failures.** Consecutive `connection_failed` entries of one
  job with the same `error` become one entry: `count` failures, the first
  at `firstAt`, the last at the entry's `at`, with the newest `message`.
  The merged entry replaces the job's newest and takes a new `seq`, so a
  flaky link fills one entry, not the job's 500.
- **Earlier entries.** Every log starts with `added`; the migration that
  made the log gave the newest 10,000 existing jobs one at their creation
  time. A log whose oldest entry is another kind, or that is empty, lost
  earlier entries (`hasEarlier`).
- **Durability.** A state change is logged in the transaction that stores
  it, at the time the change stamps on the job. A connection's failure,
  which does not change the state, waits in memory for the job's next
  checkpoint, so a transfer never waits on the log; a change to the job
  stores the waiting entries first, in its own transaction, so they are
  never logged after the change that followed them. A failed checkpoint
  keeps those entries for the next one, and a crash loses them along with
  the progress since the last. Stopping the engine leaves running jobs in
  their state and logs `stopped` for each; at the next start the engine
  queues them again, and logs `interrupted` for a job whose newest entry
  is not `stopped`, which only a crash leaves.
- **Redaction.** A URL is logged as its scheme, host, and port alone,
  never its path, query, fragment, or credentials. A failure's message is
  the reason alone and names no file-system path: a failure on disk is
  `error: storage` with `storage { kind, file? }`, the storage error kind
  and the file's name without its folder. A plugin's log line is also
  shown by the one rule for text someone else chose (`bw_core::text::shown`,
  PLUGINS §7.5: Cc, Cf, Zl and Zp left out, ends trimmed), so it cannot
  start a forged line or reorder one. Redacting a plugin's log
  lines the same way is best effort and not a security boundary: a
  plugin can write a secret it holds in any form, so a plugin's log is
  shown only to someone who may read that plugin's data (PLUGINS §3.2).
- **Stored shape.** `data` holds the entry's kind and fields as JSON in
  the shape `job.get` sends, so that shape is a stored format: a kind or
  field is never renamed or removed and keeps its meaning, a field added
  later is optional, and a client shows a kind it does not know as an
  unknown event and never fails on it.

| Kind | Level | When | Fields |
| --- | --- | --- | --- |
| `added` | info | `job.add` | — |
| `started` | info | The job got a queue slot | — |
| `redirected` | info | The probe was redirected | `to` |
| `downloading` | info | The probe succeeded | `totalBytes?`, `hasRanges` |
| `connection_failed` | warning | Connections failed while others ran | `error`, `message`, `count`, `firstAt` |
| `retrying` | warning | The attempt failed and waits for the next | `error`, `message`, `retryAt` |
| `offline` | warning | The network went down | — |
| `host_busy` | warning | The host's `Retry-After` holds the probe back | `retryAt` |
| `paused` | info; warning unless `user`, `all`, `queue` | Paused | `reason` |
| `resumed` | info | Resumed | — |
| `verifying` | info | Every byte is on disk and the job has checksums | — |
| `verified` | info | The file matched | `algorithms` |
| `checksum_mismatch` | warning | The first mismatch; the download starts over | `algorithm` |
| `completed` | info | Complete | — |
| `failed` | error | Failed | `error` (a job error kind), `message?`, `storage?`, `detail?` (`credentials_unavailable`, `credentials_unreadable`, as on the job) |
| `stopped` | info | The engine stopped cleanly while the job ran; the next start queues it again | — |
| `interrupted` | warning | The engine started after a run that ended without stopping the job, as in a crash; the job is queued again | — |
| `retried` | info | `job.retry` | — |
| `link_updated` | info | `job.refreshSource` | — |

### 8.2 Platform directories

| Platform | Data / config                                      | Default downloads   | Local RPC endpoint |
| -------- | -------------------------------------------------- | ------------------- | ------------------ |
| macOS    | `~/Library/Application Support/Bitwire`            | `~/Downloads`       | `<data_dir>/rpc.sock` |
| Windows  | `%APPDATA%\Bitwire` (config), `%LOCALAPPDATA%\Bitwire` (data) | Known Folder `Downloads` | `\\.\pipe\bitwire-<hash of data_dir>` |
| Linux, FreeBSD | `$XDG_CONFIG_HOME/bitwire`, `$XDG_DATA_HOME/bitwire` | XDG `DOWNLOAD` dir | `$XDG_RUNTIME_DIR/bitwire/rpc-<hash of data_dir>.sock`, else `<data_dir>/rpc.sock` |

Portable mode (F-7.2, Windows and Linux, not built) will make every folder
above `<binary dir>/data`, with the endpoint following that folder by the
rule above. Until its file vault is built (§12.3), a `portable.flag` beside
the program is not read and changes nothing: data in the program's folder
with secrets in the OS keychain would leave a key behind on every host.

`bitwired`, the desktop app, and the CLI find the folders the same way
(`bw_core::location`), first match wins: a `--data-dir` flag (`bitwired`
and the CLI; an explicit override that puts data and config in that
folder), `BITWIRE_DATA_DIR` (data and config both in it), then the
platform's per-user folders above. A relative
`--data-dir` or `BITWIRE_DATA_DIR` is read against the working folder of
the program that reads it. A client starts the engine with both folders
as flags and makes no folder: the engine makes the data folder (§9.1). The
engine's working folder is one that is always there and never the client's,
the root folder on Unix and the user's temporary folder on Windows, so a
detached engine never holds the folder the client was run from, such as one
on a removable drive. The engine inherits
only its three standard streams, null input and output and a stderr pipe
the client reads, so a pipe given to the client, such as a shell's or a
fourth one from Node, ends when the client does. On Windows the client
starts it with `CreateProcessW` and a handle list
(`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`) naming those three handles, the
arguments quoted as the C runtime reads them back, and a bare program
name looked up on `PATH` only, never in the working folder. On Unix,
between fork and exec, the engine's process marks every descriptor above
2 close-on-exec, with async-signal-safe calls only: on Linux (5.11 and
later) and FreeBSD (13.1 and later) one
`close_range(3, ~0, CLOSE_RANGE_CLOEXEC)`; where that is refused, Linux
marks the descriptors `/proc/self/fd` listed before the fork, and
FreeBSD, whose `/dev/fd` lists only 0 to 2 without fdescfs, every number
below the descriptor limit; macOS and other systems mark those `/dev/fd`
lists. Where no listing can be read, every number below the limit (at
most 2^20) is marked, so the start never fails for it. Descriptors are
marked rather than closed, as std reports a failed exec through one. A running
engine records the endpoint it listens on in `<data_dir>/rpc.endpoint`
(`socket <path>` or `pipe <name>`, owner-only), and a client connects there
before trying the endpoint it would compute, so a client whose environment
is not the engine's (an ssh session without `XDG_RUNTIME_DIR`, say) still
finds the engine. A record left by an engine that has stopped is refused by
the system on connect, as a missing socket is; the client then tries the
endpoint it would compute, and the next engine replaces the record. A
client waiting for an engine it started reads the record again at each
try, as that engine may listen where the old record did not say.

`config.toml` lives in the config folder. `bitwired --config-dir <path>` sets
it; with `--data-dir` alone it is `<data_dir>/config.toml`, so tests and
headless installs stay in one folder; with neither flag it is the platform's
config folder. The desktop app passes both flags, with the config folder above
(`BITWIRE_DATA_DIR` moves both into the data folder). An engine that finds a
`config.toml` in the data folder it does not read says so on stderr and leaves
the file where it is.

## 9. API layer

### 9.1 Transport

| Transport                              | Use                         | Auth                                   |
| -------------------------------------- | --------------------------- | -------------------------------------- |
| Unix domain socket (`0600`)            | macOS/Linux local clients   | Peer UID check + session token         |
| Named pipe (owner-only DACL)           | Windows local clients       | Client SID check + session token       |
| WebSocket over TLS (opt-in, v0.4)      | Remote clients, web UI      | Bearer token (scoped), optional mTLS   |

The engine writes two tokens on every start, before it listens, each 32
random bytes in hex, owner-only, and replaced by the next start, so a token
from an earlier start is refused: the session token, `<data_dir>/rpc.token`,
which allows every scope, and the capture token, `<data_dir>/rpc.capture.token`,
a different secret that allows `capture` alone. `api.hello` compares the token
it is given with both, in full each time, and refuses any other token with the
same `unauthorized` "invalid token". Scopes are not ordered: each token
carries the set of scopes it may be granted and a default for a hello that
asks for none. The session token may be granted `admin`, `read` or
`capture`, by default `admin`; the capture token `capture` alone. A hello
asking for a scope outside its token's set is refused `forbidden`. Local
clients read `rpc.token` and have `admin` scope, except `bitwire-nmhost`,
which reads only `rpc.capture.token`, with the check every client makes of
the files the engine left (below), asks for `capture`, and reads the file
again before each new connection, as a restarted engine has a new token. The
host does ask for it: it connects with the `capture` scope, calls
`capture.connect { browser, extensionId }` once per connection, and keeps the
connection open while the browser's port is open.

Each start replaces whatever is at `rpc.token`, `rpc.capture.token` and
`rpc.endpoint`: it unlinks the name, a link or a FIFO itself and never what a
link points to, and then makes a new owner-only file. On stop, after it stops
accepting and before it releases `engine.lock`, the engine removes all three by
name in the same way. A file it can't remove is logged as `client_file_left
<name>` and doesn't fail the stop. Only the engine removes these files. A shell
whose read of one is refused treats it as a leftover only once no process holds
`engine.lock`; then Restart engine (or an automatic restart) starts the engine,
whose start replaces it. While the lock is held, the refusal stands (#565).

The data folder, `rpc.token`, `rpc.capture.token` and `rpc.endpoint` are set
owner-only at creation, repaired at start, never loosened (`bw-private`). On
Unix the folder is made
with mode `0700` and each file with `0600`, given to the call that makes it, so
the umask can only take bits away; the folder is then set to `0700` exactly,
whatever the umask took, and read back. On Windows each is made with a security
descriptor, given to `CreateDirectoryW` or `CreateFileW`, whose owner is the
user (`O:<user SID>`), so an elevated run, whose objects may otherwise be
owned by the Administrators group, still makes them the user's; and whose
access list is protected: the user and SYSTEM have full access, and nothing is
inherited from the folder above; files and folders later made in the data
folder inherit those two entries. Paths given to those calls are made
absolute, their separators, `.` and `..` resolved, then prefixed `\\?\` (a
drive) or `\\?\UNC\` (a share), so a data folder deeper than 260 characters is
made the same way. Each file is made anew at every engine start, an earlier
one removed first, never opened in place. On Unix a folder missing above the
data folder is made `0755`, whatever the umask (so under a umask of `077` too,
where clients before made it `0700`), and read back, so a umask of `002` does
not leave it open to the group; one that reads back open is refused as on a
drive that keeps nothing (82). On Windows it gets the system's defaults. Only
the engine makes the data folder and the folders missing above it, and only
after the folders already above have passed the check below: the CLI and the
desktop app make neither, not even to start the engine, and the app keeps its
own files in the data folder only once it is there. `bitwired` installs its
panic hook only once the engine has checked the folder, over its resolved path;
no report is lost by that, as `telemetry.crash_reports` is only read by a
started engine.

No process writes in the data folder before it has checked the folder itself
(A-160, #489). A client process (the CLI, the shell, and each one's panic
hook) runs the walk below with nothing made or repaired
(`bw_private::CheckedFolder`): a missing folder is left to the engine, and so
is one others may only read, which the engine's next start repairs; any other
refusal leaves the folder untouched. A client reads a folder others may only
read, but makes, changes or removes nothing in it: it writes only in a folder
the engine's start keeps as it is, by the same rule `bitwired` runs
(`bw_private::accept`, #553), and never repairs one. A crash in a folder not
yet accepted waits in memory as before the check passes; it is written nowhere
else, as `bw_crash` writes to one root, the data folder. The CLI's and the shell's hooks are
installed at once and check as they are, and again once the engine is reached;
until a check passes, a report waits in memory, under the run's cap (§12.2),
and a clean exit drops it. The shell's unseen-failures file and its kept update
are written only once the shell's check passes, checked again at each write
until it does. The kept update is read and removed the same way, at the start
and at each check for updates: in a folder that fails the check nothing is
read or removed; else its two files are read only when each is the user's own
regular file (a link, a pipe or a device is refused without waiting on it),
removed with `unlinkat`, and `updates` itself with `unlinkat(AT_REMOVEDIR)`,
never a removal by path. `config.toml` is set aside, and given its name back,
with `renameat` through the checked handle when the config folder is the data
folder (macOS, and any `--data-dir`); a config folder of its own is not the
data folder, and is renamed in by its path. Every write after the check goes
through a handle on the folder:
on Unix the folder is opened `O_DIRECTORY | O_NOFOLLOW`, a file is made
`O_CREAT | O_EXCL | O_NOFOLLOW` and owner-only, or opened `O_NOFOLLOW` and used
only when it is the user's own regular file; a name is given with `renameat`;
and `unlinkat` removes only what `lstat` shows to be the user's own regular
file. A folder in it, such as `crashes`, is made `0700` or opened
`O_NOFOLLOW`, and used only when it is the user's and nobody else can write in
it: once made, it is read again with `lstat`, and must be a folder of the
user's, no link swapped in for it, and the folder it is in is checked again,
before anything is written in it (A-160 Q5). On Windows each name is opened relative to the held handle with
`NtCreateFile` (a root directory and `FILE_OPEN_REPARSE_POINT`) and refused
when it is a reparse point or not the user's; the folder's own handle is
held without `FILE_SHARE_DELETE`, so it is not renamed or removed while it
is held. So a
link planted at a name in the data folder is never followed or removed; one at
the name of the
unseen-failures file, or of `config.toml` set aside, is replaced by the file
renamed there, never written through.

At every start the engine checks a data folder that is already there. A path
that ends in a link (or, on Windows, a junction) owned by another user is
refused, whatever it names; one with no owner gets the drive refusal. So is a
path with such a link anywhere above the folder, as its owner could re-point it
(A-160 Q5): there a link must be the user's or root's on Unix, and the user's,
SYSTEM's or the Administrators group's on Windows, as the system's own links
are (`/var` on macOS). Both are refused with exit status 80; a link above the
folder is marked `foreign_link_above`, with its `depth`: how many parts of the
data folder's absolute path, as given and before any link is resolved, lie
between the folder and the link. The client rebuilds the link's path from the
folder it asked for, to name it (P-134). Each folder the engine makes,
above the data folder or the folder itself, is read again with `lstat` once
made: a link swapped in for it, or one not the user's, is refused as another
user's (80) before it is given its mode or anything is made in it, and the
folder above it is checked again (A-160 Q5). Any other
link is resolved once, and the folder it names is the one checked; the engine
uses that resolved path from then on, for the data folder and for the config
folder when that is the data folder (every `--data-dir`, and macOS by default),
so a link re-pointed after the check is not followed; `config.toml` there is
read by that path too. On Unix every folder above it, up to the root, must be
the user's or root's and closed to the group's and others' writes unless it is
sticky (as `/tmp`), so nobody else can rename the data folder or put another
in its place while the engine runs; otherwise the start is refused. The folders
already above it are checked before anything is made, and no client makes one
before the engine, so a refused start makes no folder under one others could
change. A group may write without making the
folder others' only when it is the user's own private group, as a umask of
`002` expects: the folder is the user's, its group is the user's primary
group, that group is named as the user is, it lists no member but the user
(read with `getpwuid_r` and `getgrgid_r`; a lookup that fails counts as
another group), and the folder has no extended access list, which could name
anyone (A-167, amending A-140). On a folder above the data folder that list
is read only when this rule is what lets the folder pass: its group may write
and is the user's private group. A folder whose group may not write needs no
read, as the mask caps every named entry. On Linux the private-group
acceptance also requires that the folder has no `system.posix_acl_access`
entry beyond the base three (`user::`, `group::`, `other::`). A volume that
keeps no lists (`ENOTSUP`) has none; any other failure to read it refuses the
start with 83, others can change, in the engine and in every client alike
(#566). On macOS the rule holds for any entry of its extended list. The
folder's mode is read as the system shows it: on Linux the group bits of a
folder with a POSIX list are its mask, so a named entry that may write shows
as the group's write. An access list above the data folder is read too: on
macOS (`acl_get_file` with `ACL_TYPE_EXTENDED`, as `acl_to_text`
writes it) an allowing entry for anyone but the user or root with any right
to change the folder or what it holds (`write`, `append`, `delete`,
`delete_child`, `writeattr`, `writesecurity`, `chown`, and any right or line
it cannot read) refuses the start with 83, an inherited entry too; entries
that only read, list or search, and denying ones, are left. On the data
folder itself a Linux POSIX access list is read by its base entries: the
group's bits are the owning group's entry, not the mask, so a named entry
never hides behind them. Then the folder itself:

- Another user's: the engine does not start, and changes nothing. On Unix the
  owner is read even from a folder the user may not open. On Windows reading
  the owner needs the same right as reading the access list, so a foreign
  folder the user cannot read gets the repair refusal, with the system's
  reason.
- No owner at all (on Windows, likely FAT32 or exFAT): the drive refusal below.
- The user's, and others could WRITE in it (Unix: others' write bit, or the
  group's unless it is the user's own private group, above, where a list on
  the data folder itself never counts: lists on the data folder are always
  Bitwire's to remove, so the private-group rule decides whether its mode is
  acceptable and never turns a list it carries into a refusal (#594); Windows: no access
  list at all (`NO_ACCESS_CONTROL`), or an allowing entry with any right to
  change it or what it will hold, for anyone but the user, SYSTEM,
  Administrators and the owner and creator-owner entries; rights it cannot read
  count as write): refused, and left as it is, never repaired, as what it holds
  may be theirs. The user is told by the SIDs of the list the engine built, as
  the system renders it, so the built-in Administrator, which it writes as
  `LA`, is the user too.
- The user's, and others could only read it: it is made owner-only, keeping
  its owner and taking nothing from the user: on Unix the group's and others'
  bits are dropped, and its extended access list is removed: on macOS the
  whole extended list, on Linux both its access list
  (`system.posix_acl_access`) and its default list
  (`system.posix_acl_default`), so nothing made in it inherits an entry
  (#586); on Windows the owner-only access list above is set on it
  (`SetNamedSecurityInfoW`, protected). On Unix any repair goes to the
  canonical form: `0700`, with no access list and no default list, so the
  folder does not stay `0770` because of the private-group rule; the lists
  are removed first, then the mode is set, then the folder is checked again,
  and the start is refused only if it still fails (#594). A folder the engine makes has an
  inherited list removed the same way. A level made above keeps any inherited
  entries, but its mask is `r-x`, so they grant no write. The engine's log
  gets one line, with no path. If the folder cannot be read, or the repair
  fails, the engine does not start; a list that cannot be removed, the
  default one as the access one, gets the drive refusal (82), and a volume
  that keeps no lists (`ENOTSUP`) has none to remove.
- Owner-only already, or tighter: left as it is, and nothing is logged.

What is made or repaired is then read back, the mode on Unix and the owner and
access list on Windows, and anything still open to others, or not the user's,
stops the start. A file that reads back so, or cannot be read back, is
removed; a new folder that reads back so is left where it is, empty, and the
next start refuses it again.

A refused data folder ends `bitwired` with a status of its own
(`bw_core::exit`): 80 `data_folder_foreign` (or `foreign_link_above`, a link
anywhere above it), 81 `data_folder_not_private`, 82
`data_folder_unkept`, 83 `others_can_change`, 84 `data_folder_path_not_unicode`
(its path, or a folder on the way to it, is not valid Unicode: refused first,
before anything is made, and it names no path; #450), marked as any refused start. A
`config.toml` others could change ends it with 83 too, its mark adding
`"target": "config"` and `"part": "file"` or `"folder"`, and no path (§12.4).

**What a client trusts (A-167).** The CLI and the app read nothing from the
data folder before it passes the engine's own walk, run by the client as a
checked folder (`bw_private::CheckedFolder::open`, #489): a link of another
user's above it, the folders above it, the link at its end, its owner, and
whether others could change it, refused as the engine refuses them, with the
same status and sentence (a list on the data folder is not counted against it,
there or when its handle is checked again, since the engine's start removes
it; #594); it changes nothing and makes nothing, so a folder
others may only read is read, and the engine started then repairs it, and a
folder not there is read as no engine. Each file the engine left there,
`rpc.token`, `rpc.capture.token` and `rpc.endpoint`, is opened through the checked folder's
handle, never through a link (`O_NOFOLLOW`, and `O_NONBLOCK` so a FIFO cannot
hold the open; on Windows `FILE_FLAG_OPEN_REPARSE_POINT`), and read only when
what was opened is a regular file, the user's, and owner-only (`0600`, or the
owner-only access list; `bw_private::read_private`); else it is refused as
`data_folder_not_private`, its reason naming the file. Before a client writes anything to the endpoint, it asks whose the
program answering there is: on Unix the socket's peer credentials
(`getpeereid`, `SO_PEERCRED`), on Windows the pipe server's process
(`GetNamedPipeServerProcessId`) and its token's user; another user's, or one
whose process this user may not open, is `engine_not_yours`, told by the
client (P-136): the token is not sent, and the CLI ends with 3.

| Kind | Said by | Sentence |
| --- | --- | --- |
| `engine_not_yours` | the app | "Bitwire didn't connect to its engine because the program answering at {address} belongs to another user of this computer, so Bitwire sent it nothing. If another user is running Bitwire, ask them to quit it; otherwise, ask whoever manages this computer." |
| `engine_not_yours` | the CLI | `error: the program answering at {address} belongs to another user of this computer, so bitwire sent it nothing` / `hint: if another user is running Bitwire, ask them to quit it; otherwise, ask whoever manages this computer.` |

**No relative folder (#519).** The engine refuses a data or config folder
that is not an absolute path before it touches anything (78,
`invalid_settings`, "{role} is not an absolute path"), and a download folder
so by its key, `storage.default_dir`, as any relative folder setting;
`bitwired` passes its flags as given, and a client reads a
relative `--data-dir` or `BITWIRE_DATA_DIR` against its own working folder
before it starts the engine. An engine a client starts on Windows works in
the system's Windows folder (`GetSystemWindowsDirectoryW`), never the
temporary folder that `TMP` names; on Unix it works in `/`.

No line `bitwired` writes on a stderr that is no terminal names a path, as a
service manager or a client may keep it as a log: each folder of its own is
named by its role, with the names joined on it ("the data folder",
"`bitwire.db` in the data folder", "`config.toml` in the config folder", "the
endpoint `rpc.endpoint` in the data folder records"). That holds for every
refusal, the old-config notice and the `listening on` line; the marked line's
reason is always so, and a link above the data folder is told by its depth,
never its path (P-134). Only when stderr is a terminal, a person who started
`bitwired` themselves, are paths written in full, `config.toml` by the path it
was read by; a terminal the person records is their own choice. The app and
the CLI name the folders they asked for in the roles' place
(`own_path::in_full`), so their message still names the full path of what it
is about. For a refused data folder they show the Product owner's sentence
(P-83, P-114), naming the data folder they asked for, also when it was a
folder above it that others could change:

| Code | Sentence |
| --- | --- |
| `data_folder_foreign` | "Bitwire can't use its data folder, {path}, because it belongs to another user of this computer." (the folder itself, or the link its path ends in) |
| `foreign_link_above` | "Bitwire can't use its data folder, {path}, because {link}, on the way to it, is a link another user of this computer controls. Choose a folder inside your home folder, or have that link removed." (P-134; exit status 80; {link} rebuilt from {path} by the marked depth) |
| `data_folder_not_private` | "Bitwire didn't start because it couldn't make its data folder, {path}, private to your account: {reason}." |
| `data_folder_unkept` | "Bitwire didn't start because its data folder, {path}, is on a drive that can't keep it private to your account. Choose a folder on another drive." |
| `others_can_change` | "Bitwire didn't start because other people on this computer can change its data folder, {path}. Choose a folder inside your home folder, or have its permissions set so only your account can change it." |
| `data_folder_path_not_unicode` | "Bitwire didn't start because the name of its data folder, or of a folder on the way to it, has characters Bitwire can't read. Rename that folder, or choose another data folder." (P-144; exit status 84; no {path}, as a lossy copy would name a folder that does not exist) |

On macOS, and on Linux without a runtime folder, the socket sits in the data
folder; elsewhere in `$XDG_RUNTIME_DIR/bitwire`. The listener
(`bw-rpc/src/listener.rs`) makes or checks the socket's folder through
`bw-private` before it binds (#310): a new folder is `0700` from the call
that makes it, one of the user's that others could only read is narrowed,
and one of another user's, or one others could write in, is refused. The
socket is bound inside that folder, which nobody else can reach, and set to
`0600` after.

Known limits:

- FAT32 and exFAT keep no access list or mode, which the read-back catches:
  only a `--data-dir` on such a drive meets it, and the engine refuses it.
- A volume that reports owners and modes but does not enforce them (macOS
  "Ignore ownership on this volume", Linux CIFS `noperm`) reads back
  owner-only, and the folder is kept although others can read it. It is not
  detected.
- A repair makes the folder private, not what is in it: a file another user
  only reading it held open stays open to them.
- The folders above the data folder are not checked on Windows. A folder above
  it re-pointed or replaced by its own owner is not caught on either system:
  that needs handle-relative opens, which v0.1 does not take.
- The endpoint, and the downloads folder when it falls back to the data
  folder's `Downloads`, are used by their configured paths.
- A user's own private group is told by its name and members. Another account
  whose primary group it is, and which so belongs to it without being listed,
  is not seen: that needs every account read, which is not done.
- A client's walk and its opens are by path: a folder its own owner replaces
  between the walk and the open is not caught (handle-relative opens, as
  above). On Windows the peer check, the client's file check and the working
  folder have not run (#285).
- The managed policy's location, a fixed system path that names no account
  (`/etc/bitwire/policy.toml`, the managed preferences, the `HKLM` key), is
  still named off a terminal in a policy refusal and in the policy's notices
  ("managed policy {location}: …"); and the engine's warnings, free text, are
  its log's (A-123).
- On Unix a client's check and its handle are two steps: the handle is opened
  by the resolved path the check passed, which nobody else can change while
  the folders above it pass. On Windows names in the checked folder are
  opened relative to the held handle (`NtCreateFile` with a root
  directory), and renames and deletes go through a handle, so a folder
  above it renamed between the check and an open is not caught by a stale
  path (the folders above are not checked there either); the folder's own
  handle is held without `FILE_SHARE_DELETE`, so the checked folder itself
  cannot be renamed or removed while it is held.
- On a volume that keeps no modes, the data folder reads `0755` and the
  engine refuses it (82) once it fails to repair it. A client writes nothing
  there (#553), but an empty `crashes` folder and run lock an older build's
  hook left there are left as they are.
- A data folder an earlier elevated run left owned by the Administrators group
  is refused as another's. Files are opened with `GENERIC_WRITE` alone, which
  some network shares do not honour as expected.
- On Windows nothing here has run (#285). The unverified facts, the same list
  as #308's description:
  - W-1: the owner of objects an elevated admin token makes, and that `O:<user
    SID>` in a creation descriptor is accepted without a privilege.
  - W-2: that a descriptor with no owner reads back as a NULL owner with
    `ERROR_SUCCESS`.
  - W-3: that `SetNamedSecurityInfoW` on the folder reaches what is already in
    it.
  - W-4: what the owner and access list read as on FAT32 and exFAT.
  - W-5: that the security calls take `\\?\` paths and follow a junction to
    the folder it names.
  - W-6: that `CREATE_NEW` fails on a link or reparse point at the final name
    instead of following it.
  - W-7: that the read-back is rendered with exactly `P` or `PAI` and the
    given entries, after `CreateDirectoryW` and after `SetNamedSecurityInfoW`.
  - W-8: that the rendering writes aliases such as `LA` for the built-in
    accounts, alike in the list built and the list read back.
  - That a folder with no access list at all reads back as
    `D:NO_ACCESS_CONTROL`.
  - That a link opened with `FILE_FLAG_OPEN_REPARSE_POINT |
    FILE_FLAG_BACKUP_SEMANTICS` and `READ_CONTROL` gives the link's own owner,
    and that std's `symlink_metadata` reports a junction as a link.
  - That `std::fs::canonicalize` resolves a junction to its target, in `\\?\`
    form.
  - That the engine opens its database and its lock by that `\\?\` path
    (N3-7).
  - The rights an access list is rendered with (two-letter rights or a hex
    mask), on which "others could write" rests; and so that a folder others
    may write in, such as one under `C:\` or `D:\`, is refused with 83.
  - The `SECURITY_ATTRIBUTES` use, taken from the "Creating a DACL" sample.
  - That `GetTokenInformation`'s size probe fails with
    `ERROR_INSUFFICIENT_BUFFER`.
  - That `TokenUser` is the same SID in the elevated and filtered tokens.
  - That `DeleteFileW` uses POSIX delete semantics on recent NTFS.
  - That `GetNamedSecurityInfoW`'s descriptor is freed with `LocalFree`, and
    that `GetSecurityInfo` works on a pipe handle with `SE_KERNEL_OBJECT`.
  - That `D:\` grants Authenticated Users Modify by default.

| Scope     | Allows                                                             |
| --------- | ------------------------------------------------------------------ |
| `capture` | `api.hello`, `engine.status`, `job.add`, `capture.*`              |
| `read`    | All read methods and `events.*`                                    |
| `control` | `read` + job, queue, and limit mutations                           |
| `admin`   | Everything                                                         |

### 9.2 Protocol

JSON-RPC 2.0. Local IPC frames each message with a 4-byte big-endian length
(max 16 MiB); WebSocket carries one message per text frame. The first call on
a connection **MUST** be `api.hello { token, client, versions, scope? }`; the
engine answers with the selected API version (currently `1`), its own version,
the connection's scope, and `methods`, or fails with `version_unsupported`.
`scope` is the scope asked for: the engine grants it if it is in the token's
set (§9.1) and refuses the hello `forbidden` if not; without it, or with
`null`, it grants the token's default. A `scope` that is none of the four is
`invalid_params`. A refused hello opens no session.
The engine closes a connection on which no `api.hello` has succeeded
within 10 s of its accept, on every platform; a refused hello does not
stop that wait.
`methods` is the sorted names of every method the engine serves on this
connection's scope, taken from the router's own table (generated, so it
cannot drift). At most 256 entries.
Every object a method's params hold (`job.add`'s `options` and entries,
the request options, and every other object schema in
`api/bitwire-rpc.json`'s params, which bw-rpc's `openrpc` test checks)
refuses a field the engine does not know (`invalid_params`, `data.path`
naming it where it was given, such as `options.startAt` or
`options.credentials.zz`, and a message that gives the reason only), so a
client can add a field to an object and never have an engine that predates
it act as if it were absent, except api.hello's client, which ignores fields
it does not know, so clients of every version reach negotiation; a method's
top-level params do not refuse one yet. The API version changes only when a field is removed, renamed, or
changes meaning.
`job.add` takes the plugin values PLUGINS §7.5 defines: an entry's
`answers` and `stepOptions`, the call's `options.stepOptions`, each a map
from `plugin:<id>/<name>` to field values, and an entry's facts `mime`,
`suggestedName`, and `size`. The bounds are PLUGINS §7.5's: an entry's
`answers` names at most 1 extension, the one resolver its dialog asked,
and an entry's or the call's `stepOptions` at most 16; an extension's
values hold at most 64 fields; a string, a list item, or a map value's key
or value at most 4,096 characters, counted as Unicode scalar values; a
list or a map value at most 1,000 items; a field id at most 1,024 bytes.
A key that is not an extension id, too many keys, or a value past a
bound, is `invalid_params` with `data.path` at the map, the extension, or
the field (`inputs[0].answers["plugin:<id>/<name>"]["<field id>"]`) and
no `data.field`. The facts are held to `job.probe`'s bounds:
`suggestedName` at most 255 bytes, `mime` at most 1 KiB, and `size` an
unsigned integer; past one is `invalid_params` with `data.path` at it
(`inputs[0].mime`). The values are stored sealed with each job's request
context, the call's with every job of the call, and are never logged,
shown, or sent to a site; a resolver reads only the answers keyed by it.

| Namespace  | Methods                                                                                      | Scope     | Since |
| ---------- | -------------------------------------------------------------------------------------------- | --------- | ----- |
| `api`      | `api.hello`                                                                                  | —         | v0.1  |
| `job`      | `job.get`, `job.list`, `job.probe`, `job.input` (the job's stored link, exactly as it was given; a link longer than the frame limit fails with `too_large` (1105), `data.field` `input` and `data.max` the frame limit in bytes) | `read`    | v0.1  |
| `view`     | `view.open`, `view.window`, `view.update`, `view.select`, `view.close` (the job list a client shows; `selection: { view }` on mutating job methods is scope `control`) | `read`    | v0.1  |
| `job`      | `job.counts` (every sidebar count in one read), `job.checkDuplicates` (which inputs an add treats as duplicates) | `read`    | v0.1  |
| `job`      | `job.previewNames` (what an add would name each row; tells which files exist, as `fs.*` does) | `admin`   | v0.1  |
| `job`      | `job.planSteps` (which plugin steps the rules would give each row of an add)                  | `read`    | v0.2  |
| `job`      | `job.add`, `job.update`, `job.pause`, `job.resume`, `job.retry`, `job.move`, `job.remove`, `job.restore`, `job.refreshSource`, `job.forget` | `control` | v0.1 |
| `job`      | `job.setFiles` (resource selection and priority)                                             | `control` | v0.3  |
| `queue`    | `queue.list`                                                                                 | `read`    | v0.1  |
| `queue`    | `queue.create`, `queue.update`, `queue.remove`, `queue.pause`, `queue.resume`, `queue.move`  | `control` | v0.1  |
| `engine`   | `engine.status`                                                                              | `read`    | v0.1  |
| `engine`   | `engine.setLimits`, `engine.pauseAll`, `engine.resumeAll`                                    | `control` | v0.1  |
| `engine`   | `engine.diagnostics`, `engine.shutdown`                                                      | `admin`   | v0.1  |
| `capture`  | `capture.connect` (records that a browser's extension connected, for the welcome flow's browser step), `capture.listConnected` (every browser whose extension has connected; an entry the engine's own writes would not have made is left out), `capture.listRecent` (jobs added with the `capture` scope; name, progress, state only), `capture.getSettings` (`capture.min_size`, `capture.site_rules`, add-dialog mode), `capture.setSiteRule` | `capture` | v0.1 |
| `settings` | `settings.get` (`read`), `settings.patch`, `settings.reset` (`admin`)                        | —         | v0.1  |
| `proxy`    | `proxy.setPassword { password }` (1 to 1,024 bytes, for the proxy in effect; refused while `proxy.manual.user` is unset, as `invalid_input` with `data.field` `password` and `data.detail` `password_empty` or `password_too_long`, or `data.field` `proxy.manual.user` and `data.detail` `user_not_set`), `proxy.clearPassword {}`; each answers the settings view and sends `settings.changed`, and a store that refuses or does not answer within 10 seconds fails it with `storage` and `data.error.detail` `credentials_unavailable` or `credentials_unreadable`. `proxy.resolveFor { url }` answers which proxy applies to a URL, by the same rule downloads use: `{ "kind": "direct" }`, `{ "kind": "manual", "type", "host", "port", "user"?, "password"? }` (the saved password, when one is set), or `{ "kind": "unusable" }` when a manual proxy has no host or port, or has a user and no saved password | `admin` | v0.1 |
| `history`  | `history.countExpired` (dry run: how many finished downloads a `history.retention` value would remove now, by the selection the pass acts on, and while the wall clock is watched how many once it is believed: `pending { count, remainingSeconds }`; it removes nothing, but first writes to the store the ageing starts a hold owes, as the pass would, and the wall clock reading it acted on as `history.read`; a second call changes nothing else) | `read` | v0.1 |
| `events`   | `events.subscribe`, `events.unsubscribe`                                                     | `read`    | v0.1  |
| `rule`     | `rule.test` (dry run: which rule an add with the given facts would apply)                   | `read`    | v0.2  |
| `job`      | `job.answer` (answers for a job paused with `input_required`)                               | `control` | v0.2  |
| `plugin`   | `plugin.list`, `plugin.ui`, `plugin.logs`, `plugin.options` (option source of a field), `plugin.getSettings` (no secret's text: only whether a secret is saved, no `url` value carries a user name or password, and below `admin` scope a `url` value is its origin alone); params and results in [PLUGINS §7.5](PLUGINS.md#75-client-contract) | `read`    | v0.2  |
| `plugin`   | `plugin.invoke` (context or global action, button, form submit; returns effects)            | `control` | v0.2  |
| `plugin`   | `plugin.run` (run a scheduled task now)                                                      | `admin`   | v0.2  |
| `plugin`   | `plugin.inspect` (read a package for the install review; installs nothing), `plugin.install`, `plugin.uninstall`, `plugin.update`, `plugin.enable`, `plugin.disable`, `plugin.grant`, `plugin.revoke`, `plugin.setSettings` | `admin` | v0.2 |
| `registry` | `registry.search` (`read`), `registry.refresh` (`admin`)                                     | —         | v0.3  |
| `token`    | `token.create`, `token.list`, `token.revoke`                                                 | `admin`   | v0.4  |
| `fs`       | `fs.freeSpace` (free space and volume name for the folder a download would use; `freeBytes` null with `reason` `networkPath`, and no volume, for a folder on another machine, which it never opens) | `admin`   | v0.1  |
| `fs`       | `fs.listDirs` (directory names under a path, for folder autocomplete in remote clients)     | `admin`   | v0.4  |
| `data`     | `data.export`, `data.import`                                                                 | `admin`   | v1.0  |

Conventions:

- Mutating job methods take `ids` or a `filter` (state, queue, category, tag),
  which is how bulk actions and "clear completed" work. A filtered command
  passes over jobs it does not apply to. `category` is a filter like
  `state` and `queue`: alone it picks that category's jobs, and an id that
  names no category, the empty one included, is refused before any job is
  changed, never read as every job. The tag filter comes with tags.
- The commands that take `ids` are `job.pause`, `job.resume`, `job.retry`
  (and Re-download, `isRestart`), `job.move`, `job.remove`, and
  `job.forget`; `job.update` and `job.refreshSource` take one `id`. They
  share one rule (`bw_app::Bulk`): `ids` holds at most 250,000 ids (more,
  or a malformed one, is `invalid_params` with `data.field` `ids`, and
  nothing changes; 250,000 ids are about 7 MB, under the frame limit), and
  each id is decided once: a repeated id counts where it first appears.
  A job that is gone (`gone`: no such job, or removed before its turn),
  whose state the command does not take (`not_allowed`), that left the
  state group `expect` names (`state_changed`), or whose batch the store
  or the engine refused (`failed`, with `refused`: `store`, `disk`, or
  `engine`) is skipped and left as it was; the others change. So a call
  with `ids` never returns `not_found` for a missing job, as one before
  these rules did: a script reads `skipped[]`, where such a job is
  `gone`, and `skippedCount`. FEATURES §5 "Action failed for some of the
  selection" tells the person "N of M". The result says so as
  `skippedCount` and `skipped[]`, the first 1,000 as `{ id, reason }`; a
  `filter` passes over such jobs and lists none. A command never returns
  an error once it has changed a job, and `job.remove` always returns
  `undo` for the jobs it removed that can come back. The ids are taken in
  batches of 1,000, each decided and stored in one transaction under the
  jobs lock, which other changes and the transfers take between batches;
  so a job another call changes before its batch is judged as it is then.
  Each batch reads its jobs in one store read (`StatePort::jobs_by_ids`),
  and a call that changes jobs wakes the scheduler once, at its end. A
  batch the store refuses is `failed` with every id after it, logged once
  for the call with their count and what refused (never a path), or the
  call's error when it is the first. `job.move` is the exception: it
  renumbers every job, so it is one transaction whatever its size, and
  skips only `gone`.
- `job.remove` takes each batch in this order, so nothing irreversible
  happens to a job that stays on the list:
  1. Under the jobs lock, the batch's jobs are marked as being removed.
     From then until the batch is stored or given back, none of them
     starts, resumes, waits out a retry, or is queued again: the
     scheduler, the retry and host timers, and the transfer's own start
     all refuse a marked job. A client command on a marked job is refused
     with `not_allowed` before it changes anything: `job.update`,
     `job.pause`, `job.resume`, `job.retry`, and `job.refreshSource`
     check at their entry, and the bulk ones (`job.pause`, `job.resume`,
     `job.retry` on many, `engine.pauseAll`, `engine.resumeAll`,
     `queue.pause`, `queue.resume`) skip it as `not_allowed`.
     `job.move` only renumbers and moves it regardless. A marked job's
     own transfer runs on until the batch stops it, and its task, where
     it would start the job again (a retry or wait ending, an attempt
     beginning), waits for the unmark instead and then goes on: a mark
     refuses starts and changes nothing, and nothing that meets it ends
     the task, so a job the batch gives back goes on exactly as it was.
     `engine.pauseAll` counts a marked job in `skippedCount`, and pauses
     it as the batch gives it back. A job begins placing its file (the
     move of its part into place and its last steps, through `complete`)
     only under the jobs lock and only while unmarked, and the batch waits
     for a job of its own that began first, so the batch judges each job
     before its file exists or once it is complete, never between. A mark
     belongs to the batch that made it, and only that batch unmarks it: a job another
     call's batch has marked is skipped as `state_changed`, and that batch
     alone decides it. A call names each job once; repeats are dropped.
  2. Under the jobs lock, each job still there is read again and the
     rows of those in the group `expect` names are deleted in one
     transaction, with their records added to the call's Undo first,
     which keeps their names reserved from that commit on. A job checked
     here is judged by its group, not its exact state: one that paused or
     failed meanwhile is still unfinished. A job gone, or in the other
     group, is skipped and never touched, so it goes on exactly as it was.
  3. Each job the commit took off the list is stopped, and the batch
     waits until its transfer has let go of its part, so it writes no more
     to the disk. Only a stop's bound (below) ends that wait sooner; the
     batch then begins no work on the job's data, so nothing touches a
     part a transfer still holds.
  4. Only then, and only for those jobs, are
     files moved to the Trash and parts deleted. A job whose file or part
     the disk will not let go is still removed: its data stays where it
     was, the result lists it in `dataKept` (`{ id, storage }`, the first
     1,000, with `dataKeptCount`), and Undo brings it back. A part
     already gone is not kept data: the job is removed for good.
  A batch whose commit the store refuses moves no file and deletes no
  part; when it is the first, the call fails with the store's error. A
  batch, once begun, runs to its end even when the call is dropped, and
  `engine.stop` waits for it and begins no other, so a stop finds each
  batch's commit made or not begun (§2). Every other wait of a batch ends
  2 s on the engine's clock after the stop is asked, well within the 5 s
  a client gives the engine to exit: the wait for a job of the batch that
  is placing its file, which is then skipped (`failed`, refused by the
  engine) for the stop to wait for; the wait for each job's transfer,
  which the stop then waits for itself; and the file work. Past the
  bound a batch begins no move to the Trash and no deletion of a part:
  a job whose data needed one is reported in `dataKept`, its data where
  it was, and Undo holds it while the engine runs. A move or deletion
  already under way is no longer awaited and may still finish, so the
  result counts its job in neither `trashedCount` nor `dataKept`, and
  Undo no longer holds it. A job whose data needs nothing (kept, or no
  part) is never in `dataKept`. The Undo is
  made before the first batch and holds each batch's jobs as it commits;
  each batch uses it until the batch ends, so a call dropped before a
  batch commits still keeps an Undo for what that batch removes, and an
  empty removal is forgotten only once no batch of it runs; its 60 s
  window starts when the call ends. The scheduler passes over a marked job that waits
  for a slot, so the slot goes to the next job, and each batch wakes the
  scheduler once as it unmarks its jobs, however it ended. So 100,000 jobs take 100 commits. `job.forget`
  overwrites what the store kept once per call. `engine.pauseAll` and
  `engine.resumeAll` use the same batches.
- `job.remove` takes `expect`, `finished` (complete) or `unfinished` (any
  other state): the group the person confirmed every job in. A job in the
  other group by its turn, such as one that finished while the dialog was
  open, stays (`state_changed`), so `deleteData` never trashes a file
  nobody was asked about; without `expect` each job is removed as it is
  then. A client that removes finished and unfinished jobs with different
  choices sends one call for each, each with its `expect`.
- A bulk result lists the first entries of each kind by the listing rule
  (below), with a count of them all beside each list, and the ids of the
  first 100,000 jobs it changed (`MAX_LISTED_IDS`), in order: `jobs`, the
  views of the first changed jobs, `changedCount`, how many changed, and
  `ids`; `skipped` lists the first 1,000 jobs it skipped, with
  `skippedCount`.
  `job.remove` and `job.forget` answer with `removedCount` and `ids` for
  the jobs they took off the list, and `job.remove` also says
  `trashedCount`, the files that went to the Trash; `job.restore` answers
  with `jobs`, `restoredCount`, and `ids` for the jobs that came back, and
  lists the first `filesNotRestored` with `filesNotRestoredCount`.
  The events carry every change (`job.state`, `job.updated`,
  `job.removed`, `job.added`), so a client that changed more than 1,000
  jobs learns each from them, or from `events.resync` and `job.list`
  when its buffer fills (§9.4). So a result's size grows with the jobs
  only up to 1,000 views and 100,000 ids: 1,000 job views came to 343 KB
  in the 100,000-job test, and 100,000 ids, about 29 bytes each, to
  under 3 MiB.
- `engine.setLimits { download? }` sets `limits.download` in bytes per
  second, `null` for unlimited, as `settings.patch` would; an absent field
  leaves its limit as it is. It answers the limits in effect, absent being
  unlimited; it lets a `control` client change the limit. A value
  outside 1,000 to 100,000,000,000, or one a variable, a flag, or the managed policy fixes, is
  `invalid_input`. A queue's limit is `downloadLimit` in `queue.create`,
  `queue.update` (`null` removes it), and the queue view; absent is
  unlimited in what the engine answers. Clients read the
  engine's limit from `settings.get` and see it change in
  `engine.limits` and `settings.changed`, and a queue's in
  `queue.changed`.
- A setting without a default (`KEYS_WITHOUT_DEFAULT`: `limits.download`,
  `proxy.manual.host`, `proxy.manual.port`, `proxy.manual.user`) is absent
  from `settings.get` and `settings.changed` while it has no value, never
  `null`; `settings.patch` unsets one with `null`.
- `proxy.manual.passwordSaved` is read only: whether the credential store
  holds a password for the manual proxy in effect, never the password
  itself. It is read from the engine's stored mark, never from the store,
  and changes with `proxy.setPassword`, `proxy.clearPassword`, and any
  change of `proxy.manual.type`, `.host`, `.port` or `.user` once one is
  saved, false in that change's own `settings.changed`.
- `proxy.passwordRemoved` is read only: why the engine deleted the last
  saved password, `write` (a `settings.patch` or `settings.reset`) or
  `fixedLayer` (a policy, a variable or a flag, at a start or not), sent
  once the delete succeeds, and absent from the start, after a new
  password is saved, and once `proxy.manual.user` is empty (P-124).
- `settings.patch` refuses either read-only key as `invalid_input` with
  `data.path` the key and `data.detail` `read_only`; `settings.reset`
  refuses either as not a setting.
- `settings.get` reports the managed policy when the machine has one, as
  `policy { origin, ignoredKeys[] }`: where it was read from, and each
  entry of any layer the engine left out, as `{ key, layer, reason }` with
  `reason` `no_such_setting` (a policy key this version has no setting
  for) or `conflicts_with_policy` ([§12.4](#124-configuration)). `policy` is
  absent on a machine with none.
- `settings.get` and `settings.changed` carry the engine's typed start
  warnings in `startWarnings[]`, each once, absent when there are none:
  what the start left out of the settings, for the client to word
  ([§12.4](#124-configuration)). The kinds are
  `{ kind: "settings_pair_refused", keys[] }`: stored values of keys
  checked together that disagreed as a whole, `keys` naming exactly the
  stored keys left out and none of which is in effect, and, when only one
  key was left out, `other: { key, value, source }`: the rule's other key
  as it is in effect, with its value and where it comes from;
  `{ kind: "builtin_category_set_aside", names[] }`: the names of the
  person's categories that are also the names of built-in categories, whose
  built-ins are set aside; and `{ kind: "config_not_private", path, reason? }`:
  `config.toml`, read though others may read it, as it could not be made
  private. The first two are withdrawn once a change ends them.
- `job.add` takes `inputs[]`, shared `options`, and `onDuplicate`
  (`error` default, `add`, `skip`, `replace`). An input is a string, or
  `{ input, name?, checksum?, options?, key? }` for the options only its own job
  takes, and, from v0.2, the plugin values of its row: `answers`
  `{ "plugin:<id>/<name>": values }` for the resolver `job.probe` named for
  its input and `stepOptions` (same shape) for its plugin post-processors
  of `resource` and `job` scope, with `mime`, `suggestedName`, and `size`
  as the client's probe found them: the advice its rules are judged on
  (FEATURES F-3.6 "Facts at the add"), with its link, name, category, the
  call's queue, and the connection's source; the shared `options.stepOptions` holds the
  values of `batch` steps, once for the call, which is one batch (FEATURES
  F-1.5). They are checked, dropped, and refused as [PLUGINS §7.5](PLUGINS.md#75-client-contract)
  "The add dialog" says. The shared `options.conflict` (`rename`, `overwrite`, `skip`,
  `fail`) is used instead of `storage.conflict` ([§7.5](#75-disk-io)). A
  checksum is `algorithm:hex`, or bare hex named by its length (32 digits
  MD5, 40 SHA-1, 64 SHA-256, 128 SHA-512); anything else is `invalid_input`
  and adds no jobs. `job.update` takes the same `checksum`, or `null` to
  remove it; it replaces only the one the user gave. A job reports
  `checksums[]`, each with `status` `unverified`, `verified`, `mismatch`, or
  `unsupported` (no verifier computes it, so it is not enforced), and
  `job.progress` reports `verifiedBytes` while the job is `verifying`.
  `job.remove` takes
  `deleteData`: `true` trashes finished files and deletes partial data, `false`
  keeps both, and by default only partial data is deleted.
- `job.add`'s shared `options.start` says how every job of the call
  begins: `queued` (the default) or `paused`. A paused add stores its jobs
  `paused` (reason `user`) in the same write that adds them, logging
  `added` then `paused`, so its view, its `job.added`, and the job are
  paused from the first, and no job of it starts however soon its queue
  has a slot; it is resumed as any paused job. The add dialog's **Add
  paused** sends it, never a `job.pause` after the add (FEATURES "Add
  dialog").
  **Start at…** (v0.2) is a third value of the same option,
  `{ "at": <Unix seconds> }`, set through the same place in the add, so a
  job of it never runs before its time either.
- `job.add`'s shared `options` also take the request options (F-2.6):
  `headers` (`[{ name, value }]`, in order, a name may repeat), `cookies`
  (the `Cookie` header's value), `userAgent` (replaces Bitwire's),
  `referrer`, and `credentials`: `{ scheme: "password", userName,
  password, allowUnencrypted? }` or `{ scheme: "bearer", token,
  allowUnencrypted? }`. A user name is text in any script without a
  control character or a colon (Basic sends it in UTF-8, Digest as
  `username*`), a password holds no control character, a token is
  `token68`, each at most 8 KiB and counted in the 64 KiB; credentials
  for an `http` input need `allowUnencrypted: true`. A URL input's own
  user name and password become its credentials unless it is given some,
  and leave the URL; ones that break these rules are refused at the
  input's own path (`inputs[0]`, `inputs[1].input`, `input` for
  `job.probe`). A header name is an RFC 9110 token and is none of `Host`,
  `Range`, `If-Range`, `Accept-Encoding`, `Want-Repr-Digest`,
  `Content-Length`, `Transfer-Encoding`, `Connection`, `Keep-Alive`, `TE`,
  `Trailer`, `Upgrade`, `Proxy-Authorization`, `Proxy-Connection`, which
  Bitwire or the connection sets, nor `Cookie`, `User-Agent`, `Referer`,
  which have their own options, nor `If-None-Match`, `If-Modified-Since`,
  `If-Match`, `If-Unmodified-Since`, `Expect`, with which a server could
  answer `304`, `412`, or `417` instead of the file. Values hold only printable ASCII and tabs;
  `cookies` and `userAgent` are not blank. `referrer` is an `http` or
  `https` URL without a user name or password; its fragment is dropped.
  A header value, `cookies`, `userAgent`, and `referrer` each hold at most
  8 KiB, all of them with the header names at most 64 KiB, and at most 64
  headers are given, so a sealed row and every request stay small.
  Call-level secret options (`cookies`, `headers`, `credentials`) are allowed only when
  every input that takes them, each whose entry does not replace that
  option with its own, shares one origin (scheme, host, and port; an
  input that is not a URL is an origin of its own), so no site gets
  another's sign-in; an entry's own secrets go only to its own input's
  origin. `userAgent` and `referrer` are not secrets and apply to any
  inputs. Mixed origins are `invalid_input` with `data.field` `cookies`,
  else `headers`, else `credentials`.
  Anything else is `invalid_input` with `data.field` and adds no jobs; the
  message never quotes a value, and names a header by its place in
  `headers` (`headers[1]`), never by its name. So does the failure of a
  download whose request cannot carry a header. The options are stored sealed
  ([§5](#5-domain-model)), and no result or event reports a value of them
  (`job.get` names them, below). An input
  that `onDuplicate: "skip"` leaves out, or that repeats one of the same
  call, takes no options: the existing job keeps its own, the result lists
  the input in `requestOptionsNotApplied`, and nothing is sealed for it, so an add
  that adds nothing makes no sealing key. `maxConnections` (1 to 32, the range of
  `connections.per_job`) replaces `connections.per_job` for the job; the
  per-host and total caps still bound it ([§7.2](#72-segmentation)).
  `downloadLimit` (1,000 to 100,000,000,000 bytes per second, as a
  queue's) is the job's own download limit, a level under its queue's and
  the engine's: the tightest of the three holds ([§7.4](#74-bandwidth-control)).
  A job reports its own `maxConnections` and `downloadLimit` in its view,
  each absent when it has none.
- An entry's `options` take `headers`, `cookies`, `userAgent`, `referrer`,
  `credentials`, `maxConnections`, `downloadLimit`, and `conflict`. Each one given
  replaces the shared option of the same name for that entry's job alone,
  field by field: `headers` replaces the whole list and `[]` sends none;
  `null` for any other leaves the job none of it (`connections.per_job`
  for `maxConnections`, no limit of its own for `downloadLimit`); a field
  left out keeps the shared one. The result is checked by the same rules and limits
  as the shared options, and the whole call stays atomic: one refused entry
  adds nothing, seals nothing, and makes no sealing key. Shared cookies and
  headers reach one origin only, as above. `requestOptionsNotApplied`
  lists, by index in `inputs`, the inputs left out as duplicates whose
  options, shared or their own, no job took.
- `job.add` refuses a batch with several faults for the first one found
  in this order, each stage over every row before the next stage starts:
  (1) the call: `inputs` empty, categories (shared, then each row's),
  the shared options, the folder, the queue id, the shared `stepOptions`;
  (2) each row's link, in
  row order (unparseable, or a login it may not send), then the shared
  secrets' single origin; (3) each row's own options, in row order: its
  request options, the secrets it may not send to its input, its
  plugin `answers`, then its `stepOptions`, its checksums, `overwrite`
  without a name, its key's form, its facts (`suggestedName`, `mime`,
  then `size`); (4) the keys: one an earlier row gave,
  then, in row order, one a job holds for another row; (5) the engine's
  check of each row the keys left to add, in row order: its name, its
  input (`unsupported_locator` with `data.path` `inputs[N]`, or
  `inputs[N].input` for an entry), its category, its queue
  (`not_found`); (6) duplicates under
  `onDuplicate: "error"`. So a row's checksum or `overwrite` is refused
  before any row's unsupported input.
- A row may carry `key`, 128 random bits as text. The engine stores it
  with the job and a fingerprint of the row; a row whose key a job holds
  is answered with that job, as the same add, when its input is the same,
  and refused (`invalid_params`, `data.field: "key"`) when it is not. A
  key is free again once its job is forgotten.
  - A key is 32 hex digits, in either case, held in lowercase. Anything
    else, and a key an earlier row of the same call gave, is
    `invalid_params` with `data.field: "key"` and `data.path`
    `inputs[N].key`, and nothing is added.
  - A row answered as the same add adds nothing and is listed in
    `sameAdd` as `{ index, id }`, not in `ids` or `addedCount`. It is
    answered before duplicates are settled, so `onDuplicate` never
    applies to it. Repeats within the call are found over every row, the
    same-add rows among them, so a call sent again gives each row the
    answer it got the first time: a row whose input an earlier row has
    is left out as that row's repeat, never refused for its key. The
    result lists each such row in `repeats` as `{ index, of }`, sorted by
    `index` and absent when none, under every `onDuplicate` rule; a row
    that repeats an existing job instead follows the rule, in `skipped`
    or as a new job.
    `replace` never takes a job the same call added or answered as the
    same add: a row whose input that job has is skipped for it, listed
    in `skipped`.
  - The fingerprint (`add_fingerprint`, §8.1) is the SHA-256 of the row
    as the engine read it: its shared options applied and its link's
    login moved to its credentials. It is written as compact JSON with
    keys sorted and the fields the row does not give left out: `input`,
    `directory`, `queue`, `name`, `category`, `conflict`,
    `maxConnections`, `downloadLimit`, `checksums` (each
    `origin:algorithm:hex`, in order), and `request`. `request` holds
    `headers` and `answers` by name alone, `cookies` and `referrer` as
    `true` when given, `userAgent`, and `credentials` by its scheme with
    `allowUnencrypted` (secret values count by name, not value), and,
    when the row sends plugin values, `plugin`: `answers` and
    `stepOptions`, each extension's field ids, sorted, without their
    values. Header
    names are case-folded, as a sorted multiset: their order and case do
    not count, but a name given twice counts twice. Folders count as the
    system's bytes, never as text, so two folders the system tells apart
    never match: `u:` and the bytes in hex on Unix, `w:` and the UTF-16
    code units' little-endian bytes in hex on Windows. No secret value
    enters it, so the database never
    holds even a hash of one; a row sent again with only a secret
    changed is answered as the same add. The form is part of the stored
    format: a change to it keeps a fingerprint stored in the old form
    matching its row.
  - The form also holds `facts`, the row's `mime`, `size`, and
    `suggestedName`, each left out when not sent, and left out whole
    when none is; and `paused`, `true` when the add starts its jobs
    paused, left out otherwise. So a row sent again with other facts, or
    another start, is refused for its key, and a row with neither keeps
    the form it had before they counted.
  - `job.update` leaves the fingerprint as the add stored it, so a row
    sent again still matches. The key goes with its job's row:
    `job.remove` frees it too, and `job.restore` brings the job back
    without it.
- `notAdded` lists the other inputs that added no job, as
  `{ index, reason }`: reason `file_exists` for an entry with its own
  `name` and policy `skip` whose name a file already has
  ([§7.5](#75-disk-io)). Such an input seals nothing and makes no sealing
  key.
- Until the part store meets its contract (FEATURES F-2.10), `job.add`
  refuses a call holding a magnet link or a `.torrent` file input as a
  whole, after the call's and the rows' own options and before the
  engine's checks: `invalid_input` with `data.detail`
  `torrents_unavailable` and `data.inputs`, the index of every such
  input, rising. A link that serves a torrent is only known after its
  probe, so it downloads as a plain file. The store-contract PR removes
  the gate.
- A folder whose path is not valid Unicode (`Path::to_str` gives none,
  which covers a Windows unpaired surrogate) is refused wherever it enters,
  since no text of it names the same folder (#598): `job.add`'s, a queue's
  or `job.update`'s folder is `invalid_input` with `data.detail`
  `folder_not_unicode` and `data.field` `directory`; an add with no folder
  of its own or its queue's while the download folder is such a folder is
  the same with `data.field` `storage.default_dir`. Neither names a path.
  Every setting, `config.toml` and the policy hold folders as text, which
  is Unicode already (a `config.toml` that is not UTF-8 is refused at
  start, #457), so only the system's own download folder, the built-in
  default, can be one: the engine then starts, `storage.default_dir` reads
  empty and the settings view carries `defaultDirUnusable: true` (absent
  otherwise), and nothing falls back to another folder. The store refuses
  a write holding a path that is not valid Unicode as `path_not_unicode`
  and writes nothing of the commit, so no row holds a lossy copy that
  names another file; a name read back from disk that is not valid
  Unicode is left as it was, never converted.
- `job.add` takes at most 10,000 inputs (`MAX_ADD_ROWS`); more is
  `invalid_params` with `data.maxRows` `10000`, refused before anything
  else, so nothing is added. The whole call is one message, at most 16
  MiB, which 10,000 links of about 1.6 KB fill; a client with more inputs,
  or longer ones, splits them over several calls, each a batch of its own
  (F-1.5). The 10,000 allow the largest batch F-1.5 names, a 1,000-entry
  import, ten times over.
- `job.add`'s result does not grow with the jobs past what it lists:
  `addedCount`, `ids` (every added job's id, in the order of `inputs`,
  about 30 bytes each), and `jobs`, the views of the first added jobs;
  `skipped` and `skippedCount` say the same of the jobs `onDuplicate:
  "skip"` left in place, and `requestOptionsNotApplied`, `notAdded`,
  and `sameAdd` hold indices, `sameAdd` each with the job's id. So the largest result is under 9 MiB, and a client that
  needs the views past the listed ones reads them by id (`job.list` with
  `ids`) or from `job.added`. The fields are new in API version 1 and
  each has a default: an older client ignores them and, reading `jobs`
  alone, sees at most the first 1,000 jobs of a larger add; an older
  engine sends none of them, and a client then reads `jobs` as every
  added job.
- **Listing.** Every result that lists what a call added, changed, or
  left out follows one rule (`api::listing`): the first entries, at most
  1,000 (`MAX_LISTED`) and at most 4 MiB of them as JSON
  (`MAX_LISTED_BYTES`), each encoded once, with a count of them all
  beside the list. A list stops before the entry that would pass either
  bound, so a few very long links list fewer than 1,000. Beside the views
  a result gives the ids of the first 100,000 (`MAX_LISTED_IDS`), about 29
  bytes each, in the same order: every id of an add, which takes at most
  10,000 inputs. So the largest listing result is under 8 MiB. The names
  say what an entry is: `jobs` lists job views, and an add's `skipped`
  lists the views of the existing jobs it left in place. `job.remove` and
  `job.forget` follow this rule: `ids` lists the first 100,000 jobs they
  took off the list beside `removedCount`. A command on many jobs lists
  the first 1,000 jobs it skipped in `skipped`, each an id and a reason,
  beside `skippedCount`.
- The commands that change many jobs, `job.pause`, `job.resume`,
  `job.retry`, `job.move`, `engine.pauseAll`, and `engine.resumeAll`,
  answer by the same rule: `jobs`, the views of the first jobs they
  changed, `changedCount`, how many they changed, and `ids`, the ids of the
  first 100,000 of them, all in the order they changed, with the jobs they
  skipped beside. So pausing 25,000
  jobs answers with the first views and their count rather than a reply
  past the frame limit after every job was paused; a client learns each
  change from `job.state` and `job.updated`, or reads the jobs again after
  `events.resync`. `changedCount` and `ids` are new in API version 1 and
  read as `0` and `[]` from an engine that sends neither, which lists
  every changed job in `jobs`.
- **A job's texts are bounded** (`text_bounds`, `checksum`), so one job's
  view is a small part of a listing and of a frame:

  | Text | Bound |
  | --- | --- |
  | link (`input`), as given and as shown | 64 KiB (`MAX_INPUT_BYTES`) |
  | folder (`directory`) of a job, a queue, a category, or `storage.default_dir` | 32 KiB (`MAX_DIRECTORY_BYTES`) |
  | the reason a job failed (`error.message`), which may quote the link | 72 KiB (`MAX_MESSAGE_BYTES`) |
  | `mime`, the full volume's name (`diskFull.volume`) | 1 KiB (`MAX_LABEL_BYTES`) |
  | a link's host | 253 bytes (`MAX_HOST_BYTES`) |
  | an origin: `error.challenge.origin`, `answeredBy`, a redirect's `to` in the log, a connection's `host` | 267 bytes (`MAX_ORIGIN_BYTES`) |
  | a log entry's `message` | 72 KiB (`MAX_MESSAGE_BYTES`) |
  | file name | 255 bytes (§6, already) |
  | header values and request options | 8 KiB each, 64 KiB in all (§9.2 request options, already) |
  | a checksum's digest; its algorithm's name | 64 bytes; 32 bytes |
  | checksums a job keeps | 16 (`MAX_CHECKSUMS`): those it had first, later ones dropped; the piece checksums that show why it stopped checking a server's content digests ([§7.6](#76-verification)) only fill what its whole-file ones leave |

  Each text is bounded where it enters the engine, so nothing stored is
  past its bound. A text a person or a client gives — a link, a folder, a
  checksum, a name — is refused, by one check in bw-core. bw-rpc
  applies it where each text is in the params — `job.add`,
  `job.update`, `job.refreshSource`, `job.probe`,
  `job.checkDuplicates`, `job.previewNames`, `queue.create`,
  `queue.update`, and the folder settings — and bw-app again in every
  add, folder change, and `refreshSource`, so a route that adds without
  a call (an import) meets it too. The native host's `open` hands links
  to the add dialog, and so to `job.add`. A server's digest fields past
  a bound are skipped. Longer is `invalid_input`,
  with `data.field` (`input` or `directory`), `data.path` where it is
  (`inputs[3]`, `inputs[3].input`, `options.directory`), and
  `data.size` `{ bytes, maxBytes }`; the message never quotes it. The
  link's host is checked as well: past 253 bytes (`MAX_HOST_BYTES`, RFC
  1035's longest name) no lookup can resolve it, so it is refused with
  `data.field` `host`, and the HTTP adapter fails a hop to such a host,
  a redirect's or a plugin's, as `network` with `detail`
  `unresolved_host` before any lookup, never retried and never quoting
  it. So every origin the engine shows, a sign-in's `challenge.origin`,
  `answeredBy`, a redirect's in the log, and a connection's host, is at
  most 267 bytes (`MAX_ORIGIN_BYTES`). The
  folder is checked again after category sorting placed the job (its
  category's folder, by default `storage.default_dir` and the category's
  name): a job, added or being added, whose placed folder would pass
  the bound keeps the folder it has without its category's (the folder
  given, else `storage.default_dir`) and holds `folderKept { reason:
  "tooLong", category }`; `job.previewNames` places each row as
  `job.add` does and names the same `folderKept` for the row, refusing
  nothing. The job holds `folderKept` in its view until sorting places
  it or its folder is set. A file path whose folder and name together
  would pass the folder's bound has no other folder to keep: `job.add`
  refuses its row, `data.path` `inputs[3]`, and never gives it
  `folderKept`, and `job.previewNames` answers that row `kind:
  "refused"` with the add's refusal in its `error` (every row's, for a
  shared folder past its bound). A
  checksum or name past its bound is `invalid_input` too, quoted only
  when short. A text a server or the system produces — a failure's
  reason, a media type, a volume's name, a sign-in's origin, a log
  entry's message or redirect — is held as a `bounded::Bounded`, which
  only its cut can make, so it is cut at a character boundary wherever
  it enters and a write that forgot the bound does not compile; it
  remembers whether it was cut. A job keeps the names of its cut texts in
  its options' `cut` and its view lists those it shows in `cut` (a
  reason only while the job shows its error); a log entry says
  `isCut: true`. A text a later change replaces is a new one, so it loses
  the record. The arithmetic: escaped as JSON, a byte takes at most six
  (a control character), so the link takes at most 384 KiB, the folder
  192 KiB, the reason 432 KiB, the labels 12 KiB, the name 1.5 KiB, the
  sign-in realm 3 KiB, and 16 checksums about 7 KiB; with the rest under
  2 KiB, a view is under 1,040 KiB, and `MAX_VIEW_BYTES` (1,280 KiB) is
  asserted over the largest one. So a 4 MiB listing holds at least three
  views and a 16 MiB frame twelve; a link of a few KiB, as nearly all
  are, lists 1,000.
- **A job stored before the bounds** is still listed and read: its view
  shows each text past its bound cut to it, at a character boundary,
  and names the cut ones in `cut` (`input`, `directory`,
  `errorMessage`, `mime`, `diskFullVolume`, `origin`), with those cut
  as they were stored; a view with nothing cut has no `cut`. Its given
  texts, its log entries, and a last response's `answeredBy` are cut as
  they are read back, the same way. A connection's host is not stored: it
  is read from the job's link while it runs, so a link stored before the
  host bound gives one past it, which is cut to an origin's as it is
  shown. Cutting as shown or read is only for such rows: since the
  bounds, nothing is stored past them.
- **Every reply and event that carries job data has a bound**, built
  from the bounds above; `reply_bounds` in bw-core's tests builds the
  worst case of every field at once from these constants, with the link
  and folder far past their bounds as a job stored before them may hold,
  and asserts each row but two: the listing row, which the listing's own
  tests assert (`add_bounds`, `command_bounds` and `list_bounds` in bw-rpc's), and `job.progress`, whose
  entries hold no text:

  | Reply or event | What it holds | Bound |
  | --- | --- | --- |
  | a job's view: `job.get`, `job.update`, `job.refreshSource`, each listed view, `job.added`, `job.updated`, `job.state` | the texts above, escaped at most six bytes a byte; 16 checksums; `cut`, at most every text's name once | `MAX_VIEW_BYTES` (1,280 KiB) |
  | a `job.list` page, `job.add`'s and a command's `jobs` | views by the listing rule | `MAX_LISTED_BYTES` (4 MiB) of views, plus `ids`: at most 100,000 (`MAX_LISTED_IDS`), or for `job.add` its rows, at most 10,000 |
  | `job.get` `include: ["request"]` | the request options (64 KiB in all); `lastResponse`: at most 64 headers, names 128 bytes, values 256 bytes, `answeredBy` an origin | under 600 KiB escaped |
  | `include: ["segments"]` | `complete` and `failed`, at most 4,096 ranges each (`MAX_SHOWN_RANGES`); past it both are read in cells of `cellBytes`, a power of two of 64 KiB blocks | 2 × 4,096 pairs of numbers, under 360 KiB |
  | `include: ["connections"]` | one per open connection, each holding one of the job's connection permits, so at most 32 (`connections.per_job`, `MAX_CONNECTIONS_PER_JOB`); `host` an origin | under 64 KiB |
  | `include: ["log"]` | the newest entries that fit, oldest first, at most 500; `hasEarlier` when any were left out | `MAX_LOG_BYTES` (1 MiB) |
  | `job.probe` | `suggestedName` 255 bytes and `mime` 1 KiB, cut and named in `cut`; `publishedChecksum`: a checksum, and the sidecar's link, the probed link with a suffix | under 400 KiB escaped |
  | a probe's error data | `data.error`: kind, status, detail, `challenge` (an origin, its schemes, a realm of 128 characters) | under 32 KiB |
  | `job.progress` | per moving job: its id and numbers | 160 bytes a job; past a frame it is `events.resync` (§9.4) |

  So `job.get` with every include is under 4 MiB, well within a frame. The stored job is unchanged, so the engine still
  downloads the whole link; `cut` lets a client say a text is cut
  rather than show it as whole.
- A `job.list` page of jobs follows the listing rule too: it ends before
  the view that would pass 4 MiB, or `limit`, whichever comes first, and
  gives `nextCursor`, so a page of many long links holds fewer jobs and the
  next page follows on. The engine reads such a page again for as many jobs
  as fitted, so its cursor is the one the store gives and no job is skipped
  or read twice; a page cut short costs one more read, and a page whose jobs
  changed in between is measured again, each read asking for fewer. A page
  holds at least one job, which a view's bound lets a message hold. A page
  of ids alone (`fields: "ids"`) is never cut for its bytes: 1,000 ids are
  under 30 KB. So a client reads every job by following `nextCursor` until
  it is absent, never by counting a page's jobs against `limit`. A
  `job.list` with `ids` whose page is cut short also returns `unlisted`:
  the requested ids the page did not list, so a caller that does not
  follow the cursor still sees which ids were left out.
- `job.restore` answers by the same rule: `jobs`, the views of the first
  jobs it brought back, `restoredCount`, how many, and `ids`, the ids of
  the first 100,000, in the order they were removed; `filesNotRestored`
  holds the ids of the jobs whose files did not come back, listed like
  the views by the entry and byte bounds (`MAX_LISTED`,
  `MAX_LISTED_BYTES`), and `filesNotRestoredCount` says how many. So
  undoing the removal of 25,000 jobs answers within a message, under
  10 MiB at most.
  `restoredCount`, `ids`, and `filesNotRestoredCount` are new in API
  version 1 and read as `0`, `[]`, and `0` from an engine that sends
  none, which lists every restored job in `jobs` and every id in
  `filesNotRestored`.
- No message the engine writes passes the frame limit. A reply that would
  is answered with `internal`, `data.reason` `reply_too_large`, and
  `data.size` `{ bytes, maxBytes }` in its place, and the connection stays;
  as a page ends by its bytes, no read the engine answers is that large,
  and the client that sees it asks for less. A notification that would is
  replaced by `events.resync` (§9.4). The engine closes a connection that
  sends a larger message, as it cannot tell the call's id, so a client
  refuses such a call before sending it: `bw-rpc-client` answers it with
  `ClientError::TooLarge`, the shell passes that to the window as the
  `tooLarge` call failure with the call's size and the limit, and the
  connection stays.
- `job.probe` takes the same request options under `options`, checked and
  sent as `job.add` sends them, bound to the probed input's origin, and
  never stored. Its probe takes a connection under the host's and the
  global limits as a job's does ([§7.2](#72-segmentation)), waiting in line
  at most 5 seconds on the engine's clock (`PROBE_WAIT`), and none while
  the host is quiet after a `Retry-After`, before the wait or after it;
  then it sends nothing and answers `connections_in_use` (1503,
  `data.limit`: `host` or `global`, the limit still full) or `host_busy`
  (1504, `data.retryAt`), which a client may try again later; a host that
  goes quiet while the probe waits ends the wait with `host_busy`. It is
  answered apart from the rest of its connection, as `job.previewNames`
  is: on a task of its own, so a probe waiting for a busy host holds up no
  `job.pause` or other call made after it, its response matched by id. A
  connection runs two probes at once, as many as the add dialog keeps out,
  and two more wait their turn in order behind them; a probe sent past
  those is read once one is answered. Every probe of a connection ends,
  answering nothing, as the client hangs up or the engine stops serving.
  From v0.2 its answer also names the resolver the adapter registry
  selects first for the input when it is a running plugin's (`plugin`
  `{ id, extension }`), by `match`, `extensions`, `magnet`, or the probed
  `mime` ([§6.6](#66-adapter-registry)), whose `addDialog` fields the add
  dialog shows for the row ([PLUGINS §7.5](PLUGINS.md#75-client-contract)
  "The add dialog"). It names no step: a job's pipeline depends on the
  rules, which read the name, category, and queue the person may still
  change, and on what a resolver suggests once the job exists.
- `job.planSteps` (`read`, v0.2) answers which plugin post-processors the
  rules (FEATURES F-3.6) and the default profile would give each row's job.
  It is a sibling of `job.previewNames`, not an extension of it: the plan
  reads no disk and holds no name, so it needs only `read`, as `rule.test`
  does. It takes `inputs[]`, each `{ input, name?, suggestedName?, mime?,
  size?, category? }`, and shared `options` `{ queue?, category? }`:
  exactly the facts `job.add` judges the rules on (FEATURES F-3.6 "Facts
  at the add"), read as `job.add` reads them: the rules match the input,
  the name (`name`, else `suggestedName`, else the link's last path
  segment), the probed type and size, the category (the row's, else the
  shared one, else the one the name gives), the queue (the shared one,
  else the default), and the source, read from the connection as
  `job.add` reads it, never from the params. For the same inputs and the
  same rules, the add plans the same steps the plan answered; only the
  job's own first response, should it give other facts, plans them again
  (F-3.6 "Facts from the job"). At most
  500 rows; more is `invalid_params` with `data.maxRows` `500`. An unknown
  category is `invalid_input` with `data.path` `inputs[N].category` or
  `options.category`, and a queue that is gone `not_found`, as `job.add`
  refuses them. The result is `rows[]`, one for each input in order, each
  `{ steps[] }`: the pipeline's plugin steps in order, `{ pluginId,
  extension, scope }`, at most 16, only of running plugins.
- `rule.test` (`read`, v0.2) takes what `job.planSteps` takes, `inputs[]`
  and `options`, with the same bound and refusals, and the source from the
  connection as `job.add` reads it; a link alone cannot name the rule once
  rules match name, category, queue, type, and size. The result is
  `rows[]`, one for each input in order, each `{ rule? }`: the name of the
  first rule an add with those facts would apply, none when none matches.
- `job.previewNames` answers, before an add, what `job.add` would do to
  each row's name under the policy and choices it would be given. It is a
  sibling of `job.probe` and not an extension of it: a probe asks a
  server about one input and takes no folder, while the answer here depends
  on the folder, the category, the policy, the other jobs, and the rows
  before it, and none on a server. It takes `inputs[]`, each
  `{ input, name?, suggestedName?, mime?, category?, conflict?, key? }`,
  and shared
  `options` `{ directory?, queue?, conflict?, category? }`, which `job.add`
  reads as it reads its own. `name` is the typed name, which the add takes
  as chosen; a row without one is judged by `suggestedName`, the name
  `job.probe` found, as the job is after its probe, and with neither the
  answer is `unnamed`. `key` is the row's `job.add` key, accepted so a
  client sends one row to both, and never read or refused here: `sameAdd`
  comes from `job.add` alone. `mime` is the media type `job.probe` reported: with
  category sorting on, a job's plan places its file by it once the name has
  no extension a category knows, and the preview places the row so.
  `conflict: "overwrite"` is refused for a row without
  `name` exactly where and as `job.add` refuses it. A row's other problems
  are refused as `job.add` refuses them, with the whole call: an unknown
  category is `invalid_input` with `data.path` `inputs[N].category` or
  `options.category`, an input no protocol takes is `unsupported_locator`
  with `data.path` `inputs[N].input` (`job.add` gives the same path, or
  `inputs[N]` for a plain string), and a queue that is gone is
  `not_found`. One call takes at most 500 rows; more is `invalid_params`
  with `data.maxRows` `500`, so one question holds the volume for a bounded
  time. The result is `names[]`,
  one for each input, in order, each tagged by `kind` and with no sentence in
  it: `save_as { name, numbered }` (`numbered` when a file, another job, or an
  earlier row has the name asked for), `replace { name }` (policy `overwrite`
  and a file there), `left_out` (policy `skip`, name chosen, file there: the
  add lists it in `notAdded`), `will_fail { policy }` (`skip` with a name the
  server gave, or `fail`, and a file there: the job is added and fails with
  `file_exists` before fetching), `folder_in_the_way` (policy `overwrite`,
  a folder there), `unnamed`, `invalid_name` (a name `job.add` refuses),
  and `refused` (a file path too long, which the add refuses at the row,
  "A job's texts are bounded" above). A row also
  carries `folderKept` when category sorting would keep its folder, and
  `error`, the add's refusal of the row, with `refused`.
  The answer comes from the rules the add and each job's plan settle names
  with (`Shared::settle_name`, `plan::name_to_settle`, [§7.5](#75-disk-io)),
  in two passes as they apply them. First each row, in order, claims the
  name the add gives it, its chosen name or else its link's, numbered
  around the names of the jobs, the removals Undo holds, and the rows
  before it; a row `left_out` holds nothing. Then each row whose plan names
  its file again (one without a chosen name, by its `suggestedName`; one
  that category sorting places, by its own) gives up that claim and
  settles the new name around every other claim, in row order, as plans
  that finish in row order do. The
  call reserves nothing, writes nothing, and takes no lock the add takes. It
  is advice: a file or a job can take the name before the add, which decides
  again, and a client states it so. Duplicates are not looked at. It is
  answered apart from the rest of its connection, as `job.probe` is: the server
  answers it on a task of its own, so its checks of the disk, which no
  timeout bounds (the engine has no storage timeout), hold up no
  `job.add`, Pause, or other call made after it on the same connection;
  its response may come after theirs, matched by id as JSON-RPC allows.
  A connection runs one preview at a time, and at most one more waits for
  it: a preview sent while one runs waits, and one sent while another
  waits takes its place, and the one replaced is answered at once with
  `superseded` (1502), in turn with the connection's other replies, having
  checked nothing. A client sends its next question once the last is
  answered, and treats `superseded` as no answer, never as a failure. It needs
  `admin`, like `fs.freeSpace` and `fs.listDirs`: whether a row would be
  numbered, replaced, or fail tells whether a file or folder exists at any
  absolute path the caller names.
- `conflict: "overwrite"`, an entry's own or the shared one, is accepted
  only for an entry with its own `name`, so the file it replaces is the one
  the add dialog shows; otherwise it is `invalid_input` with `data.field`
  `conflict` and `data.path` where the `overwrite` is
  (`inputs[0].options.conflict`, or `options.conflict`). `job.update`
  takes it once the job's name is known (the job was added with its name
  or has been probed) or with `name` in the same update, else `data.path`
  `conflict`. `storage.conflict: "overwrite"` applies to names the server
  suggests.
- A refused request option or connection limit is `invalid_input` with
  `data.field` and `data.path`, where the refused value is in the params:
  `options.headers[1].value` for `job.add` and `job.probe`,
  `inputs[2].options.cookies` for an entry, `headers[0].name` for
  `job.update`. A header's `name` or `value` is named by the header's index;
  credentials by their own field (`options.credentials.userName`), or as
  `credentials` when their input is `http` and they lack
  `allowUnencrypted`. A refused job `downloadLimit` is refused as a
  queue's, with `data.field` and `data.rule`, and with `data.path` as well
  (`options.downloadLimit`, `inputs[2].options.downloadLimit`,
  `downloadLimit`).
- `job.update` takes `headers` (replaces the list; `[]` removes them),
  `cookies`, `userAgent`, `referrer`, and `credentials` (each replaced, or
  removed with `null`), `maxConnections` (`null` returns to
  `connections.per_job`), `downloadLimit` (`null` removes it), and
  `conflict` (replaces the job's policy; it applies from the job's next
  check of its name, before fetching or at finalize, even mid-download),
  checked as in `job.add` before anything changes, and all applied
  together or not at all. The secrets stay bound
  to the job's own input's origin. The changed context is sealed under its
  next revision ([§5](#5-domain-model)), or the row is deleted when nothing
  is left. Like settings, these apply from the job's next attempt: a
  running attempt keeps the options and connection limit it started with
  and is not restarted; pausing and resuming starts a new one. The
  download limit is the exception: like a queue's, it applies to a running
  download at once. A `job.update` is all or nothing: every part is
  checked first, the file moves next, and the record then takes every
  part in one batch, the queue's new positions included. When the batch
  fails the file is put back, so nothing applies and no `job.updated` is
  sent; a job paused for the move stays paused.
- `job.refreshSource` keeps the job's request context. Its secrets stay
  bound to the origin they were given for ([§5](#5-domain-model)), so a
  new link on that origin keeps them, and one on any other origin, while
  the job holds any secret, is `invalid_input` with `data.field` and
  `data.path` naming the first secret held, in the order `cookies`,
  `headers`, `credentials`, `answers` (a plugin's `needs-input` answers),
  and changes nothing.
  Cookies, headers, the credentials, and the answers are the secrets; the
  user agent and the referrer are the rest, and one list in the core
  sorts each part of a context into one or the other, so checking a new
  link, dropping secrets, and sending them all agree. A login the old
  link still holds ([§7.3](#73-resume-and-validation)) counts as the
  job's credentials, bound to the old link's origin, and moves into the
  context with the refresh. The client clears cookies, headers, and
  credentials with `job.update`, or re-enters them for the new site after
  the refresh. The answers that are secrets are a plugin's `needs-input`
  answers (`job.answer`), which no call clears, so a job holding them keeps
  its link's origin. The answers `job.add` gave from the add dialog are not
  secrets and move with the link: their forms refuse `secret` fields, and
  `path` and granted `url` ones, and a `url` value with a user name or
  password; a plugin that asks for a token in a text field is refused at
  review ([PLUGINS §9.3](PLUGINS.md#93-review-policy-summary), and §7.5
  "Secrets"); and they reach only the resolver they are keyed to. At run
  time they are dropped unless the job's own probe selects that resolver,
  so a new link that is given to another reaches it with none. Its refusals come in one order, each checked only
  once those before it pass: a new link that holds a user name or
  password (`invalid_input`), a link no adapter takes
  (`unsupported_locator`), an unknown job (`not_found`), a job that is
  not `Failed` (`invalid_state`, before the context is read, so a job in
  the wrong state never reaches the keychain), the keychain or a row that
  will not open (`storage`), then secrets bound to another origin
  (`invalid_input`). Refusing, rather than dropping them, matches
  `job.add`, which refuses secrets that would reach more than one origin
  instead of leaving some inputs without them. The user agent and
  referrer move with the link. The context is sealed again under its
  next revision, bound to the new link, in the commit that stores it.
- `job.remove` returns `undo`, which `job.restore` takes to bring the jobs
  back with their ids, places, and files from the Trash (FEATURES §5.1
  "Confirmation dialogs"). The engine holds removed jobs in
  memory only, for 60 s on its clock, so a restart makes every removal
  final. The file work each removed job is owed, its file to the Trash or
  its part deleted, is stored in `removal_work` in the transaction that
  takes the job off the list, and deleted once that work ends or the
  disk refuses it, in one transaction a batch; a restore deletes the row
  of each job it brings back, and rows the store would not delete go
  with the next removal's commit. A torrent job's file work (its
  selected files to the Trash, its parts and part store deleted, §6.3)
  is journaled file by file (A-113): its `removal_work` row, of kind
  `torrent`, stays the unit of work, its path the job's folder, and each
  file has a row in `removal_work_files` (schema v28) with its ordinal,
  its path as the system's own bytes tagged by their encoding (`u:` and
  the bytes on Unix, `w:` and the UTF-16 units on Windows), its `action`
  (`trash` or `delete`, set as the row is written by the removal's rule
  for that file and never read from its name, which a person's file can
  share), and its state: `pending`, `trashed` with what the Trash named
  it (`trash_ref`), or `deleted`. Every file's row is written `pending`
  in the transaction that takes the job off the list, and each is set in
  a short transaction of its own once its file's work returns, so a crash
  between the two leaves it `pending`. Then the folders of its files go,
  deepest first, the torrent's own root last, each through
  `remove_dir_if_empty` (§6.4), whose refusal of a folder that is not
  empty is the check that nothing the torrent did not make is in it; the
  job's folder itself never goes, and no folder goes to the Trash. A
  start works through a torrent's pending files in ordinal order, each
  checked at its path first, so a file already gone is done, doing the
  row's `action`; then its folders, once empty; and deletes its row, with
  the files' rows, only once no file is left `pending`. A refusal leaves
  the row for the next start, one attempt more, as for any row. While the
  engine runs, a file the disk refuses is reported as below, and its row
  goes with the job's once the work ends, so no later start moves what
  the person was told stayed; a stop that cuts the work short leaves the
  rest owed. Undo stays in memory and brings back only the files that
  went to the Trash: a file still `pending` never left, and one
  `deleted` cannot come back. Each of its entries is dealt with on its
  own: one that is not the job's, as a link planted at a part's or a
  file's name is, is left as it is, never deleted, and the job is listed
  in `dataKept`; so is a folder left because it is not empty
  (`not_empty`), which holds the person's own files or such a link; the
  rest goes, and the removal succeeds. A crash after a batch's commit and
  before its file work ends, or a stop that passes its bound there,
  leaves those rows, and the next start works through them before any job
  runs: each file goes to the Trash and each part is deleted, and one
  already gone needs nothing. A row on a name a listed job has, as the
  volume compares names, is skipped and deleted with its data left, since
  that job took the name once the row outlived its work; a volume that
  will not say how it compares names is compared as the strictest one
  does (`NameFolding::STRICTEST`), and that failure is logged once. A row
  whose path is not one a job can have is deleted with its data left
  untouched, as what cannot be named is never deleted. A row the disk
  refuses stays for the next start with one attempt more. A start works
  through at most 10,000 rows (`MAX_STARTUP_WORK`), one read and one disk
  call each, those with fewer attempts first, then by job id, and rows
  past that wait for the next start, so its cost is bounded and rows the
  disk keeps refusing never hold back the rest: every row is reached
  within ⌈rows / 10,000⌉ starts. `Engine::owed_at_start` counts what it
  did (done, left, skipped, invalid, and whether rows wait past the
  bound). A start that leaves work, meets a row it cannot name, or stops
  at the bound writes one engine-log warning with those counts, saying
  the rest runs again at the next start; a start that finished says
  nothing. A
  part a crash left before schema v23 has no row, so it stays on disk
  with no job. A job whose
  partial data was deleted is final at once, and so is every forgotten job; `undo` is absent when no
  removed job can come back. One `undo` covers every job of the call,
  however many: the engine holds each job's row, files, maps, and log
  until the window closes. `job.restore` stores them again in batches of
  1,000. A restore batch runs like a remove batch: once begun it runs to
  its end even when the call is dropped, `engine.stop` waits for it and
  begins no other, and it wakes the scheduler as it ends. Within a batch
  the files come back from the Trash first, and only then are the jobs
  stored again, in one transaction under the jobs lock: a crash between
  the two leaves files in their folders and no listed job without its
  file, where the other order would list jobs whose files are still in
  the Trash. A file back in its folder stays there if the commit fails,
  and a later restore stores its job without moving it again. Past a
  stop's bound a restore batch begins no move out of the Trash and no
  longer awaits one under way: it stores only the jobs before the first
  such file, and the rest stay with the removal, which ends with the
  engine, their files where they are or where that move leaves them. A
  restore waits for a batch of its removal that is still dealing with its
  files, then brings those jobs back too, so it never stops short with no error. A removal stays open
  while anything uses it, the call that removes, each of its batches, or a
  restore, whatever its window; its 60 s window starts again when the last of them
  ends and it still holds jobs, so a restore that stops early leaves the
  rest a full window. A restore that stops after its first batch answers
  what came back, `remainingCount` (what the removal still holds), and
  `error`; one that brings nothing back fails with the error. A removal
  call still running can add jobs to the removal after a restore found it
  empty: the restore answers them in `remainingCount` with no `error`, and
  they stay removed under the same Undo.
- `job.list` is cursor-paginated (`limit` ≤ 1,000) with sort and full-text
  `query` (FEATURES F-3.4), and filters that each narrow the page: `states`
  (any of them, at least one), `queue` and `category` (an unknown one is
  `not_found`, as in a command's `filter`), `addedSince` and `addedBefore` (Unix seconds, the
  first included), and `minSize` and `maxSize` (bytes of the total size, both
  included). A `query` past 1,024 bytes or 16 search words is
  `invalid_params` with `data.field` `query` and `data.queryLimit`
  `{ name: "tooLong", maxBytes }` or `{ name: "tooManyWords", max }`. The
  store answers the page itself, from `jobs_fts` and the job
  rows: a search reads every match from `jobs_fts`, then the page's jobs,
  so it costs as its matches do, not as the history does (FEATURES
  F-3.4). `sort` is
  `{ by, direction }`, `by` one of `added`, `name`, `size`, `state`,
  `checksum`, `position` (the job's place in the one sequence every job holds,
  finished and failed ones too, which a queue view lists by and a queue
  starts its jobs in: sorting by it in All or across queues interleaves
  them, and `job.move` renumbers every job below the move point) and `direction`
  `ascending` or `descending` (FEATURES §5 "Sorting and
  order"); without it jobs go by id, oldest first. The cursor is opaque: in
  the default order it stays the last job's id; sorted, it holds the sort
  and its direction, the last job's id, and the key the store sorted it at, as stored, so a page starts after that
  key even when the job changed or went. A malformed cursor, or one from a
  list in another sort or direction, is `invalid_params` with `data.field`
  `cursor`, in the default order too; a well-formed one only sets where
  the page starts, so one naming no job, or a key no job has, pages from
  where that job or key would sort. The store refuses a cursor of another order too, but `job.list`
  decodes one only in the order it reads, so that refusal never reaches a
  client. A job
  whose state or sort key changes between pages, or whose position a
  reorder (`job.move`) changed, may move into or out of a view or be
  skipped or repeated (FEATURES §5). The page asked for without a cursor or `ids` carries `total`,
  how many jobs the query and filters match in all, read in one store
  transaction with the page so the two agree; later pages leave it out, so
  each costs a page. `fields: "ids"` answers with `ids`,
  the page's job ids in its order, and an empty `jobs`, paged by the same
  cursor and with the same `total`, so a client holding the jobs learns
  which match and in what order without reading them again; it reads no
  checksum and, by name, the name index alone. `ids`, 1 to 1,000 job ids,
  keeps only those jobs, so a client re-checks a few changed jobs against
  its query and filters; an id of no job matches none, and an empty, longer,
  or malformed list is `invalid_params` with `data.field` `ids`.
  `idPrefix`, 4 to 26 characters of Crockford base32 in either case (no `I`,
  `L`, `O`, or `U`), keeps the jobs whose id starts with it, in any state
  and in the history, beside the other filters; any other text is
  `invalid_params` with `data.field` `idPrefix`. It is read as a range of
  the primary key (the prefix padded with `0`s up to the prefix padded with
  `Z`s), so it reads only the jobs in the range, never walks, and runs no
  probe; its page and `total` are bounded as any list's.
  `fields: "withPrefix"` answers with the page's jobs, each with
  `idPrefixLength`: one more than the longer of the common prefixes the
  job's id has with the ids before and after it in the primary key's
  order, among every job in any state and in the history, so that many
  leading characters of the id match that job alone at the time of the
  read. It costs two index probes per job (the nearest smaller and
  nearest larger id), never a walk. A job added later may share the
  prefix, which a client resolving it with `idPrefix` sees as several
  matches. A list
  with `ids` carries no `total`, as the client already holds the total of
  its list, and its search is tested on each named job, so it reads about
  as many jobs as it names however many the search matches. A client cannot apply a `query` itself,
  as only the engine's search words decide what it matches, so a client
  that shows a list with a query reads `job.list` again, debounced, when
  `job.*` events arrive. Filters it may apply itself, to the jobs it holds
  and to the events, with a query or without one, and then asks the engine
  for the query alone. A client that shows a list it cannot hold uses a view
  (below) instead.
- `view.open`, `view.window`, `view.update`, `view.select`, and
  `view.close` serve a list a client shows (not built yet; ADR-0013).
  - `view.open { query, window, anchor? }` takes `job.list`'s query, its
    sorts plus `progress`, `speed`, `eta`, and `connections`, and a window
    `{ offset, count }` of at most 500 rows. It answers `{ view, version,
    total, outsideCount, offset, ids, jobs, selection }` and is refused as
    `job.list` is.
  - The engine holds the view: the ordered members of the query, the
    selected jobs that no longer match (`outside`, shown before the
    members), and the selection.
  - `anchor`, a job id, opens the window at that job.
  - `view.window { view, offset, count }` moves the window. A change
    still pending is sent first, against the window it was made in. It
    answers `{ version, offset, ids, jobs }`: the window's ids, and the
    jobs of the rows that were not in the window before; the version is
    unchanged.
  - `view.update { view, query }` changes the query, keeps the selection,
    and puts the selected jobs that no longer match into `outside`; with a sort by a live value it takes each member's value
    again, even when the query is unchanged, and the view is sent anew
    (`view.reset`).
  - `view.select { view, op, target }` sets, adds, removes, or toggles
    `{ ids }` (1 to 1,000), a range `{ from, to }` named by two job ids and
    taken in the view's order as it is when the engine reads it, `"all"`
    (every member), or `"none"`. It answers the selection's `{ count,
    matchCount, outsideCount, totalBytes, completedBytes, states[] }`,
    added up as api/selection-totals-cases.json shows.
  - A sort by a live value keeps the value each member had when the view
    opened or its query changed, and a job that comes to match sorts
    before them. A live value is taken from the job and the engine's
    latest measurement of it: progress in parts per million of a known
    size, capped at the whole (a known size of 0 is 0 until the job
    completes and the whole once it has); speed in bytes per second;
    ETA as the bytes left over the speed, in whole seconds rounded
    down; and connections as a count. A progress that cannot be known
    (no size), or an ETA that cannot (no size, nothing left, or no
    speed), sorts last in either direction.
  - A connection holds at most 4 views and the engine 32; one more is
    `busy`. A view and its selection end with the connection.
  - Mutating job methods take `selection: { view }` beside `ids` and
    `filter`, and act on that view's selection as it is when the command
    runs.
- `job.counts` takes no params and answers the numbers the sidebar shows
  (FEATURES §5 "Sidebar"), whatever the list is searching or filtering:
  `all`, the jobs in each state (`states[]`, `{ state, count }`, the state
  without its details, in a job's life order), in each queue (`queues[]`,
  `{ id, count }`), and in each category (`categories[]`, `{ id, count }`).
  A state, queue, or category without a job has no entry, and a job whose
  category was removed counts under its old id until the engine gives it
  the category the rules give. The client maps states to the sidebar's
  groups, as it maps a row's. The store reads the three groupings and the
  total in one transaction, each from the covering index of its column
  (`jobs_by_stored_state`, `jobs_by_queue`, `jobs_by_category`: the plan of
  each is `SCAN jobs USING COVERING INDEX` that index), so no job row is
  read, and the numbers agree; the state's rows are the stored state with
  its details, which the store joins by state. A read costs time in
  proportion to all the jobs, as each count is a full scan of its index
  (three million entries per read over 1,000,000 jobs, as `jobs_by_queue`
  and `jobs_by_category` carry the 26-character id): about 13 ms over
  100,000 and 137 ms over 1,000,000, and it holds the store's connection
  meanwhile as a list page does (store benchmark, release build, macOS, one
  run on 2026-12-22 on 10 cores shared with other builds, at a one-minute
  load average of 8.0 when it began and 2.7 when it ended; the figures are
  not a floor, and an idle machine may read lower); counters kept by
  triggers would make it constant, and wait for a measurement that needs them. The sidebar reads again only
  as §9.4 says.
- `job.checkDuplicates` takes `inputs[]` (1 to 500, as `job.previewNames`;
  more is `invalid_params` with `data.maxRows` `500`) and answers
  `duplicates[]`, one for each input in order, each tagged by `kind`:
  `fresh`, `existing { job, state }` (a job has the input: the first by
  its place in the list, with its state), or `repeat { of }` (the row at
  `of`, before this one, has the same input), or `invalid { error }` (the
  add refuses the input, such as `unsupported_locator`, or a login that
  could not be sent, with the refusal the whole call would have given).
  It is the rule of `job.add`
  with `onDuplicate` `skip`, `replace`, or `error` (`Engine::settle_duplicates`),
  asked before the add: links compare as the engine stores them, without
  the login either holds, and only the first row of a link is kept; with
  `add` the rows jobs have are added, and a repeat is left out all the same
  (P-98: one add makes one download of a link). An invalid row is not
  looked up, and a row after it is not a repeat of it. The
  scope is `read`: it says only which jobs exist, as `job.list` does. The
  answer is advice, as `job.previewNames` is: nothing is reserved, and the
  add decides again by what exists then. A job added between the check and
  the add (another window's, say) is still caught by the add, whatever the
  check said of its link; one removed in between leaves nothing for
  `replace` to remove, so the add is a plain add. A
  job is found by its `input` through the index `jobs_by_input`, so the
  call and the add read the jobs that have the links, not every job: about
  0.02 ms for one link and 5 ms for 500 over 100,000 jobs, and 0.15 ms and
  8 ms over 1,000,000 (the run above).
- `job.list` with `ids` also serves the totals of a selection: its jobs
  carry state, `totalBytes`, and `completedBytes` (FEATURES §5 "Two or more
  jobs selected"), and 1,000 ids is a call's bound. A read by ids pages as
  any list does: its page ends by the listing rule, a set `nextCursor`
  means more of the named jobs follow, and the client asks again with the
  same `ids` and that cursor. An id that is in no page of the read names no
  job (one removed, say); the read does not list the ids it left out, as
  the cursor already says whether any are still to come.
- `job.get` takes `include` (`segments`, `connections`, `request`, `log`).
  `request` adds `request { method?, lastResponse?, userAgent?,
  referrerOrigin?, headerNames, cookies? { count, names }, credentials?
  { scheme, allowUnencrypted } }`: `method` is `GET` for a job fetched over
  HTTP and absent for any other input; `lastResponse { status, headers,
  omittedHeaders?, answeredBy? }` is what the job's last probe was answered with
  ([§5](#5-domain-model), Last response), absent until it is probed, and
  each header is `{ name, value?, isValueCut?, count? }`;
  the stored options with no header or cookie value, and of the referrer
  only its origin, which every other site is sent anyway; its path and
  query stay sealed. Of credentials only their scheme shows, never the
  user name, which can name a person or an account. It is built from a
  type that has no field for a value, so redaction is by type
  ([§12.2](#122-observability)). Opening the context needs the key, so a
  lost key or locked keychain fails the call with `storage` and
  `data.error.detail`, as an attempt would fail. `log` adds
  `log { entries, hasEarlier }`, oldest first, each entry `seq`, `at`,
  `level`, `kind`, and the kind's fields ([§8.1](#81-engine-state-sqlite));
  with `logAfter`, a `seq`, only newer entries, so a client following the
  log fetches what is new; `logAfter` without `log` is refused
  (`invalid_params`). The job and its log are read in one store read, so
  they agree. `at`, `firstAt`, and `retryAt` are Unix seconds, which the
  client formats. The client applies entries in `seq` order; only then is
  the next rule deterministic. A `connection_failed` entry whose `count`
  is above 1 replaces the client's newest entry of the job when that is a
  `connection_failed` with the same `error`. `connections` also
  adds `targetConnections`, the count the job aims for now, and
  `hostConnectionLimit`, the `HostProfile` count for its host; each is
  absent when unknown.
- Categories, rules, schedules, and profiles are values under `settings.*`.
- A job reports `category`, a category's id, and `isCategoryChosen`
  (FEATURES F-3.3). `job.add` takes `options.category` and an entry's own
  `category`, `job.update` takes `category` (`null` hands it back to the
  rules), and `job.list` and a command's `filter` take `category`. An id
  that names no category is `invalid_input` with `data.field` `category`
  and `data.path` where it was given (`options.category`,
  `inputs[1].category`, `filter.category`). A refused
  `categories.builtin` or `categories.user` names its key in `data.field`
  and the refused entry's field in `data.path`
  (`categories.user[2].name`).

Method schemas are generated from Rust types (`schemars`) into
`api/bitwire-rpc.json` (OpenRPC). The TypeScript client for the front end and
extension, and the CLI's method-to-subcommand table, are generated from that
file; CI fails if either is stale.

### 9.3 Errors

RPC errors use the JSON-RPC reserved codes (`-32700`, `-32600`, `-32601`,
`-32602`, `-32603`) plus the stable codes below; `data.kind` repeats the name.
`message` is the reason alone, for people: the kind is in `code` and `data`
and is never repeated in it as a prefix or an internal name. Clients tell
refusals apart by `code` and `data`, never by the message;
`api/bitwire-rpc.json` describes the error under `x-error`. An
`invalid_params` message says where the params went wrong
(`` `options.headers[0].value` is not valid``) and names a missing field,
but never quotes a value, as params may hold cookies and tokens. An
`internal` error (`-32603`) carries `data.reason` when a client can do
better than say so: `reply_too_large`, with `data.size`, for a reply past
the frame limit (§9.2).

| Code | Kind                  | Meaning                                              |
| ---- | --------------------- | ---------------------------------------------------- |
| 1001 | `unauthorized`        | Missing or invalid token                             |
| 1002 | `forbidden`           | Token scope does not allow the method                |
| 1003 | `version_unsupported` | No common API version                                |
| 1101 | `not_found`           | Unknown job, queue, plugin, token, or open undo      |
| 1102 | `invalid_state`       | Transition not allowed from the current state        |
| 1103 | `duplicate`           | Input matches an existing job (`data.jobId`)         |
| 1104 | `invalid_input`       | Unparseable URL, pattern, option, or setting; a file name already in the folder (`data.takenName`); a probe that reached the source and failed (`data.error.kind`, a job error kind; `data.error.status`, the HTTP status it answered; `data.error.detail`: `unresolved_host`, `untrusted_certificate`, `revoked_certificate`, `revocation_unknown`, or a sign-in's, with `data.error.challenge`, as on a failed job); a refused request option, connection limit, or conflict policy (`data.field`: `headers`, `cookies`, `userAgent`, `referrer`, `credentials`, `maxConnections`, `conflict`, for `job.add` also `answers` and `stepOptions` (a plugin's values, [PLUGINS §7.5](PLUGINS.md#75-client-contract)), and for `job.refreshSource` also `answers`; `data.path`, where it is in the params, or the saved option's name); a setting a variable, a flag, or the managed policy fixes (`data.locked`: `{ key, layer }`, the layer being `environment`, `flag`, or `policy`); a setting that does not fit the other of its pair (`data.pair`: `{ keys, other: { key, value, source } }`, `other` being the key not written, or the second of `keys` when both are, with its value and `source`, a setting source as in `settings.get`; the message reads `{key} must not exceed {key} ({value} from your settings)`, the source being `your settings`, `the default`, `config.toml`, or the variable, flag, or policy); a refused speed limit (`data.field`: `download`, `downloadLimit` (a queue's or a job's; a job's also has `data.path`), `limits.download`, `limits.presets`; `data.rule`: `{ name: "outOfRange", min, max }` in bytes per second, `{ name: "tooManyPresets", max }`, or `{ name: "notARate" }`); a refused `history.retention` (`data.field`: `history.retention`; `data.rule`: `{ name: "notARetention" }`, `{ name: "notACount" }`, or `{ name: "tooLarge" }` / `{ name: "tooSmall" }` with `range: { unit, min, max }`, `unit` being `days` or `items`); a refused category (`data.field`: `category`, `categories.builtin`, `categories.user`; `data.path`, where it is: `options.category`, `inputs[1].category`, `category`, `filter.category`, `categories.user[2].name`); a refused value of any other setting whose rule is a choice or a range (`data.path`: the key, such as `connections.per_job`; `data.allowed`: `{ name: "oneOf", values }`, `{ name: "wholeNumber", min, max }`, `{ name: "size", min, max }` in bytes, or `{ name: "duration", min, max }` in milliseconds); a link or folder longer than a job's may be, or a link whose host is longer than any name can be (`data.field`: `input`, `directory`, or `host`; `data.path`, where it is: `inputs[3]`, `inputs[3].input`, `options.directory`, `input`, `directory`; `data.size`: `{ bytes, maxBytes }`; §9.2); a refused folder, from the engine's own check on the system it runs on (`data.field`: `directory` for the add's, a queue's, or a job's folder, `storage.default_dir` for the download folder, `categories.builtin` or `categories.user` for a category's, with `data.path` as for any category; `data.rule`: `{ name: "notAbsolute" }`, `{ name: "notFound" }`, `{ name: "notADirectory" }`, or `{ name: "notWritable" }`; a client words it from the rule alone, never from the message; a folder too long stays `data.size`; `backupDisk` and `notPrivateCapable` join the rules when the engine refuses for them); a folder inside a torrent's tree (`data.field`: `directory`, with `data.jobId` naming the torrent; `data.path`: `options.directory`, or `inputs[1]` for a row whose category chose its folder, as for a folder too long) |
| 1105 | `too_large`           | `job.input`'s link is longer than the frame limit, so the reply would not fit in a message (`data.field` `input`, `data.max` the frame limit in bytes); only a link stored before links were bounded can be this long |
| 1201 | `unsupported_locator` | No adapter handles the input; or its host is an unspecified address (`0.0.0.0`, `::`, `::ffff:0.0.0.0`), which names no host (`data.rule` `{ "name": "unspecifiedAddress" }`, §12.3); or it names, or could reach, a file on another machine: a UNC path in either slash, any device or NT object path other than a verbatim one on a local drive's root, `\\?\X:\` with backslashes and no `.` or `..` segment (so `\\.\`, `//?/`, `\??\`, `\\?\UNC\` and `\\?\GLOBALROOT\` are refused), a `file:` URL with a host other than `localhost` or one the URL parser refuses (a port or a login), or a path on a drive the system does not call local, a mapped network drive or one it cannot place (`data.rule` `{ "name": "networkPath" }`, `data.path` the link's place in the params; refused by every call that takes a link before anything opens it, #464); or a download folder on another machine, by the same check, named by a connection other than `admin` (`job.add` and `job.previewNames` at `options.directory`, `job.update`, `queue.create` and `queue.update` at `directory`, rule `networkPath`). Only an `admin` connection, the app's own window or the CLI, may choose such a folder, and settings and queues keep theirs; a folder a file or page supplies reaches the engine only through such a call, and a plugin names none (its `add-job` is refused), #511. `fs.freeSpace` never measures such a folder: it answers `{ "freeBytes": null, "reason": "networkPath" }` without opening anything. A saved job whose link the check refuses, as a row stored before #464 can hold, fails as the engine starts, and again whenever it runs, as `no_source` / `network_path`, never opened (#511) |
| 1301 | `storage`             | Target not writable or out of space (`data.storage`: `no_space`, `permission_denied`, `not_found`, `already_exists`, `is_folder`, `not_a_directory`, `unknown_part`, `part_linked`, `not_empty`, `io`, `other`; the store names SQLite's `SQLITE_FULL` `no_space` and `SQLITE_IOERR*` `io`; a change the store has no room for is `no_space` with `data.volume`, the data folder's volume, when it was read); request options the credential store could not keep (`data.error.kind` `storage`, `data.error.detail`: `credentials_unavailable` when the store is locked, refused, or missing; `credentials_unreadable` when the store holds the key in a form it cannot hand back, such as two matching entries or one that is not text, or the key is malformed); a database that fails while the key is looked up is `internal` |
| 1401 | `plugin`              | Plugin fault, rejected package, or a refusal of the plugin's own (`on-settings-changed`, `on-action`, or `ui.options` returning an error; the plugin's words are `message`, `data.pluginId` names it) |
| 1402 | `capability_denied`   | Plugin lacks a required capability                   |
| 1501 | `busy`                | Engine is shutting down or migrating                 |
| 1502 | `superseded`          | A newer call of the same kind on the connection replaced this one before it ran (`job.previewNames`) |
| 1503 | `connections_in_use`  | `job.probe` sent nothing: every connection the host's or the global limit allows stayed in use for 5 seconds on the engine's clock (`data.limit`: `host` or `global`) |
| 1504 | `host_busy`           | `job.probe` sent nothing: the host is quiet after a `Retry-After` until `data.retryAt` |

A failed job carries `error { kind, message, detail?, challenge?, source_id? }` with one of:
`network`, `http_status`, `tls`, `auth_required`, `link_expired`,
`remote_changed`, `no_source`, `checksum_mismatch`, `storage`,
`signature_invalid`, `post_process`, `archive_password`,
`archive_incomplete`, `scan_rejected`, `plugin_fault`, `host_key_unknown`,
`file_exists` (a file has the job's name under `skip` or `fail`),
`internal` (Bitwire itself failed: a bug, or damage to its own records,
such as a swarm job the core built that does not fit its torrent; never
retried, and never what a plugin reports).
`detail` says what the failure was beyond its kind, when the engine could
tell: `unresolved_host`, `proxy_unreachable` (for `network`: the job's
proxy could not be reached, or sent nothing for `connections.read_timeout`),
`proxy_not_set` (for `network`: the manual proxy has no host or port, so
nothing that would use it connects),
`proxy_refused` (for `network`: the proxy would not connect to the target,
or answered with something other than its protocol or past its 16 KiB
header bound; on plain `http` its own `403` or `5xx` reads as the
target's, §12.3), `proxy` (for `tls`: TLS failed with the `https` proxy,
not with the target),
`untrusted_certificate`, `revoked_certificate` (for `tls`: the authority
that issued the certificate withdrew it; no host in `tls.insecure_hosts`
overrides it, §12.3), `revocation_unknown` (for `tls`: the system's own
verifier failed the certificate because it couldn't tell whether it was
withdrawn; Bitwire adds no such check of its own), `network_path` (for `no_source`: the saved link
names a file on another machine, which the job never opens, #511), for
`file_exists` the
policy that kept the file (`conflict_skip`, `conflict_fail`) or a folder
with the name (`folder_in_the_way`), and for `storage`,
`credentials_unavailable` (the credential store was locked, refused, or
missing; **Retry** runs the job once it is available) or
`credentials_unreadable` (the request-context key is missing or malformed,
the store holds it in a form it cannot hand back, which unlocking does not
change, or the job's saved context does not open with it). Neither is
`auth_required`, which means the server asked for a sign-in; its `detail`
is `sign_in_needed` (no credentials, or none of a scheme offered),
`sign_in_not_sent` (credentials the job may not send to the origin that
asked: not their link's, or `http` without `allowUnencrypted`),
`sign_in_rejected` (the server refused those sent), or
`proxy_sign_in_needed` (a `407`), and `challenge { origin, schemes,
realm? }` says how the server asked: the origin that asked, `basic`,
`digest`, `bearer` in its order, and its realm as text to show, at most
128 characters, cleaned by the rule for invisible characters (§12.3)
before and after that cut (`AuthChallenge::shown_realm`). The job stores both with
its failure.

### 9.4 Events

Events are JSON-RPC notifications whose method is the event name and whose
params carry a per-subscription sequence number. The engine pushes coalesced
deltas rather than full snapshots:

- `job.progress` — batched every 250 ms per subscriber (configurable 100 ms–2 s),
  containing only changed jobs.
- `job.added`, `job.removed`, `job.state`, `job.updated`, `queue.changed`,
  `settings.changed`, `plugin.changed`.
- `engine.limits` `{ seq, download? }`: the engine's download limit in
  effect, in bytes per second (absent is unlimited), sent only when it
  changes: by `engine.setLimits`, `settings.patch` or `settings.reset`, and
  by auto mode once it exists (v1.0).
- `job.state` `{ seq, id, name, previous, current, error?, lastError?, job? }`: one
  change of a job's state. `previous` and `current` are the states the
  change left and entered, `name` is the job's display name at the change,
  and `error` (kind, detail, message) is what the change recorded about the
  failure, present exactly when `current` is `failed`; `lastError`, of the
  same shape, is the failure the job waits to retry, present exactly when
  `current` is `waiting` with a retry time after a failed attempt
  ([§5.1](#51-job-state-machine)); all are taken from
  the change itself, never from the job at send time. Each change is told
  once, in the order it happened, and each `previous` is the `current` of
  the change before it, so a subscriber that is slow to be told is told
  every change, none twice. `job` is the latest view of the job, as it is
  when the event is sent and not as it was at the change (it may show a
  later state, a retry for example); it is absent when the job is gone by
  then. A client acts on `name`, `previous`, `current`, `error` and
  `lastError`, never
  on the state of `job`, and never reads a failure from it, so the shell
  alerts a completion or failure even when the job is gone. A subscriber
  that falls too far behind gets `events.resync`, so it never infers a gap
  from the chain.
- `job.updated` `{ seq, job, hasMoved }`: the job after the change, and
  whether the change put it in another queue or category (`job.move` to
  another queue, a removed queue's jobs going to the default queue, a
  category set by hand, a new name that the rules sort into another
  category, a category the first probe's media type or suggested name
  sorts the job into, a removed category's jobs sorted again; a job that
  Undo brings back is `job.added`). A reorder, a new name
  that keeps the category, a link's login moved to the job's request
  context, and a file marked replaced leave it false. The event carries
  the job as it is and not where it was, so `hasMoved` is what tells a
  client that holds no jobs whether a count changed.
- The sidebar's counts (`job.counts`) change on `job.added` and
  `job.removed` (always), on `job.updated` when `hasMoved` is true, and on
  `job.state` when the job's state is in another sidebar group than its
  `previous` (the groups are FEATURES §5 "Sidebar", and
  `api/sidebar-groups.json` holds them for the tests of the engine and the
  window), so `starting` to `active` changes none. A client reads
  `job.counts` again only after those, once they pause for 150 ms and at
  the latest 1 s after the first, and after `events.resync` and the
  engine's return: the store holds one connection, so each read makes
  every writer wait (§9.2). `job.progress`, `queue.changed`,
  `engine.limits`, `plugin.changed`, and a `job.updated` that did not move
  a job change no count. No `counts.changed` event exists: the events
  above already say when to read, and a notification would cost every
  subscriber for what only the sidebar needs.
- `view.changed { view, base, version, total, outsideCount, ops, jobs,
  selection? }` and `view.reset { view, version, total, outsideCount,
  offset, ids, jobs, selection }` keep a view's window current (not built
  yet; ADR-0013).
  - One actor per view subscribes to domain events before it reads its
    snapshot. It reads the snapshot in rounds of 4,000 index entries,
    yielding the store between rounds (whole rows, each round's
    kept as keys as it is read; measured at 100,000 jobs in #467: about
    420 ms total, and a write's p99 of about 550 ms while 32 views
    rebuild at once, so `list_job_facts` and a read-only store
    connection are not needed).
    A job a later round meets again keeps that later read; one whose key
    moved behind the cursor comes by its event. Four views at most read
    whole at once, on turns the engine alone makes and every view shares;
    the rest wait their turn. A view waiting its turn takes the events
    that come and drops them, a loss among them too, since the read that
    follows covers them; it takes events in, and counts a loss, from the
    read's first round on, and reads the selected jobs it does not match
    again after it. So a view reads whole once per turn, however long it
    waits. It applies an event about a job by reading the job as it is now
    and testing it against the query, so applying one twice changes
    nothing; it names the store at most 500 jobs at a time (#471), its own
    ids too, and past 10,000 jobs touched at once it reads the view whole
    and sends `view.reset` instead.
  - A sort by speed or connections reads the engine's latest measure of
    each job; a job not measured yet (all of them until #466) sorts after
    every measured one, in either direction.
  - It writes its replies and its notifications to the connection in one
    sequence. A reply carries the version it reflects, each `view.changed`
    has `version` = `base` + 1, and a client applies one only when `base`
    is its version.
  - `ops` are `insert { at, id }`, `remove { at }`, and `move { from, to }`,
    each against the list as the previous op left it. Positions count the
    outside rows first, then the members. `jobs` are the jobs
    that entered the window, and those in it before and after that
    changed, moved or not (each job once); a change that moved nothing but
    changed rows in the window is sent with no `ops`, and a change that
    touched nothing shown is not sent, except a change to the selection's
    totals, which is sent with no rows, at most once a second when only
    bytes changed (A-118).
  - Changes are sent at most every 100 ms on the engine clock, and a flood
    of events holds none back: the actor takes in at most 256 in a row
    before it sends what is due. A request waits for the events before it,
    so a steady flood holds it up to the event channel's 1,024. More than
    1,000 ops, a full outbound queue that would need more, or the actor's
    own lag on the event channel sends `view.reset` instead, so no change
    is lost without a reset.
  - While the connection's queue is full, the actor goes on applying
    events and holds what it could not send; requests wait, up to 16 a
    view (one more is `busy`), and are answered in order once it has room.
    A read of the store that fails while applying events counts as that
    lag, tried again after 100 ms, then a wait that doubles up to 30 s,
    cut by up to half at random; the engine logs a run of failures once
    as it begins and once as it ends. A request during such a run is
    answered on the view as it is, and does not try sooner. A request
    whose read fails is answered with the store's error; a `view.window`
    whose jobs cannot be read is then sent as a `view.reset` over the new
    window. A reset lands its window as `view.window` does, ending at the
    last row.
  - A request is answered after the events that arrived before it are
    applied, and after the change they made is sent, so its reply carries
    the version it describes. A change it closes (`view.window`) or causes
    (`view.update`) is sent before its reply too. A row the client already
    holds as it is, such as one only a job's speed changed, is not sent
    again. A select whose reads lose more than 10,000 touched jobs twice
    is answered with the second pass's totals, which the next change, at
    most 100 ms on, makes exact.
  - The view ends when its connection does, or its handle is closed. The
    close comes before anything else, even while the connection's queue
    is full or the view waits its turn to read whole, which it then gives
    up: nothing is sent after it, the requests still queued are not
    served, and what it held is dropped. An actor that panics ends its
    view, so a later request is told it ended, and the engine logs one
    line that names nothing of the view.
- Subscribers declare filters (queue, job ids, event kinds). A slow
  subscriber's buffer is bounded (1,024 events); on overflow it receives
  `events.resync` and must re-fetch with `job.list`; a view is kept current by its own
  `view.reset` instead and needs no re-fetch. So a burst, such as
  the 10,000 `job.added` of one `job.add`, holds at most those 1,024
  events and the connection's 256 waiting messages for a subscriber that
  is not reading; its feed then sends `events.resync` and goes on with the
  1,024 it still holds. The window's list reads its view again on
  `events.resync`. A notification too large for one message is sent as
  `events.resync` too.
- The Rust client (`bw-rpc-client`) reads replies and notifications on one
  task and queues at most 1,024 notifications. Once the queue is full it
  stops reading the connection until the consumer takes one, so a stalled
  consumer slows the engine's writes and the engine's bound above applies.
  Replies do not flow past a full queue: a call that waits while it is
  full, on that connection, closes it, and the call and every later one
  fail (`Protocol`) instead of waiting; the consumer still reads the queued
  notifications, then the same failure. A connection that carries events
  keeps reading them, or makes its calls on another connection.

### 9.5 Remote mode and aria2 shim (v0.4)

- One HTTPS listener (`remote.listen`, off by default) serves the WebSocket
  API at `/rpc`, the web UI at `/`, the aria2 shim at `/jsonrpc`, and
  `/metrics` (Prometheus, `read` token).
- TLS uses a user-supplied certificate or a self-signed one generated on first
  enable. Native clients pin its fingerprint during pairing; browsers show
  their standard warning until the user supplies a trusted certificate.
- Pairing: `token.create` returns a token and a QR payload (address,
  certificate fingerprint, token). Tokens are stored hashed; five failed
  authentications per minute per address are throttled.
- The web UI signs in at `POST /session` with a token; the engine answers
  with an `HttpOnly`, `Secure`, `SameSite=Strict` cookie bound to that token
  (browser session, or 30 days when remembered) and the WebSocket
  authenticates with it. Revoking the token ends its sessions.
- Requests must carry an allowlisted `Origin` and `Host` (blocks cross-site
  and DNS-rebinding use).
- The shim maps `aria2.addUri`, `addTorrent`, `addMetalink`, `remove`,
  `forceRemove`, `pause`, `forcePause`, `pauseAll`, `unpause`, `unpauseAll`,
  `tellStatus`, `tellActive`, `tellWaiting`, `tellStopped`, `getFiles`,
  `getGlobalStat`, `getVersion`, `getOption`, `changeOption`,
  `getGlobalOption`, `changeGlobalOption`, `purgeDownloadResult`,
  `removeDownloadResult`, `system.multicall`, and `system.listMethods` onto
  the RPC API, plus the `aria2.onDownload*` notifications over WebSocket.
  `token:<secret>` is a Bitwire token; GIDs are the jobs' `gid`. Unknown
  options are accepted and ignored.

## 10. Clients

### 10.1 Desktop (Tauri 2)

- Rust shell: tray/menu bar, global shortcut, OS integration (file reveal,
  open, drag-out), auto-update (Tauri updater plugin), single instance, deep
  links `bitwire://add?url=...` (always confirmed in the add dialog, never
  started silently).
- Windows: `main`, `settings`, and `add`, the add dialog on its own while the
  main window is hidden. All three load the one front end and choose their
  screen by window label. The shell's own file-drop handler is off, so links
  and text dropped on a window reach the page as ordinary drops; files and
  links dropped on the macOS Dock icon arrive as the app's `Opened` event.
- Start: the main window is created hidden (`visible: false` in
  `tauri.conf.json`), and one shell function first shows it. On a start
  that is not `--hidden`, that first showing waits for the page to load, so
  the window shows its page rather than a blank one, unless the page takes
  over 10 s (it then shows anyway) or something asks for the window first.
  A request that comes earlier (a second start, the tray, the Dock icon, a
  notification) shows the window at once, and the first showing then does
  nothing. One that comes before the window exists asks the first showing
  for the window, which shows it once the page has loaded, on a `--hidden`
  start too. The first showing shows and focuses the window, with the
  activation token the start took from its environment on Linux, and asks
  for no attention. It runs on the main thread, in one step with the end of
  the first showing, as a second start's showing does, and while it is due
  the main window counts as open for the macOS Dock icon, so a normal start
  never hides it. A start with `--hidden` hides the Dock icon at setup and
  keeps the window hidden in the tray; its page load plays no part.
  A window hidden in the tray, by a `--hidden` start or by the person
  closing it, never stays so with no tray host to bring it back. The shell
  follows the tray host for as long as it runs: whenever the window is
  hidden there and no host is there, or the host goes, the window shows
  10 s later unless a host is there by then, and once shown, nothing the
  host does hides it. A `--hidden` start asks the host at setup within
  those 10 s, so a host that does not answer counts as none, and a login
  start whose desktop's tray host is not up yet waits for it. On Linux a
  host is there only while the session bus's `org.kde.StatusNotifierWatcher`
  answers that `IsStatusNotifierHostRegistered` is true: the shell asks
  again whenever the watcher's name changes owner and whenever the watcher
  signals `StatusNotifierHostRegistered`, `StatusNotifierHostUnregistered`
  or a `PropertiesChanged` of its own, and listens for no other signal; the
  answer decides, never the signal. The watcher losing its owner, a
  question not answered within 5 s, and the shell's watch of the bus
  ending, however it ends, each count as no host; the watch does not start
  again. Elsewhere the system tray or menu bar is always there, and never
  counts as gone. On every system, a tray icon that can't be built at
  setup (on Linux, with no session bus) makes the whole run one with no
  host, whatever the host answers: the shell writes one line, asks the
  host nothing, and the start goes on. The window coming back is the
  start's first showing while it has not shown since a `--hidden` start,
  and otherwise writes
  `trigger=tray_lost`; either way it asks for no attention. The shell
  decides that the wait is over and brings the window back in one step on
  the main thread, so a show or hide by the person cannot come between the
  two. On macOS, with *Always show in Dock* on, a `--hidden` start hides
  the Dock icon at setup and the page shows it again when it applies its
  settings, since the shell cannot read a client setting before the page
  loads. A
  link or file opened before the first showing (on macOS, one the start
  was opened with) waits for it and opens in the main window's add dialog.
  One opened while a `--hidden` start keeps the window hidden makes the
  window first show, then its add dialog: at once once the page has
  loaded, else when it loads, within 10 s. The tray's **Add…**, with no
  text, does the same; when the page was already listening it hears that
  request twice, which opens the dialog it already shows. Once the window
  has shown, a link, a file or **Add…** while it is hidden in the tray
  opens the add dialog in a window of its own. `--hidden` counts only
  exactly, after the program and before a `--` argument, and a first start
  whose arguments also give a link or file to open shows the window
  (`launch::is_hidden_first_start`). One whose only files are on another
  host opens nothing, so it stays hidden, and the window takes their names
  once it is first shown. A second start ignores `--hidden`: the running
  instance takes it out, as it does the token, so it is never taken as a
  link or file, and the start shows the window or opens its links and files
  as any second start does, on the main thread. Its files on another host
  are told to the main window while the first showing is still to come.
- Launch at login (FEATURES F-5.1 *Startup*): the system's own login item,
  with no setting and no copy, so a change made in the system's settings
  shows. The port's `status()` reads it each time it is asked: `off`, `on`,
  or `needsApproval`. The shell's `system_view` command answers the Settings
  view's `system` part, `{ launchAtLogin: { state } }`, read afresh each
  time the view is built, with the typed refusal in place of `{ state }`
  when the item cannot be read. `set_launch_at_login { isOn }` changes it
  and answers the state read back, and `open_login_items` opens the
  system's Login Items settings, which only macOS has (`unavailable`
  elsewhere). Not yet: no window calls them; the Settings row and the
  welcome flow's step come with W5 (FEATURES F-5.1).
  `bw-integrate` builds each system's item over a small port (the autostart
  files, the registry values, the service), so its rules are tested on
  every system; the system calls under the ports are thin. A refusal writes
  nothing and is typed: `{ kind }` with `appImageUnknown`,
  `unwritablePath`, `unavailable`, `keptOff`, or `failed` with its
  `operation` (`read`, `write`, `remove`, `findProgram`) and the system's
  `reason`, which names no path. The window words it.
  - A debug build has its own item, so it never takes over the installed
    app's: `Bitwire (dev)` where a name shows and as the `Run` value,
    `bitwire-dev.desktop`, and on macOS the bundle id with `.dev`. The
    shell's `names` makes that choice on every system, and is tested.
  - At start, an item that is on is rewritten only when the program it
    names no longer exists (an AppImage moved, an update installed
    elsewhere): `fs::exists` answers `Ok(false)`. A stat error is not
    "gone", and keeps it. One naming another copy that exists is left
    alone, so a stray copy started once does not take over the person's
    item; the shell writes `bitwire: info login_item.refresh
    outcome=rewritten` or `outcome=other_copy`, and on a failure `bitwire:
    warn login_item.refresh outcome=failed kind=<kind>` (`kept_off`,
    `failed`, …), each naming no path and no reason: a fixed text written
    through `logged` (F-7.3). An item whose program
    cannot be read back (not quoted as Bitwire writes it) is left alone, and
    a start with no item writes none.
  - Windows, blocked: a nonzero `DisableCurrentUserRun` under
    `HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer`
    (the "Do not process the legacy run list" policy) reads `blocked`,
    as does an odd `StartupApproved` mark when opening the
    `StartupApproved\Run` key for writing fails. Both are read without
    writing.
  - The program the item names is the running one. After a package
    upgrade Linux gives it as `<path> (deleted)`. A path that ends so is
    first taken as given, since a real file can bear that name; only when
    nothing is at it is the suffix taken off, naming the upgraded program
    in the same place. Whichever path is named must be a program this user
    may run (a regular file, not a link, executable, owned by the user or
    root); otherwise turning it on is refused, `failed` with `findProgram`
    (A-150).
  - Linux: an XDG autostart entry, `bitwire.desktop` in
    `$XDG_CONFIG_HOME/autostart` (`~/.config/autostart` when that is unset,
    empty, or relative; no item with no absolute `$HOME` either), written
    under a hidden name, synced, and renamed over the old one. Whatever is
    at the hidden name goes first, and the file there is made new, so a
    link planted at it is never followed. Its `Exec`
    is the program, quoted as one argument by the Desktop Entry rules, then
    `--hidden`. Run from an AppImage (the package type the bundler marks in
    the program, or a program under `<temp>/.mount_*`), it names
    `$APPIMAGE`, never the program in the mount, which is gone once it is
    unmounted. With `$APPIMAGE` unset, empty, relative, or inside the
    mount, turning it on is refused with `appImageUnknown`. `$APPIMAGE`
    alone makes no AppImage, since a program an AppImage starts inherits
    it; `bw-integrate` decides
    that, from what the shell gathers. An entry a desktop turned off
    (`Hidden=true`, `X-GNOME-Autostart-enabled=false`) reads `off`. deb and
    rpm leave the entry on removal: one naming a missing program does
    nothing. Flatpak and Snap are out of scope: inside either sandbox the
    entry would land in the app's private config and never run.
  - Windows: the value named for the product (`Bitwire`) under
    `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, holding
    `"<program>" --hidden`. Only `HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)`
    means no such key or value; every other error is an error, never `off`.
    Task Manager's Startup apps page turns an item off with a value of the
    same name under `…\Explorer\StartupApproved\Run` whose first byte is
    odd (from third-party descriptions, not Microsoft's documentation;
    unverified, TODO); that reads `off`, and is the person's own choice.
    Turning the item on here writes the `Run` value and removes that mark,
    when there is one. When Windows refuses the removal (a policy, say) and
    the item then reads `off`, the answer is `keptOff`: the `Run` value
    stays, so Task Manager lists the item for the person to turn on there.
    A refused removal of a mark that runs the item is no failure. Turning
    it off removes the value, then the mark, when there is one; with the
    value gone the item is off, so a mark Windows keeps changes nothing.
    The status has three states, not a fourth `blocked` (P-110). The mark
    itself is read, and reads `off`; what a read cannot prove is whether
    removing it would be refused, and nothing here probes by writing. Two
    reads that write nothing could suggest it, a write-access open of
    `StartupApproved\Run` and the `DisableCurrentUserRun` policy, but
    neither is used, and neither has run on Windows. So a refusal shows
    only as `keptOff` right after the attempt, and a later read gives plain
    `off`. The NSIS uninstaller removes the
    `Run` value unless it runs for an update, and the MSI removes it on
    removal but not in an upgrade (`windows/login_item.wxs`, a deferred
    `reg.exe delete` run as the user, with a component of its own so the
    fragment is linked through `componentRefs`, as `notifications.wxs` is).
  - macOS: a launch agent bundled with the app,
    `Contents/Library/LaunchAgents/<bundle id>.login.plist`, registered
    through `SMAppService.agent(plistName:)` (macOS 13 and later, NFR-C1).
    Its `BundleProgram` names the app's executable inside the bundle, with
    `ProgramArguments` [that executable, `--hidden`], `RunAtLoad` true,
    `KeepAlive` false, and `AssociatedBundleIdentifiers` [the bundle id],
    so a login start keeps the window hidden (A-73). System Settings lists
    it under General → Login Items → Allow in the Background. The status
    maps `enabled` to `on`, `requiresApproval` (also what turning it off in
    Login Items gives) to `needsApproval`, and `notRegistered` and
    `notFound` to `off`. Turning it on registers whatever the status, so a
    person who turned it off in Login Items is asked again. Registering an
    item already registered, or removing one that is not, is no failure.
    The service's error carries the `NSError`'s domain and code only, never
    a description, which could name the bundle's path (A-150). A
    moved app leaves nothing to rewrite, as `BundleProgram` is relative to
    the bundle. Not yet: these rules are built against a fake, but the
    binding, the plist and its two lock entries come in the change stacked
    on this one; until then the shell answers `unavailable`. The bundle
    sets no `minimumSystemVersion` yet, so that change also gives macOS
    below 13 its `unavailable`, or raises the bundle's minimum to 13.
- Bringing an open window forward (FEATURES F-5.1 *Settings*): the main,
  settings, and standalone add windows go through one activator. A request
  from inside the app, which holds focus (`⌘,` / `Ctrl+,`, the command
  palette, the macOS app menu), gives the window focus with Tauri's
  `set_focus` and asks for nothing. From outside, on Linux, it calls GTK's
  `present` on the window, on the main thread, after `set_startup_id` with
  the activation token of the input that asked when there is one; GTK turns
  that into an `xdg-activation` request on Wayland and into startup
  notification on X11. The packages' desktop entry carries
  `StartupNotify=true` (`linux/bitwire.desktop`, the deb's and rpm's
  `desktopTemplate`; the AppImage takes the deb's), without which the
  launcher gives no token. On Linux the first statement of `run`, before
  Tauri's generated context starts and joins its own thread, reads
  `XDG_ACTIVATION_TOKEN`, else `DESKTOP_STARTUP_ID`, and removes each that
  is set, empty or not, so nothing the shell starts (the engine, a browser,
  a viewer) inherits a spent token. The read comes from
  `/proc/self/environ`, a snapshot taken at exec, so a library
  constructor that unsets `DESKTOP_STARTUP_ID` before `main` cannot hide
  it; if `/proc` is unreadable, the live environment is read instead.
  That is the crate's one `unsafe` call
  (`take_activation_token`, whose contract is that no other thread is
  alive; Linux debug builds assert `/proc/self/task` has one entry). GTK
  3.24 (`gdk/gdk.c`, the gtk-3-24 branch) copies `DESKTOP_STARTUP_ID` in
  the library constructor `stash_startup_id` before `main`, and unsets it
  only in `gdk_get_desktop_startup_id`, which
  `gdk_wayland_display_make_default` and `gdk_x11_display_make_default`
  call when GTK opens its display, after this read. When GTK is built with
  constructors (`GDK_USE_CONSTRUCTORS`, as with GCC and Clang), that
  function returns the copy without reading the environment again, so GDK
  keeps the id on its display. On Wayland it uses that id as its
  `xdg_activation_v1` token when the window is focused or presented
  (`gdk_wayland_window_focus`, `gdk_wayland_window_set_startup_id`), not
  when it is mapped. GTK 3.24 never reads `XDG_ACTIVATION_TOKEN`. The test target
  `start_environment` (Linux only, without libtest, since its threads would
  break the take's contract) holds this. It re-runs itself with the
  variables set and takes the token as each process's first statement. It
  checks that GDK is loaded and has no default display yet, that
  `DESKTOP_STARTUP_ID` alone gives a token, and that `env` started from it
  sees neither variable. It loads GTK's libraries but not WebKitGTK's, so
  its one-thread check does not stand for a debug start of the app. A token is opaque: 1 to 1,024 bytes of
  UTF-8 with no control character (U+0000–001F, U+007F, U+0080–009F), and
  nothing else is checked, since GNOME's startup ids carry the launcher
  entry's name, which may hold spaces and letters outside ASCII. An empty
  value counts as none given; anything else that is not a token is
  refused. The single-instance plugin passes on only the arguments and the
  working folder, so a second start with a token makes the plugin's own
  `ExecuteCallback` call on the session bus itself
  (tauri-plugin-single-instance, pinned to the version whose name and path
  it copies), with `--activation-token=<token>` added to its arguments as
  one element; if that call fails or is not answered in 2 s, the plugin's
  own call follows, without the token. An answer ready as the 2 s run out
  is taken. One that comes after them may still reach the running
  instance, which then raises the window twice, first with the token. Only
  the process that refused a token says `rejected`. A start whose own
  variable holds a refused token writes `bitwire: debug window.start
  token=rejected` to stderr before it hands over, since a second start ends
  in the plugin's `exit(0)`, which runs no destructors; a buffered writer
  must flush it first. The line has no `window` field, because the start
  has no window yet. It hands nothing over, so the running instance's
  line for it says `token=false`. The running instance takes every argument that
  starts with `--activation-token=` out before anything reads the
  arguments, so it is never logged or taken as a link. It takes the last
  token among them, since the hand-over appends its own after any typed
  one, and a value that starts with `--` is a token like any other. Every
  other argument passes on unchanged and in order. A request from outside
  the app with no token (the tray, whose StatusNotifierItem calls reach the
  shell through `tray-icon` without one; a notification; a second start
  without one, or with a refused one) also asks for attention; the start's
  own first showing of the main window, and the window coming back from the
  tray with no tray host, ask for none. Each time it checks
  focus, clears the window's urgency hint and sets it again, as one step on
  the main thread, and asks for nothing if the window already has focus.
  On X11 it sets the hint again; whether the window manager announces it
  again, with the clear and the set in one main-loop turn, is not verified
  (X11 not run). GTK 3.24's Wayland backend has
  no hint, and on GNOME Wayland the desktop shows its own "is ready" notice
  on each refused raise (seen three times in a row, QA-APP-15). A window
  raised with a token that is not active 500 ms later asks for attention
  the same way, off the async workers. Where GTK cannot be asked about the
  window, the ask fails: the line says `has_urgency_hint=false`, and the
  late check writes that it can't ask. Gaining focus clears the hint. On
  macOS and Windows the window takes focus and asks for nothing, so the
  line says `has_urgency_hint=false`. Each attempt writes one line
  to the shell's log file, `bitwire: debug window.raise` followed by:
  - `window` (its label);
  - `trigger` (`start` for this start's own first showing of the main
    window, `second_instance`, `tray`, `menu` for an in-app command: a menu
    item or a button in Bitwire's own windows, `shortcut`, `notification`,
    `dock`, or `tray_lost` for the window coming back from the tray with no
    tray host);
  - `token` (`true` when one came; `rejected` when the arguments carried
    one that this process refused; `false` when none came or it was empty,
    including when a second start refused its own and handed nothing over;
    never its value);
  - `active` (each open window's label and whether it is active);
  - `has_urgency_hint` (whether the attempt asked for attention);
  - `transient_for` (the parent's label, `other`, or `none`; `unknown`
    where only GTK can tell, `error` where asking GTK failed);
  - `outcome` (`ok` or `failed`, of the present or focus call).

  When the 500 ms check asks for attention it writes
  `bitwire: info window.attention window=<label> trigger=<trigger>
  reason=no_focus_after_500ms` to the same log file; it writes nothing when
  the window is active by then. No line names a path, a link, or a token.
- A start's arguments (FEATURES F-1.3): Linux and Windows hand the links and
  files a person opens with Bitwire (**Open with**, a double-click) to the
  app as arguments, as `bitwire-desktop <link-or-path>...`, with no flag;
  macOS sends them as the `Opened` event instead, the same event as a drop
  on the Dock icon, so there they follow *Skip the add dialog* as a drop
  does. No deep-link plugin is in the tree, so the shell reads them itself
  (`opened::arguments`, a pure function tested on every system), on a first
  start and on a second start that the single-instance plugin, or the
  hand-over above, passes on. The program's own path, first, is skipped. Up
  to a bare `--`, every argument that starts with `--` is the shell's own
  (`--activation-token=`, `--qa-webdriver-port`, and any flag added later)
  and is never a link or a path; the bare `--` goes, and what follows it is
  taken by the rules below. An argument over 32 KiB, or holding U+FFFD (a
  name that was not Unicode), is ignored. No text of a path that isn't
  valid text is ever made (#617): the shell reads its own arguments with
  `OsString::into_string`, and one that isn't valid text stands as
  `opened::NOT_UNICODE`, U+FFFD alone. The single-instance plugin (2.5.5)
  rewrites a second start's arguments and working folder lossily on every
  system, so there U+FFFD is the only sign left; one rule
  (`opened::unreadable_count`) counts each given argument holding it, the
  shell's own flags aside, and a genuine U+FFFD in a name counts too. When
  the working folder holds U+FFFD, each relative argument stands as the
  marker (`opened::against_folder`), as it would name a file below that
  folder; absolute paths and links go on. A `file:` link whose path decodes
  to bytes that aren't UTF-8 (a drop, or a link argument; on Unix, since
  Windows refuses the URL) counts the same. Each start or drop with any
  pushes its count to the `Refusals` store, emits `start-not-unicode` to
  the window the person sees, and that window takes the counts with
  `take_start_not_unicode` while it is shown: one P-151 toast per count;
  with nothing else to open, no add dialog opens. The folder and file
  pickers (`choose_folder`, `choose_plugin_package`) answer `{kind:
  "chosen", path}` or `{kind: "not_unicode"}` (`picked::Picked`), never a
  rewritten path; logs may still use `display()`. A network location is refused in
  every spelling (`opened::is_network_location`, which asks the engine's
  own rule, `bw_core::locator::check_local`), so no argument, and no
  line of a list one names, makes the shell reach another host:
  `\\server\share`, `\\?\UNC\`, a device or volume path, a `file:` URL
  naming a host other than `localhost`, and a drive the system reports as
  remote or whose type it can't tell (`GetDriveTypeW`, behind a seam the
  tests fake). On Windows, a name it reads as a device in any folder (`CON`,
  `PRN`, `AUX`, `NUL`, `COM0`–`COM9`, `LPT0`–`LPT9`, the superscript digits,
  `CONIN$`, `CONOUT$`; any case, any extension, trailing dots and spaces),
  and a name with a colon anywhere (a stream, or `NUL:.txt`), is refused
  before anything opens it (`opened::is_windows_refused_name`, whose tests
  run on every system); on Linux and macOS those are ordinary names, so
  `aux.torrent` opens. An absolute path becomes its `file:` URL,
  anything else with a scheme of two letters or more stays as it is (`C:foo`
  is a drive-relative name), and anything else (a relative path, `~`, a
  pattern, a variable) is left out: nothing is expanded, resolved against
  the working folder, or run. The URLs then go through `opened::start_text`,
  which reads them as a drop on the Dock icon does: a list (`.txt`, `.text`,
  `.list`, `.urls`) is read up to 1 MiB, opened without waiting and without
  becoming the shell's terminal (`O_NONBLOCK | O_NOCTTY` on Unix), and read
  only if the open file is a regular one (on Windows, also a disk file by
  `GetFileType`, failing closed), so a pipe or a device goes in as its path;
  any other file goes in as its path. A list's lines are read as the dialog
  reads them, through one `list_lines` that gives both the lines the rule
  judges and the rows the dialog gets: a leading byte-order mark goes, and
  each line is trimmed of what the dialog's `trim` removes, U+FEFF
  included. Those on another host are dropped by the same rule, each drive
  letter asked about once per start; the engine refuses such a path from
  any source as well (#497: `unsupported_locator`, rule `networkPath`),
  so one typed into the dialog fails its row. One start gives at most 1
  MiB in all: the argument that would pass it is read and dropped, and
  every one after is left out unread. One line gives how many arguments
  were left out, and another how many links of the lists read were left out
  as not on this computer's own drives ("left out of an opened list: {n}
  links to files not on this computer's own drives", "a dropped list" for a
  drop; P-160), each a count and nothing else. A file on another host given as an argument opens
  nothing; its own last component (never the host, the share or a folder)
  waits in `refusals::Refusals`, and the shell tells the window the person
  sees with the `start-refused` event: the add dialog's own window when the
  dialog opens there, else the main window. A window takes the names
  (`take_start_refusals`) only while it is shown: as it starts, when told,
  and each time it is shown, so one hidden, minimized or not made yet leaves
  them waiting. The main window takes them once its frame shows (after the
  engine's settings answer, or on Start failed), before the job list,
  but not during the welcome flow. Each name gives one info toast,
  cleaned by the rule for invisible characters and cut at 255 characters
  with `…`; a toast without an action never pushes out one with an
  action, and waits for room instead. No log line names it.
  The text waits in `add::Pending` marked as a start's (`take_add_text`
  returns `{ text, isFromStart }`), and the window always opens the dialog
  with it, even with *Skip the add dialog* on, since another program chose
  it; a drop on the Dock icon still follows that setting. A second start
  with something to open opens the add dialog with it where F-5.1 says, and
  brings that window, a new standalone one included, forward with the
  start's activation token; with nothing, it only brings the main window
  forward and opens no dialog. A first start leaves the text waiting for the
  main window's dialog, which takes it as its page starts, and asks for
  nothing, since the window shows by itself. A list read with no link in it
  (`opened::has_link`: every line blank or led by `#`, judged before the
  lines on another host are dropped) is left out of the text and its file
  name waits in `refusals::Refusals` beside the names of files on another
  host; the shell tells the window with the `start-empty` event, and the
  window takes the names (`take_start_empty`) as it takes the others. Each
  gives one info toast, `add-list-has-no-links`, cleaned and cut as the
  others are. A list that holds a link but none left once the comment lines
  and the lines on another host are dropped (a drop on the Dock icon
  applies the same line rule as a start) has its file name in
  `Refusals` too, told by the `start-elsewhere` event and taken with
  `take_start_elsewhere`; it gives one info toast, `add-list-all-elsewhere`
  (P-149), and is counted as an empty list is in whether a dialog opens. The
  links dropped on a drop are counted in one log line, as a start's are.
  When every list given was empty and nothing else gave text,
  the start or the drop on the Dock icon (`launch::on_dropped`, the same
  path as a second start) opens no dialog and brings the main window
  forward; with other text, the dialog opens with it and tells them. No
  line names an argument. The packages' desktop entry has
  `Exec={{exec}} %U`, since the Tauri 2.13 bundler fills `{{exec_arg}}` only
  with a deep-link scheme (` %U`) or a Linux file association (` %F`), as
  its `desktopTemplate` documentation says, and this app has neither. It lists
  `application/x-bittorrent`, `text/plain`, and
  `x-scheme-handler/magnet` in its `MimeType`, and Windows registers the
  same types per-user (NSIS `windows/hooks.nsh`, WiX
  `windows/file_associations.wxs`); neither installer changes an existing
  default. macOS lists it for `.txt` with rank `Alternate`
  (`tauri.macos.conf.json`).
- The welcome flow and the shell (#401, FEATURES F-5.1): the window tells the
  shell with `setup_state { open }` when the flow shows (`true`) and when it
  ends (`false`: Done, Skip setup, or the mark set from elsewhere). The shell
  holds that state in `setup_state::SetupState`, unknown at its start (#596).
  While it is open or unknown the shell keeps the tray's **Settings…**, the macOS
  app menu's **Settings…**, an add dialog that would open in a window of its
  own (the main window hidden, minimized, or gone), and 'show job' and 'show
  view', and brings the main window forward for each. Both holds share one
  queue, with one rule (#596). Requests that only choose a view collapse to
  the latest (Settings…, a view, a download to show): when a new one
  arrives, any earlier view-only request still held is dropped. When the
  hold ends, the page goes straight to where the person last asked, without
  flashing through each view in between. Requests that carry something are
  never dropped and stay in order: an add with its text or links keeps its
  place relative to the others. On release, the held requests run in
  arrival order with the superseded view requests removed, and the latest
  view request runs at its own place in that order: Settings opens its
  window, an add opens as the main window's sheet, and a job or view is
  told to the main window. A start of the main window's page (a reload or a crash)
  resets the state to unknown and carries out nothing; the window sends
  `open` again if the flow shows again. The state is unknown from launch
  and from each such start, until the page's first `setup_state`: `open:
  false` carries out what waited at once, and `open: true` keeps it waiting
  until the flow closes, as above. Only what opens a view waits while the
  state is unknown; Quit, Pause all, Resume all, showing or hiding the
  window, and **Open Bitwire** act at once, whatever the state. When the
  page's load has finished (`PageLoadEvent::Finished`, not the launch) and
  10 s have passed on the shell's clock with no `setup_state`, the shell
  counts the state as closed, carries out what waited, and writes the log
  line `setup_state_timeout` with no other detail, so a page that never
  answers does not leave Settings out of reach.
- Front end (`apps/ui`): TypeScript + SolidJS (fine-grained reactivity keeps
  10k-row updates cheap), virtualized list, Fluent i18n.
- Strings and direction (DESIGN §2 *Language, formats, and direction*): the
  catalogue is Fluent `.ftl` files in one folder, `locales/<locale>/` at the
  repository root, for the UI and later the shell's tray, menus, and
  notifications. The UI formats with `@fluent/bundle`; the build bundles the
  catalogue, and it is loaded before the first render. A missing message fails
  a test, and a release build falls back to en-US. The text's language is
  en-US in v0.1; the format locale is separate: numbers and dates format
  through `Intl` in the system's regional setting, which the shell is to pass
  at start (until it does, the web view's own). Fluent's isolation
  characters never reach the text: `message` returns the sentence with no
  direction mark (U+2066 to U+2069, U+200E, U+200F; a value's own are dropped
  too), and `sentence` returns it in parts, so that the `Prose` component sets
  each placed value in its own direction run with an isolating element
  (`<bdi>`), and text copied from the page, copied by a Copy action, written to
  a log, or sent to the CLI never carries a mark (P-125); a value shown on
  its own goes through the `Value` component (`dir="auto"`, or `dir="ltr"` for
  hosts and links). `<html lang>` is `en` for en-US (P-80) and the test
  locale's own tag otherwise, `dir` follows the locale, and stylesheets use
  logical sides. The test locales en-XA (accented, 40% longer, bracketed) and
  ar-XB (English under a right-to-left override, with no mark of the kind
  copied text must not carry) are generated from en-US by the
  build, never committed, served by the dev server and to the tests only, and
  chosen with `?locale=`; a release build that holds one fails. Two UI tests
  hold new work to this, each beyond a per-file count that may only fall: one
  parses every non-test `.ts` and `.tsx` under `apps/ui/src` (not the dev-only
  `src/preview/`, which the release build never holds, nor tests, their support
  or the check itself) with the TypeScript compiler's parser and fails text written outside the catalogue,
  inside JSX or not: JSX text and child expressions, the value of a prop or
  property on one shared list of person-facing names (`label:` anywhere,
  `action`, `actions`, `alternatives` and `checks` included), an argument of a
  call that shows text, and any other string or template that reads as words
  (two words of two letters or more, or one capitalised word); it also counts
  the entries of the JSON that holds person-facing wording
  (`failureDetails.json`, `errorDetails.json`). One fails a physical left or
  right in a stylesheet. When widened it counted 1335 strings in 201 files, none
  extracted by that change, so an empty allowlist is still the goal and not
  yet the state. The checks do not see the desktop shell's own text in Rust
  (tray, menus, dialogs, notifications), which gets its own check when it reads
  the catalogue, nor a lone lowercase word outside a listed position, nor text
  computed or received at run time
  (`apps/ui/README.md`, *What the checks see*). NFR-C4's string half,
  and #321, are done when all three hold (P-108): the literal allowlist is
  empty, QA's en-XA pass over every screen and state shows no text outside
  the brackets but the values P-80 never translates, and every count in it
  uses a plural form.
- Components (ADR-0012): Bitwire's own component layer in `apps/ui`, built
  on Kobalte's unstyled, accessible primitives and styled with CSS
  custom-property tokens for light/dark/system themes and
  compact/comfortable densities. Screens import only this layer, never
  Kobalte directly. TanStack Virtual renders the job list.
- Visual design: every value (color per light and dark theme, type,
  spacing, radius, shadow, sizes) and the rules for combining them come from
  [DESIGN.md](DESIGN.md). The component layer generates CSS custom
  properties from its tokens; no component hard-codes a color, size, or
  duration.
- The shell connects to the engine with `bw-rpc-client`; the web view talks
  only to the shell through Tauri commands, never directly to the socket.
- Connection generations (#373, #656). The shell numbers each start
  attempt, whether it fails or opens a connection: 1 for the first in each
  run of the shell and one more for each after it, so a number never
  repeats or goes back, and one counter does it. A connection keeps its
  attempt's number, and a start that fails carries the number of its
  attempt, so two failures with no connection between them never share
  one. `engine_connect`, `engine_restart`, and
  each `connected` change give it beside the engine's hello, as
  `generation`. Every failed `engine_call` carries the generation of the
  connection it was sent on, taken when the call took the session's
  client, never when it failed. A call made while no session is open fails
  `notConnected` at once, as before, with the generation of the last
  start attempt (0 before the first); one made while a session opens
  waits for it and is sent on it. A generation ends, and its pending calls
  are rejected, only when its connection has actually closed; a live
  connection's calls are never cancelled. So the shell gives a session up
  only once its engine was seen to stop:
  - Restart engine, Restart to update with an update to install, and Stop
    engine stop the engine first (it exits, or the data folder's lock is
    released) and only then end the session. A restart, or an update, tells
    the windows `restarting` before the stop. A stop that fails keeps the
    session, its generation, and the calls out on it; a restart or an
    update then tells the windows `connected` again with the same session
    and generation, and is refused with the reason `notStopped`, so a
    window stays as it was and says the engine still runs. A press during
    a restart depends on whose restart it is (#652). If the restart under
    way is the person's own, from any window, the press does nothing but
    answer with the session it leaves. If it is the shell's automatic
    restart (a window's reconnect that starts the engine), the press
    resets the count to 0 and joins the restart under way. It starts no
    second one. A press that waits for the session while such a restart
    begins joins it the same way.
  - Restart to update with nothing to install (no update kept, a damaged
    one, or one no newer than the app) stops nothing and keeps the session.
  - The events stream ending alone ends nothing: the shell opens it again on
    the same session, at once and then after 1, 2 and 4 s, as a window
    reconnects, then sends the windows `events.resync` with `seq: 0`
    (A-130), so nothing missed stays missed and the new stream's numbers,
    which start again at 1, are taken; the generation is unchanged. The
    shell's own followers of the settings (crash reports, the clipboard
    watch) read them again on it, and the tray follows
    again whenever its stream ends. The waits carry over from one reopen to
    the next and start again only once a stream has stayed open 30 s, so a
    stream that keeps ending is not reopened at once each time; the log
    says so once each such streak. The session, and its generation, end
    only when the stream cannot be opened again or the call connection has
    closed too; calls still out on it are then rejected when the next
    connection opens, as any older connection's are.
  - Otherwise a generation ends when the call connection closes: the engine
    stopped, or the connection broke.

  A new connection is announced only once every call sent on an older one
  has failed: one whose connection broke with that connection's `closed`
  cause, and one still waiting for its reply as `closed` with the cause
  `connection aborted`, though the engine may have carried it out. Every
  `closed` rejection of a call that was sent carries `outcome: "unknown"`,
  so a window never says such a call failed (FEATURES §5.1 "Feedback
  components"). A refusal carries none, and neither does a call never sent,
  because the client had already closed or its write failed
  (`ClientError::NotSent`): that one was certainly not done.
  The UI may see a reconnection before a failure of a call sent on the old
  connection; both carry the connection's generation.
  Each window's transport keeps the newest generation it has been told of,
  by an answer or a change, never an older one after it, and a `LinkError`
  of a call sent on an older one is stale (`isStale`): lost with that
  connection, never a failure of the one the window has now. A consumer
  that keeps calls in flight keys them by item and generation: the add
  dialog's duplicate check asks again, on the engine's return, every row an
  older connection asked about, answered or not, unless a newer ask for
  that row is out, and an ask on an older connection settles neither the
  alert nor its retry; the job list loads again at once, showing no failure, when a load
  fails stale; and the Settings window, which a reconnection does not
  remount, shows no failure of a settings load that fails stale. Nor do
  the main window's reads of the download history (`engine.status`) and
  the queues, whichever of a stale failure and the new read's answer comes
  first, and neither reads again for it: the reconnection's
  `events.resync` reads both again (#438). The detail pane shows no stale
  failure of its read of the selected job, which it reads again at its
  next beat while the job runs, or when the job's state changes.
- A reconnection builds no window again (#441). The main window's list and
  the add window mount on the first connection and are never remounted, so
  the person's own state, which lives in components and stores and is
  never derived from the engine, stays: what was typed or chosen in a
  dialog, the list's scroll, sort, filter, search and selection, an open
  detail pane and its tab, an open sheet, question or palette. What the
  engine owns is read again for each generation, keyed on it and never on
  a component: each session the shell opens is told to every window as
  `connected`, which brings the `events.resync` of A-130, and on it the job
  list loads a full `job.list` and reconciles it by job id (a row that
  survives keeps its identity, a removed one leaves the selection and the
  detail pane, and a sort by a live value orders again), and the queues,
  categories, settings view, speed limit and download history read again;
  a search in force starts a new answer once the engine is back, listing
  nothing until its first page (FEATURES §5 "Search");
  the window's `generation` signal, the number of the last connection it
  joined, makes the plugins provider read its list again; the add dialog
  probes its rows again, each showing its checking state until it answers,
  except a row whose refusal stands under its field or that can never be
  added. A reply of an older generation is dropped (`isStale`, and each
  reader's own ordering). A change sent before the drop and never answered
  is not sent again: it shows its failure or P-122's unknown outcome, the
  dialog keeps its text, and the duplicate check asked again finds a job
  it made. The one case that takes the views down is Start failed, the
  path of an engine the shell cannot use, such as one that speaks none of
  the API versions the shell's hello offers.
- Start failed is the shell's (#433). The shell keeps what it last told
  every window in `engine-state`, and it alone says `failed`, with the
  cause, its `reason`, and the generation of its start attempt (0
  before the first). Every start attempt gets its own number, whether or
  not an engine was spawned: a start that fails before spawning, for no
  folders, still puts a failure on screen that a window can see and a
  later failure can replace (#652). A first start that fails, or a restart's, is Start
  failed at once; once a session has ended, while the windows reconnect
  after 1, 2 and 4 s, the third failure in a row is (#604). A failure is a
  start that fails, or a session that ends by itself (its connection
  breaks) less than 60 s after it was told connected; a session connected
  for 60 s starts the count again. The 60 s is measured on the shell's
  monotonic clock, and failed starts have no time window, so a start that
  is slow to fail still counts as one. A stop that was asked for (Quit,
  **Restart engine**, an update) neither counts nor starts the count
  again; nor does Start failed itself, so a session after it that ends as
  soon is Start failed again. A person's own action starts the count again
  (#652): pressing **Restart engine**, on Start failed or in a banner,
  from any window, and **Start with default settings** that starts the
  engine (`started`) each set the count to 0 before the start it begins,
  so that start gets the full sequence again (restarts after 1, 2 and 4 s,
  and Start failed after 3 failures in a row), and a single early end after
  the press is not Start failed at once. A press that is skipped or
  refused leaves the count as it was. The shell's own automatic restarts
  never reset it, but a **Restart engine** press during one does, and
  joins it rather than starting a second. When the third failure is a session's end,
  Start failed takes its cause from it: `reason: "engineKeepsStopping"`,
  no cause text, `endedBy` (`{ kind: "exit", code }`, `{ kind: "signal",
  signal }` with the system's name such as `SIGSEGV`, or `{ kind:
  "unknown" }` when the shell did not start that engine or it did not exit
  within 5 s) from the shell's own wait on the process (on Windows, which
  has no signals, every end is an exit code, a crash's included), and
  `hasCrashReport`, whether that process saved a crash report in the data
  folder's `crashes`. Otherwise the cause is the failed start's. The
  session's slot stays held until that is told, so no start is tried
  meanwhile. With no session open, `engine_connect` answers with that
  state, and tries no start while it is Start failed: `{ kind: "failed",
  cause, reason, generation }`, or `{ kind: "stopped", generation }` while
  a session has ended and fewer than three failures in a row have come
  since. So a window opened during Start failed starts in it, and every
  window leaves it when told `connected`.
  No window sets `failed` from its own reconnect or restart: a reconnect
  that gives up waits for the shell's word, a refused restart only says so
  when its stop failed (`notStopped`), and a window takes `failed` or
  `stopped` from `engine_connect`'s answer only when it tells of no older
  connection than the newest the window has heard of. **Restart engine**
  on the Start failed screen is `engine_restart`, as everywhere else.
- The front end reaches the engine through an `EngineTransport` interface
  with two implementations: Tauri commands (desktop, mobile) and WebSocket
  (web UI). No other code differs between the builds (ADR-0008).

### 10.2 CLI `bitwire`

- Built on `bw-rpc-client` + `clap`. Every RPC method maps to a subcommand.
- `--json` for machine output; human output is the default.
- The person-facing contract (exit codes, streams, `--json`, confirmations,
  partial failure, each command's output) is FEATURES F-5.2. The
  engineering contract (A-147):
  - Exit status: ONE mapping, `exit::status` over `exit::Ended` in
    `bins/bitwire/src/exit.rs`, fed from an RPC error's code
    (`RpcError::kind`, never its data or text) by `failure.rs`, each row
    tested and mutated. Usage errors and the CLI's own checks of what it
    was given exit 2 directly. The wording comes from the error's typed
    data, never its text.
    - invalid params, a validation refusal (`unsupported_locator`
      included), or an unknown reference → 2;
    - a connection lost or not answered mid-command, a hello failure, or
      a call timeout (F-5.2's 30 s) → 3;
    - a checksum mismatch at completion (`get` only) → 4;
    - Ctrl-C → 130;
    - every other typed engine error → 1.
  - `--json` stability: a command's document IS the RPC result schema of
    the method it maps to, as stable as the API: within the API major
    version `api.hello` negotiates, fields are only added, and the CLI
    never renames or removes one. The CLI's own documents (`config
    get`/`set`, `rm`, `limit`) are versioned with the CLI under the same
    rule, each with a JSON Schema in `api/cli/` that the tests validate
    against.
  - `add`'s add key: each row's `key` is 128 bits from the system's
    random source (`getrandom::fill`), made before anything is sent;
    a source that fails ends the command, exit 1, and no weaker key
    stands in. A `job.add` whose connection dropped before any reply
    is sent once more on a new connection with the same rows and keys,
    so the engine answers it as the same add (`sameAdd`); one that
    timed out is not sent again, and exits 3. Rows over `MAX_ADD_ROWS`
    or one message go in several calls, each with its own keys and
    resend. The lines read every added id by `job.list` with `ids`,
    past the views the result lists, and a read after the add that
    fails leaves the command done (exit 0) with a line on stderr.
    A torrent gate refusal (`data.inputs`) fails those links alone.
  - NDJSON for streaming commands, `get`'s add key, `get` with Ctrl-C,
    and `watch` come with those commands.
  - `completions <shell>` writes its script with `clap_complete` from the
    same clap tree that parses, at run time, and opens no connection.
- `bitwire config` reads and changes settings through `settings.get`,
  `settings.patch`, and `settings.reset`. The CLI turns a value's text into
  JSON by the key's kind, the same rule as a variable or `--set` (`bw-core`
  `SettingKind`), and the engine checks it; a refusal is worded from its
  typed data (`data.rule`, `data.allowed`, `data.path`, `data.locked`), never from its text.
- `bitwire get <url>` runs a one-shot foreground download with progress, using the
  running engine or an ephemeral in-process engine (`--standalone`, embedding
  `bw-engine` with a temporary data directory) for CI.

### 10.3 Browser extension

- MV3 background context: a service worker on Chromium, an event page on
  Firefox. It takes over a download by cancelling and erasing the browser's
  item from `downloads.onDeterminingFilename` (Chromium) or
  `downloads.onCreated` (Firefox), and offers context-menu entries.
- Captures cookies for the target URL (`cookies` plus optional host
  permissions, requested at onboarding), referrer, user agent, and — with the
  optional `webRequest` permission — the headers observed on the triggering
  request. Without host permissions capture still works, without cookies.
- Sends captures over a persistent native-messaging port to `bitwire-nmhost`,
  which forwards them to the engine over local RPC with the `capture` scope.
  The host keeps its engine connection open while the port is open and
  closes it when the port closes. A connection counts as a client from
  accept ([§2](#2-system-context)), so the engine does not idle out for
  as long as the browser keeps the port open.
  Host replies stay under the 1 MB native-messaging limit. The first message
  negotiates a relay protocol version, so a store-updated extension keeps
  working with an older install.
- The host is the browser's program, not a shell's, and is checked and
  bounded before it acts. The browser starts it with the caller in argv —
  the Chromium origin, or the Firefox extension id — and a caller not on the
  list, and a run with no such argument, exit 2; the port closing exits 0,
  and a frame the host cannot read exits 3. A capture's request options are
  checked against bw-core's bounds before the engine sees them. Its lines go
  to `<data_dir>/logs/nmhost.log`, through the data folder's own check and
  its privacy rules: a line names a job's id and a host only. On Windows it
  builds with `windows_subsystem = "windows"`, so no console window opens.
- `bitwire-nmhost` also handles one local message, `open(route)`, launching or
  focusing the desktop app at a route — `main`, `job/<id>`, or the add dialog
  — without a `bitwire://` navigation and its browser prompt. The URLs never
  go in argv: for `add`, the host files them as
  `<data_dir>/intake/<ulid>.json` (mode 0600, at most 1,000 URLs and 4 MiB)
  and passes the file's id as the route `add/<ulid>`; the app reads the
  document and opens the add dialog with its rows.
- Left to the browser: non-`GET` downloads, `blob:` and `data:` URLs,
  downloads below the size threshold, and everything when the engine is
  unreachable.
- Installers register the native-messaging manifest per browser;
  `bitwire integrate browser` repairs it.

## 11. Plugin host

Summary only; full contract in [PLUGINS.md](PLUGINS.md).

- **Runtime**: Wasmtime with the Component Model and WASI 0.2 (WIT pinned to 0.2.12, the release of the pinned Wasmtime, vendored in `wit/deps/`); one `Store`
  per plugin instance; epoch interruption for wall-time limits, fuel for CPU
  budgets, a `ResourceLimiter` for memory.
- **Isolation**: plugins have no ambient authority. Network, filesystem,
  credentials, and engine APIs are provided as host imports gated by granted
  capabilities.
- **Adapters**: the host wraps plugin exports as `ProtocolPort`,
  `ResolverPort`, `RequestSignerPort`, `VerifyPort`, `PostProcessPort`, or
  `NotifyPort` implementations and registers them; event handlers subscribe
  to `EventSink` through a bounded per-plugin queue, and scheduled tasks run
  on `bw-app` timers.
- **Engine access**: the `engine` import is a capability-checked facade over
  the same application services as the RPC API; private jobs are filtered out.
- **Portability**: Cranelift where runtime code generation is allowed, Pulley
  elsewhere; capabilities a platform lacks return `unsupported`.
- **Fault containment**: a trap, timeout, or limit breach fails the current
  call with `PluginError::Fault`, increments a fault counter, and disables the
  plugin after repeated faults. It never takes down the engine (NFR-R5).

## 12. Cross-cutting concerns

### 12.1 Errors

- Domain errors are typed enums per port (`ProtocolError`, `StorageError`, ...)
  with a `kind` for policy and context fields naming the operation and input.
- `anyhow` is allowed only in binaries; libraries return typed errors.
- RPC errors and job error kinds are the stable sets in [§9.3](#93-errors).

### 12.2 Observability

- The log file is not built yet. When it is: `tracing` spans per job and
  per connection, and logs rotated in `<data_dir>/logs` (default
  5 × 10 MB); secrets and cookies redacted by type, not by regex; a mark
  named by its key, never its text. It takes the log form of the engine's
  lines (their `Display`, with the home folder as `~`, and the endpoint
  named by its `rpc.endpoint` record) and `Engine::warnings()`, never the
  `on_stderr()` form or the refusal's line stderr shows; the desktop's
  lines reach it where `logged::write_to` sends them now. The home
  folder is told both as the platform gives it and by the path it
  resolves to, as the engine names its data folder by its resolved path
  (§9.1). The RPC error-text rule (§9.3) is for RPC errors, not the log.
- `engine.diagnostics` (`admin`) returns a redacted JSON summary, the
  engine's part of the diagnostics file (FEATURES F-7.3); `bw-diagnostics`
  writes the file, and is not built yet. The summary is built from typed
  fields, never by scrubbing text, and the same state gives the same
  bytes. It holds the engine's version, its database's schema and its
  uptime on the engine's clock; the jobs counted by state, every job
  counted and none named, and the number of queues and categories; each
  setting that differs from its default, by key, in `settings.get`'s
  order, shown as the closed table `SETTING_DIAGNOSTICS` (`bw-core`) says:
  a number, a switch or a choice from a fixed list with its value (a
  size, a duration or a speed is a number), a list with its count, a path
  or free text only as changed, a secret not at all, and a key the table
  lacks only as changed; each plugin's id, version and whether it is on,
  by id, and the number of faults in the last 24 h; and the engine's
  latest 100 warnings, oldest first, with
  `warningsDropped` counting the older ones. The warnings are kept in
  memory only, as typed lines, and written at the call in the
  diagnostics form: a host as `[host]`, the home folder as `~`, each cut
  at a character to 512 bytes. Nothing in it is sent anywhere. The fault
  count is kept in memory only on a bounded ring on the engine's clock:
  no fault survives a restart, and the count can under-report for a
  plugin that faults very often.
- Crash reports (FEATURES F-7.3) are written on this machine and sent
  nowhere. `bitwired`, the desktop shell, and the CLI each install the
  panic hook of `bw-crash` (a crate of the client layer, which all three
  may depend on; it depends on no engine crate, only on std, serde, the
  crates that read the stack and the system's version, and bw-core's plain
  types) as they start. It writes a report only while
  `telemetry.crash_reports` is on as that process last learned it: the
  engine from its own settings, at start and at each change; the shell
  from `settings.get` once connected and each `settings.changed`, an
  answer older than a change left out; the CLI only from the settings a
  `bitwire config` run hears, until the next slice's marker lets it read
  the setting before it connects (A-125). Until a process has learned the
  setting, a panic writes nothing.
  - Every panic writes one, from any thread: a task's, which the async
    runtime catches, a thread's, or one the shell catches in a system
    callback (`bw_crash::caught`). Such a report has `fatal: false`, which
    means not known to be fatal, never recovered from: the process may
    still end after the hook has run, as when a panic cannot unwind past a
    foreign callback or comes from a destructor during unwinding. The
    label is made exact on the next start (#283): a run that ends without
    `end_runs` leaves its run lock unheld, and a process taking its lock
    then rewrites that run's last report, when it was `fatal: false`, to
    `fatal: true`, before pruning removes the lock. A run that ended with
    no report, or whose last report was already `fatal: true`, is
    unchanged. The two clean exits that skip `end_runs` (below) also leave
    a lock, so a non-fatal last report from one of those is marked fatal
    as well. `fatal: true` is a panic on the path the
    process marked as its main one (`bw_crash::fatal_here`: `bitwired`'s
    and the CLI's `main`, the shell's event loop), which nothing catches.
    A report with `fatal: false` is written at most once per place in the
    source per run of a process, so a panic caught in a loop cannot push
    out the reports kept, and at most 10 in all per run: past them each is
    only counted, and the count is the warning `N more not written`
    (`bw_crash::Reports::warning`; not yet: reported by
    engine.diagnostics, among the warnings of the summary it returns,
    P-78, and until then nothing shows the count, which lives only in
    that process's memory). A fatal one is written past them all the same,
    unless its folder cannot be written.
  - A report is `<data_dir>/crashes/<time>-<pid>-<counter>.json`: `<time>`
    in seconds since 1970 (UTC) by the system clock, read by the hook as
    each panic is written (the writer takes the time as an argument),
    `<pid>` the id of the process that wrote it, and `<counter>` how many
    names that process took before it. A report is made new under a
    `.partial` name no file holds, then renamed to its name once it is
    whole, after a check that no file holds that name: a name another file
    has, left over or held open by another program, is passed over. The
    check and the rename are two steps, and std's rename replaces a file
    silently on unix and on Windows, so a report replaces none only while
    no other running process has its id and writes to the same folder; two
    containers on one data volume can, and then one's report can replace
    the other's. A hard link that refuses to replace would close that gap,
    but FAT and exFAT volumes have no hard links (A-125). Of two reports
    not known to be fatal of one run in one second the first stays; a fatal
    one is written beside any report of its second, so a later panic, such
    as one in a destructor while the crash unwinds, never replaces it, and
    the run's first crash is listed before the panics that followed it. The
    threads of a process write one at a time.
  - Each process that installs the hook holds `run-<pid>-<start>.lock` in
    the `crashes` folder, `<start>` the second it started (UTC), with std's
    `File::try_lock`, for as long as it runs; folder and lock are made
    once the process has checked the data folder itself (§9.1), as the hook
    is installed and, for the CLI and the shell, again once the engine is
    reached, whether the setting is on or off, and the lock holds nothing
    (A-125). A held lock, not whether a process of that id runs, tells a
    running process, as an id is used again once its process is gone.
    Until a process holds its lock, its reports wait in memory by the same
    rules as its writing: at most 10 not known to be fatal, one a second,
    the rest counted in its warning, and fatal ones up to 20 in all. They
    are written once the lock is held, and the lock is named by the oldest
    of their seconds when that is earlier than the start; a process that
    never holds it, such as one whose data folder others can write in,
    writes none, and a fatal crash before the first passing check loses
    what waited, as memory is all it was kept in. Every file in the folder
    is made, renamed and removed through the folder's checked handle
    (§9.1), and the saved reports are listed and read through it too:
    a report's name that is not the user's own file, a link included, is
    not listed, and its text is refused (#553).
  - The folder is pruned as each process starts, once it holds its lock
    and whatever the setting; after each write; and as it exits cleanly,
    once it has given its lock back (`bw_crash::end_runs`). Pruning ranks
    every file by time, reports and half-written ones alike and whatever
    their run, keeps the newest 10, and of the older ones removes each but
    a running process's: the current run's, whatever the clock said when it
    was written, and each whose process's lock is held and that is not
    older than that lock's start second, so a report of an earlier process
    that had the same id still goes (A-125). A running process's reports
    thus never push out a newer one of a run that is over; they stay beyond
    the 10 while that run lasts, and are ranked with the others once it is
    over. A lock that pruning can take is a run that is over, and is
    removed, once pruning has checked that its name still names the file it
    holds (device and inode on unix; volume and file index on Windows, from
    `GetFileInformationByHandle`, never run there): another's pruning may
    have removed it, and its process made it again, meanwhile. A starting
    process checks the same way that its name still names the lock it
    holds, and tries again otherwise, as often as it tries a lock another's
    pruning has. That check is only as good as the volume's file numbers:
    where they follow a slot of the folder, as they may on FAT and exFAT
    (not known), a lock made again in the slot of the one removed may pass
    for it, and then another's pruning can remove a running process's new
    lock, so that run's reports are pruned as a finished run's. The
    `crashes` folder is inside the data folder, so this needs a data folder
    on such a volume: where the engine refuses a data folder its volume
    cannot keep private to its owner (`data_folder_unkept`), as FAT and
    exFAT cannot, it cannot happen; wherever such a volume is not refused,
    it is a limit. So once every process has quit cleanly, the folder holds
    the newest 10 reports; after a crash or a kill, only from the next
    start. While processes run, it holds the newest 10 reports, of any run,
    and beyond them only running processes' own: per running process at
    most 10 and the reports of its crash (one crash, its unwinding
    included).
  - "Newest" goes by the clock in each report's name, as it read when the
    report was written. Reports written while the clock was set ahead are
    kept over later ones until real time passes them; a clock set back
    before a run's start second makes that run's new reports older than
    its lock, and another process's pruning can then remove them while it
    runs.
  - A panic after `end_runs` writes no report: in `bitwired`, blocking work
    left past its exit wait; in the CLI, a task still running as `main`
    returns; in the shell, the moment between `Exit` and the end of the
    process. Two clean exits skip `end_runs`: a second start of the shell on
    macOS and Windows, which the single-instance plugin ends with
    `exit(0)` once the hook is in, and an update's restart asked for on the
    main thread, where Tauri restarts without the exit events. Each leaves
    its lock file, which the next start removes; the second start wrote no
    report.
  - The locks have three limits. On a volume shared between machines that
    do not honour each other's locks, such as NFS without locking, one
    machine's pruning can remove another's running reports, and where
    locking fails no report is written. The shell's whole first session
    writes no report: its hook goes in before the engine has made the data
    folder. And a process id used again within its run's start second takes
    the ended run's lock name, so that run's reports of that second are
    kept while the new run lasts, which errs toward keeping.
  - The `crashes` folder is made with the owner's permissions alone (0700
    on unix, as the data folder is) and each report and lock is 0600. On
    Windows the folder inherits the data folder's access. A data folder that is
    gone is not made again from inside a panic, and the report is dropped.
  - Its fields are fixed by type: `version`; `channel`, `beta` for a
    version with a pre-release part and `stable` for a plain one, as the
    update feeds publish them (RELEASING; `bw_crash::Channel::of` is the
    one function for it); `os` and `arch` as Rust names them; `osVersion`
    from the system's own record (`ProductVersion` of macOS's
    `SystemVersion.plist`, the Windows registry's `CurrentVersion`,
    os-release's `ID` and `VERSION_ID`), read as the hook is installed and
    none unless it is at most 64 letters, digits, spaces, dots, dashes, and
    underscores; `process`; `fatal`; `location`, the panic's file and line
    when the file is in Bitwire's source (a relative path of plain names,
    written with `/` on every system), else none, since a dependency's or
    the standard library's path names folders of the build machine; and
    `backtrace`, at most 128 frames. A frame is resolved while its panic
    holds the process's one turn at reading symbols
    (`bw_crash::symbol_turn`): a demangled symbol name without its hash, and
    the offset into that symbol. Otherwise it is unresolved: the module it
    is in and the offset into that module, each none where the system does
    not say it. A panic that comes while another holds the turn writes
    unresolved frames, so the system's symbol reader is never entered twice
    at once; it still waits for the first panic's symbols to be read, as the
    stack walk takes the same lock, and elsewhere than Windows its frames
    are empty. On Windows no symbol is read in a panic at all, since its
    reader can fetch from a symbol server and is not safe on two threads;
    only Windows names a frame's module without reading symbols. A module is
    named only when it is one of Bitwire's own binaries, in the folder the
    process runs from, or the system's, in its system folder (both read as
    the hook is installed): by its file name, never its folder, kept only
    when it is plain ASCII letters, digits, dots, dashes, and underscores,
    at most 64 of them. Any other module is written `other`, as its name
    would tell what the person has installed. The modules are named after
    the stack is walked and its lock given back, once for each module: the
    system call that tells a module's path can wait for the loader's lock,
    which must not be asked for under another lock (Microsoft, "Dynamic-Link
    Library Best Practices"). A Windows report keeps, internally and
    stripped on read, each unresolved frame's address and module path, so
    `Reports::read` can resolve its symbol name with dbghelp after the
    crash, without fetching from a symbol server and without ever
    exposing a path. Every frame's symbol is kept, Bitwire's or
    not; no frame holds a file path. Never the panic's message: free text
    can hold a path, link, or file name, and no redaction by type can clean
    it.
  - The hook it replaced runs after it, once, so the panic still reaches
    stderr. A report that cannot be written is dropped, as nobody can be
    told while the process panics; the hook never panics itself. A crash
    in native code, such as libtorrent's C++, is not a panic and writes
    nothing.
  - `bw-crash` lists a data folder's reports newest second first and,
    within a second, by process and then in the order that process wrote
    them (its `counter`), and reads one back exactly as
    written, for the shell to offer at the next launch;
    the shell reads them there itself, with no engine method (A-125).
- Prometheus endpoint (`/metrics`) in remote mode.
- Engine and library code never prints: its stderr may be a pipe whose
  reader, the `bitwire` that started it, has ended. What it must say goes
  to `Engine::warnings()`, which the process running the engine writes
  without failing (`bitwired` drops a line nobody reads). The first
  receiver of the engine's warnings holds every line since the engine was
  created, so a warning a start writes is never lost before the host reads
  it. The workspace
  lints deny `clippy::print_stdout`, `clippy::print_stderr`, and
  `clippy::dbg_macro` in every crate, binaries included, outside test
  functions and `#[cfg(test)]` code (`clippy.toml`); the binaries write
  through handles they own. Two crates allow them in their crate root:
  `bw-testkit`, which runs only in tests and benchmarks, and `xtask`. The
  desktop app's own stderr takes what its window cannot show, written
  only by its `logged` module, the one place the lint is allowed. Its
  lines are fixed words, a failure's kind, fixed words with a count
  (`counted`), or a window's line the activation code builds from the
  shell's window and trigger names; no function there takes other text. `cargo xtask check-layers` fails on a
  direct write anywhere else in `apps/desktop/src`, on every system's
  code: a structural guard on the shell's output paths outside
  `logged.rs`, not a pattern over free strings, so it fits A-141 (d).
  It is not a proof: it does not see a renamed import, `io::stderr` used
  as a value, a raw descriptor write, a panic's message through the
  default hook (#301), or a child process that inherits stdio; it knows
  test code by file name; and it counts braces in literals and after
  `//`, so a test module holding a lone `'{'` fails it loudly.

### 12.3 Security

| Threat                                  | Mitigation                                                                 |
| --------------------------------------- | -------------------------------------------------------------------------- |
| Malicious filename (`../../.bashrc`)    | Sanitizer: the invisible characters of the text rule below, then separators, are stripped; the name is NFC-normalized; reserved names (`CON`, `NUL`, `COM0`–`COM9`, `COM¹`–`COM³`, `CONIN$`…, with any extension) and 8.3 short-name forms (`REPORT~1.PDF`: one to six characters of any script, `~` and digits, an extension of at most three) are tested on that form, a reserved name getting a `_` before it and a short-name form a `_` for its `~`, so it never opens the long-named file that short name stands for; trailing dots and spaces go; it is cut to 255 bytes at a character edge; and the rule runs again on its result until nothing changes, at most 8 times, past which the name is `download` |
| Other local user controls engine        | Socket/pipe ACL + peer credential check + token                            |
| Web page drives engine                  | No HTTP listener by default; remote mode requires TLS, token, and `Origin`/`Host` allowlist; deep links only prefill the add dialog |
| Compromised browser extension           | `bitwire-nmhost` holds only the `capture` scope, through `rpc.capture.token`, which may be granted no other scope (a hello asking for another is refused), and accepts only the published extension IDs. Until the capture filter on `job.add` (A-102 A4, slice C3) is built, `job.add` under `capture` takes every field, any folder and overwrite included. Processes of the same user are not isolated from one another: one can read `rpc.token` as well, so the scope limits what a compromised extension reaches through the host, not what a hostile local process can do |
| Hostile plugin                          | WASM sandbox, capability grants, resource limits, signed packages          |
| Plugin reaching the LAN or localhost    | Private, loopback, and link-local addresses refused unless granted `local` or typed by the user; checked on each resolved connection address (defeats DNS rebinding) |
| Torrent peer or tracker on a non-public address | One table in bw-core (`special_addresses`) holds every block of IANA's IPv4 and IPv6 Special-Purpose Address Registries whose Globally Reachable is False, as of the dates in its doc comment and rechecked at each release ([RELEASING](RELEASING.md)), plus the deprecated 6to4 `2002::/16` (RFC 7526), IPv4-compatible `::/96` (RFC 4291) and site-local `fec0::/10` (RFC 3879) blocks, and multicast; an IPv4 address in `::ffff:0:0/96` or `64:ff9b::/96` is judged as IPv4; the peer filter and the tracker address check read that table, never a list of their own; the session's `ip_filter` is built from its exported ranges across the bridge, and tests read it back from libtorrent through accessors that only the adapter's `test-support` feature compiles, which `xtask check-bridge-symbols` confirms a release build lacks |
| Plugin-driven UI abuse                  | Effects (open URL, clipboard, forms) only after a user gesture; `open-url` limited to `http(s)`; sign-in callback is a single-use loopback listener |
| Cookie leakage                          | Request contexts encrypted at rest; sent only to the origin (scheme, host, port) they were captured for, which the sealed row records (a row that records none sends them nowhere and is erased when opened), including its own redirects; a redirect to any other origin is followed without them, and a new link on another origin is refused while they are saved; deleted with job |
| Credential leakage                      | As cookies, and sent only after the origin asks (`401`); sent only while the sealed row's origin is the origin of the job's link, and then to that origin (over `http` only with `allowUnencrypted`) or, from an `http` link, to `https` on the same host with both on their scheme's default port, the one hop outside the bound origin they may reach; over `http` only with `allowUnencrypted`; never to a proxy; a link's user name and password leave the stored link; no result, event, log entry, or error holds one; the manual proxy's password is held by `CredentialPort` alone, written by `proxy.setPassword` and never read back, and no result, event, log entry, error, or database row holds it |
| TLS downgrade / MITM                    | `rustls` with platform verifier; insecure opt-out per host only (below)    |
| Unknown SFTP host                       | Host keys checked against `known_hosts`; unknown keys fail the job with `host_key_unknown` until the user accepts |
| Decompression bomb in post-processing   | Extractor enforces ratio and size limits; runs on a capped worker          |
| Command injection via `exec` steps      | Placeholders are passed as separate arguments; no shell is invoked         |
| Executable payloads                     | OS origin marker applied (NFR-S6); optional scanner hand-off (FR-I5)       |
| Tracker or peer aimed at another service | A tracker URL whose port is on the Fetch standard's blocked-port list is refused before it is looked up, and a peer a tracker's reply names on such a port, or below 1024, is dropped (`bw_core::net::BLOCKED_PORTS`); peers from DHT, PEX, LSD and a magnet link's `x.pe` are not yet held to the port list (TODO); downloads the person adds are not affected |
| Torrent swarm reaching the LAN or localhost | Peers dialled or accepted only at public addresses and ports from 1024, whatever named them (tracker, DHT, PEX, LSD, `x.pe`); local addresses only for a torrent whose tracker is local (not yet: it waits for A-6's allow-list, and until then every local tracker is refused) or with `torrent.allow_local_peers`; the DHT stores at most one BEP 44 item of each kind for strangers (FEATURES F-2.10) |
| Finished torrent file replaced at its path | No piece is sent from a file whose identity changed since it was verified: `StoragePort::open_finished` gives each finished file's size, modification time (in nanoseconds), and `FileIdentity` (device, file id, and change time; the volume serial number and 128-bit file id on Windows), which the job keeps from its finalize; a join that finds any of them changed rechecks that file's pieces before the session may serve them, without seed mode, and pieces that fail are fetched again. A replacement while the session runs is not watched for: that remainder is accepted, as peers' hash checks refuse bad data and the next join rechecks |
| Private download left on disk           | Its row, and every row keyed by its id (request context, log, last response, add key), is deleted in the commit that records its end, with `secure_delete` on, the search index merged and the WAL truncated; a finished one a crash left is deleted as the engine starts; the backup written before a migration is scrubbed of finished and unfinished jobs; a removed one's journal row is not yet covered; its host learns no connection count (**Private downloads**, below) |

**Invisible characters.** One rule, `bw_core::text::invisible`, removes
every character of Unicode categories Cc, Cf, Zl, and Zp from untrusted
text before it is shown and from every file name Bitwire chooses, with
three exceptions where a character joins what is around it.
- U+200C ZERO WIDTH NON-JOINER is kept where RFC 5892 Appendix A.1 allows
  it: after a character of Canonical_Combining_Class 9, or between
  joining letters by A.1's Joining_Type pattern.
- U+200D ZERO WIDTH JOINER is kept after a character of
  Canonical_Combining_Class 9 (RFC 5892 A.2), or inside an emoji ZWJ
  sequence as UAX #29 rule GB11 joins one.
- Tag characters U+E0020–U+E007F are kept inside a well-formed emoji tag
  sequence on U+1F3F4, alone or followed by U+FE0F (UTS #51 ED-14a), its
  tags shaped as a subdivision id: two lowercase letters or three digits,
  then one to four lowercase letters or digits, ended by U+E007F CANCEL
  TAG, so no other run of tags survives.

The rule reads the text as given, before NFC. A cut, of shown text to its
length or of a name to 255 bytes, that parts a joiner or a tag from what it
joins leaves that character out too.

The engine and the front end apply the same rule. Its tables (General
Category Cc, Cf, Zl, Zp; Canonical_Combining_Class 9; Joining_Type;
Extended_Pictographic; Grapheme_Cluster_Break=Extend) come from
`icu_properties` (§13 records its version and Unicode's); a blessed
engine test writes them to `api/text-rule.json`, from which the front
end builds every class it uses, and both run the cases in
`api/plugin-ui-cases.json`. Applying the rule twice changes nothing.
Names already stored are not changed, and placed files are never
renamed for it.

**Insecure hosts.** An entry of `tls.insecure_hosts` is one exact host name
or IP address, matched without regard to case and on any port; it does not
cover subdomains, and wildcards, address ranges, ports, and paths are
refused. Names are kept in canonical form (lowercase, IDNA applied, IPv6 in
brackets). For a listed host only the certificate chain, expiry, and name
checks are skipped: the certificate must still parse and sign the handshake,
and protocol versions and cipher suites are unchanged. A listed host never
overrides a revocation: the platform's verifier still checks the
certificate, and a certificate it finds withdrawn is refused with
`revoked_certificate`; any other verdict of its, an unknown revocation
status included, is skipped as above.

**Revocation.** Whether a certificate was withdrawn is the system
verifier's to check (`rustls-platform-verifier`): macOS and Windows check
it, and refuse a withdrawn certificate (`revoked_certificate`). On Linux
the verifier is webpki with no revocation lists, so a withdrawn
certificate is not checked there and connects as any other; this is a
known limitation, tracked in docs/TODO.md. A revocation status the
verifier itself can't tell fails only where that verifier fails it
(`revocation_unknown`); Windows's ignores an unknown status, and Bitwire
adds no check of its own. Each request carries
the list as its attempt began, so a change applies from the next attempt,
and each redirect hop is checked on its own host: a listed host redirecting
to an unlisted one is checked there, and an unlisted host redirecting to a
listed one is not. Skipping checks does not widen where secrets go: they
follow a redirect only to the same origin, as above. Connections to listed
hosts are pooled apart from checked ones, so neither kind ever carries a
request meant for the other.

**Proxies.** The HTTP adapter has its own connector (A-105). Through an
HTTP proxy, over TCP or over TLS to an `https` proxy, a plain-`http`
target's requests go in absolute form (`GET http://host/path`), and an
`https` target gets an HTTP CONNECT tunnel: common proxies allow CONNECT
to port 443 only. SOCKS5, with no sign-in, tunnels both; it is sent the
target's name when `proxy.remote_dns` is on, so the name is never looked
up here, and else the address looked up here. An `https` proxy's
certificate is always checked: `tls.insecure_hosts` names targets only,
so listing the proxy's host changes nothing for it. Reaching the proxy
and a tunnel's handshake must end within `connections.read_timeout` on
the engine's clock, and a CONNECT answer's header may hold at most 16
KiB, past which it is not read and the request fails. Every failure on
the way names the proxy in its detail ([§9.3](#93-errors)):
`proxy_unreachable` when it cannot be reached or sends nothing before
the connection is made, whichever of that bound and the request's own
wait runs out first; `proxy_refused` when it will not connect or answers
with something other than its protocol, retried unless no retry can
change it (a `403` to CONNECT; SOCKS5's "not allowed by ruleset",
"command not supported", "address type not supported", or a method
Bitwire did not offer); `tls` with `proxy` when TLS with it fails;
`proxy_sign_in_needed` for a `407`. A proxy that closes or resets the
connection before its first byte is `proxy_unreachable`, and one that
closes or resets it partway through its answer is `proxy_refused`, the
same for CONNECT and SOCKS5. On plain `http` through an HTTP or HTTPS
proxy, the proxy's own `403` or `5xx` cannot be told from the target's
and is treated as the target's (`Proxy-Status` is not read in v0.1,
#390); a `407` stays `proxy_sign_in_needed`, and CONNECT failures are
the proxy's. A request in absolute form never holds a user name or
password (RFC 9110 §4.2.4). The route is decided on the target's name or
address before any lookup, so a bypass entry that names an address does
not match a name that resolves to it. Manual mode without a host or port
fails closed: a target the proxy would carry fails as `network` /
`proxy_not_set` (transient, so retried) before any connection or lookup,
never direct; a loopback or bypassed target goes direct as in every mode
([§12.4](#124-configuration)). `localhost` and the names under
it, a target's or the proxy's own, are this machine (RFC 6761) in every
proxy mode: they are never looked up, so a hosts-file entry for one is
ignored, and connect to `127.0.0.1`, then `::1`, so no resolver can send
them past the proxy. A link or redirect to an unspecified address
(`0.0.0.0`, `::`, `::ffff:0.0.0.0`) is refused, since it names no host:
direct it would reach this machine, and through a proxy the proxy's. On
a direct connection, the unspecified addresses a name's lookup answers
are dropped before connecting; a name that resolves to them alone fails
as `network` / `unresolved_host`, and the job's log says it resolved
only to an unspecified address, naming the host. Through SOCKS5 with
remote DNS off, Bitwire looks the name up itself and drops them the same
way before choosing the address to send; through SOCKS5 with remote DNS,
or an HTTP or HTTPS proxy, the proxy looks the name up and nothing can
be checked. The proxy's own host keeps its lookup's answer whole, since
its address is the person's choice (A-105): a name for it that answers
`0.0.0.0` reaches this machine at the proxy's port, never a target
directly. A target that goes silent during its TLS handshake inside an
open tunnel is blamed on the proxy (`proxy_unreachable`), since the
request is still connecting. Each request takes the proxy setting in
effect when it is made, a running download's next request included; a
redirect or a sign-in's re-send is part of its request and finishes
under the setting the request started with. Connections are pooled per
setting, so none made under the old one carries a new request after a
change, and the old pools go once no request holds them. The proxy's
password is saved with `proxy.setPassword`, by `CredentialPort` under
`proxy.manual:<instance id>`, never in the database, a view, an event,
or a log line; the id is 128 random bits written once to `instance.id`
in the data folder, owner-only, so two engines on one account never
share an entry. `settings.get` shows only `proxy.manual.passwordSaved`
and `proxy.passwordRemoved`. The settings table keeps a mark beside the
settings, under `proxy.password_mark` (no migration): whether the store
may hold a password, and the SHA-256 of the proxy's kind, host, port and
user it was saved for, never a value of theirs. A password is sent only
to the very proxy it was saved for: any change of the four, by a write
or a fixed layer, makes it unsaved in that change, and it is deleted
after the change commits, beside it, so no write waits on the store
and a store that fails never refuses one. Until the delete succeeds the
password is never read, and the proxy's connector fails as
`proxy_sign_in_needed`; a delete that fails is tried again at the next
change or start, and the first start it fails at logs one fixed line.
The proxy's connector reads the password only through that guard
(2b). Through a plain `http` proxy, Basic and Digest will
cross the network in the clear, since the person chose that proxy;
nothing refuses it. Answering a `407` with the password and SOCKS5's
user and password sign-in are not built yet, nor are the system proxy
and PAC: `system` goes direct (F-2.5).

**File vault.** With `credentials.backend = "vault"` (headless installs
without a keychain), secrets live in `<data_dir>/vault`, encrypted with
XChaCha20-Poly1305 under a key read from the file named by
`credentials.vault_key_file`. The engine never falls back to the vault
silently. Portable mode (F-7.2, not built) must not use the OS keychain:
a key left there would outlive the portable folder on every host it ran
on, so its secrets, the request-context key included, go in the vault.

**Private downloads.** Whether a job is a private download (FEATURES
F-7.3) is a column, `jobs.private_download` (schema v31), that the add
sets and no later write changes; any value but 0 reads as private, so a
damaged row fails closed. It is `is_private_download` on the record, and
on the wire `job.add`'s `private`, shared or in an entry's own options
(the entry's wins), and the view's `isPrivate`; `job.update` refuses it.
Until it ends a private job is stored like any job, so it resumes after a
restart and **Retry** works. Nothing about it persists after it ends
except the downloaded file, and any trash item the person makes:
- Its row is deleted in the transaction that records its end, through the
  deletion `DeleteJob` and Forget use, which also erases its request
  context, log, last response, and add key. The event of that end is
  built from the batch before the row goes, so it still carries the name,
  and no window is left for a crash. It takes no place in the completion
  order. Before the engine serves a read, a start sweep deletes any
  private row a previous run left complete.
- `secure_delete` is on for every connection and FTS5's `secure-delete`
  for `jobs_fts`; a commit that deletes a private row merges the search
  index into one segment, which drops the row's words, marks the scrub
  owed, and empties the WAL; one a reader holds back is retried by the
  engine's scrub (§8.1).
- Its host's profile is never written; reading one stays.
- The backup written before a migration holds no private job (§8.1), of
  finished and unfinished jobs; a removed one's journal row is not yet
  covered.
- Its add key and fingerprint go with the row, so once it is gone the
  same link, and the same key, add again as new.
- A finished one is held in memory only, in a bounded set of at most
  1,000 entries never written to the store, the logs, or the crash
  reports, which the list's search and counts include and the duplicate
  checks leave out, until the person removes it or the engine stops,
  with Re-download (not yet: a finished one leaves the list as it
  completes, with `job.removed`).
- Removing an unfinished one forgets it, deleting its partial data at
  once, with Undo for 60 seconds that starts again from zero (not yet: it
  is removed as any job is, so the removal journal keeps its file's path
  until that work is done, outside the WAL truncation and the backup
  scrub).
- Its notifications never name it, and `job.state` says `isPrivate` (not
  yet).
- A private torrent stops its session for that torrent when its data is
  complete, and does not seed (not yet: `job.add` refuses torrents).
- No plugin event names it, and a plugin's add with `private` is refused
  (not yet: the plugin `engine` import is refused).
- Log lines about it carry its id alone, never its host (not yet: there is
  no log file; the engine's warnings about it name its id).
- The origin marker sets the quarantine flag without `kMDItemWhereFroms`,
  and `ZoneId=3` with no `HostUrl` or `ReferrerUrl`.

Its limits: memory may be paged to swap by the OS. Bitwire does not lock it.
OS backups and file-system snapshots taken while a private download runs,
such as Time Machine's or APFS, btrfs, or ZFS snapshots, can copy a
running private job's row and its partial file, and are outside
Bitwire's reach, so they can keep its link and name; Bitwire does not
exclude its data folder from them. A deleted file's blocks, such as a
scrub copy's or a truncated WAL's, are left to the file system.

### 12.4 Configuration

Layered, later wins: built-in defaults → `config.toml` in config dir →
settings stored in DB (`settings.patch`, `bitwire config set`) → environment
(`BITWIRE_*`) → CLI flags → managed policy. Managed policy
(`/etc/bitwire/policy.toml`, `/usr/local/etc/bitwire/policy.toml` on FreeBSD, macOS managed preferences, Windows
`HKLM\Software\Policies\Bitwire`) locks the keys it sets
([Managed policy](#managed-policy) below). The effective config
is inspectable via `bitwire config show --effective`. A variable or `--set`
writes a list as comma-separated text (`a.example, b.example`); empty text
is the empty list.

**`config.toml` is checked before it is read (A-167, #399).** It may send
traffic elsewhere, so a file others could change (on Unix others' or a
foreign group's write bit, or an access list that lets someone not trusted
change it: on Linux a named user's or group's entry with `w`, whatever the
mask, for anyone but the user, root or the user's own private group; on
macOS an allowing entry with a right that changes it, as §9.1 reads a folder
above; a list that cannot be read counts as one; on Windows an allowing
entry with a right to change it) refuses the start with 83, marked
`target: config`, `part: file`, and is left as it is. Bitwire's own folder for
it, the platform's `<config dir>/Bitwire` (`bitwire` on Linux) when that is
not the data folder, is checked by the same rule, `part: folder`, and made
owner-only when others may only read it. A list whose entries only read, and
a default list, are removed with the repair; one that lets others change the
file is never removed, unlike the data folder's (#648); any other folder, one
`--config-dir` names or a shared one such as `/etc`, is never changed. A file
others may only read is made owner-only; if that fails it is still read, and
the engine gives the typed start warning `{ kind: "config_not_private", path,
reason? }` in `settings.get`'s `startWarnings`: the file's path in full and
the system's reason, when it gave one (none when what it read back was
still open). The clients word it (P-139), and `bitwired` writes it with the
file by its role off a terminal. With no file nothing is checked, so **Start with default settings**,
which sets the file aside, answers both refusals. The app and the CLI give
the Product owner's sentence (P-136), naming the file, or for `part: folder`
its folder, as they asked for it: "Bitwire didn't start because other people
on this computer can change its settings file, {path}. Have its permissions
set so only your account can change it, or start with default settings.", or
"… the folder of its settings file, {path}. …". Bitwire makes neither the
folder nor the file, so there is nothing it creates to make owner-only.

| Key                            | Default       | Meaning                                              |
| ------------------------------ | ------------- | ---------------------------------------------------- |
| `connections.per_job`          | `8`           | Max concurrent range requests per job                |
| `connections.per_host`         | `16`          | Max connections to one host across jobs              |
| `connections.global`           | `64`          | Max connections overall                              |
| `connections.min_segment`      | `"1MiB"`      | Smallest range worth a connection                    |
| `connections.read_timeout`     | `"30s"`       | Silence, 5 s to 10 min, after which a request fails and is retried ([§7.2](#72-segmentation)) |
| `connections.stall_after`      | `"10s"`       | Silence, 1 s to 10 min and shorter than the read timeout, after which a connection shows as stalled |
| `limits.download`              | unlimited     | Global download cap per second, 1KB to 100GB, such as `"5MB"`; `null` or `"unlimited"` is none. Running downloads take a change at once ([§7.4](#74-bandwidth-control)) |
| `limits.upload`                | unlimited     | Global upload cap, the same way; with torrents       |
| `limits.presets`               | `["1MB", "5MB", "10MB"]` | Speed limit presets for tray and status bar (per second): at most 8, each 1KB to 100GB, kept slowest first and each once |
| `limits.auto`                  | `false`       | Delay-based yield ([§7.4](#74-bandwidth-control))    |
| `retry.max_attempts`           | `10`          | Per source, before it is dropped                     |
| `retry.base`, `retry.cap`      | `"1s"`, `"5m"`| Backoff bounds (full jitter)                         |
| `retry.max_after`              | `"1h"`        | Longest `Retry-After` honored; a longer one is cut to it (F-2.3) |
| `resume.on_remote_change`      | `"restart"`   | `restart`, `fail`, `trust`                           |
| `storage.preallocate`          | `"auto"`      | `auto`, `full`, `none`                               |
| `storage.conflict`             | `"rename"`    | `rename`, `overwrite`, `skip`, `fail`: what a job without its own policy does when a file has its name ([§7.5](#75-disk-io)) |
| `storage.default_dir`          | OS Downloads folder | Download folder when no queue or category folder applies |
| `storage.sort_by_category`     | `false`       | Use category folders (F-3.3)                         |
| `categories.builtin`           | the built-in categories | Every built-in category once: `{ id, name, extensions, folder? }` (F-3.3); a variable, flag, or registry value writes it as JSON |
| `categories.user`              | `[]`          | At most 64 of the person's categories, the same way, matched before the built-in ones |
| `checksum.sidecar_discovery`   | `false`       | `job.probe` looks for `{url}.sha256`, then `SHA256SUMS` in the URL's folder (FEATURES F-4.1) |
| `history.retention`            | `"forever"`   | `forever`, `"<N>d"` (1 to 36500), `"<N> items"` (1 to 1000000; `"1 item"` too); `Complete` jobs only, days from `ages_from` and items by `completion_seq`, applied by the engine at start, every 15 minutes, and on change, through the removal `job.remove` uses and with no undo (F-3.4) |
| `capture.min_size`             | `"1MiB"`      | Browser downloads below this stay in the browser     |
| `capture.site_rules`           | `[]`          | Per-site `always` or `never` capture                 |
| `clipboard.enabled`            | `false`       | Clipboard monitor                                    |
| `clipboard.extensions`         | `["iso", "zip", "dmg", "exe", "msi", "7z", "rar"]` | Extensions the clipboard monitor offers: at most 64, each 1 to 16 letters or digits, read without a dot and in lowercase, repeats dropped; an empty list offers nothing. Variables and `--set` list them between commas |
| `proxy.mode`                   | `"system"`    | `system`, `manual`, `none`; `manual` takes effect only with `proxy.manual.host` and `.port` set. A change that takes `manual` from having them to lacking one is refused (one that leaves it as it was is accepted); set without them by a layer no change writes (the file, a variable, a flag, the policy) or stored values that no longer load, it fails closed: every connection the proxy would carry fails as `network` / `proxy_not_set` without connecting, never through the system proxy and never direct, while loopback and bypassed targets go direct; the engine starts, with the typed start warning "A manual proxy is on without a host or port, so downloads that would use it can't connect." logged once (the diagnostics file is not built yet, so it reaches the log alone). `system` is not built yet (F-2.5): it connects directly |
| `proxy.manual.type`            | `"http"`      | `http` (requests in absolute form, CONNECT for `https` targets), `https` (the same over TLS to the proxy, its certificate always checked), `socks5` |
| `proxy.manual.host`, `.port`   | unset         | The manual proxy: a host name of at most 253 bytes (IDNA, lower case) or an IP address; a port from 1 to 65535 that is not on the Fetch standard's blocked-port list; `null` unsets either |
| `proxy.remote_dns`             | `true`        | A SOCKS5 proxy is sent the target's name, which Bitwire never looks up; an HTTP proxy is always sent the target's name |
| `proxy.manual.user`            | unset         | At most 256 bytes; the password is held by `CredentialPort`, not here, set with `proxy.setPassword`, and deleted when the user, the type, the host or the port changes ([§12.3](#123-security)) |
| `proxy.manual.passwordSaved`   | `false`       | Read only: whether the credential store holds a password for the proxy in effect ([§9.2](#92-protocol)) |
| `proxy.passwordRemoved`        | unset         | Read only: `write` or `fixedLayer`, why the engine deleted the last saved password ([§9.2](#92-protocol)) |
| `proxy.bypass`                 | `[]`          | At most 256 entries going direct: a host, `*.domain` or `.domain` (that domain and every name under it, on a label boundary), an IP address, or a CIDR range (an IPv4-mapped IPv6 address or range is kept as the IPv4 one); a trailing dot is dropped; matched on the target's name or address before any lookup; loopback (`localhost` and every name under it, 127.0.0.0/8, `::1`) always goes direct |
| `tls.insecure_hosts`           | `[]`          | Hosts exempt from certificate validation ([§12.3](#123-security)); set from any layer, like every key |
| `credentials.backend`, `credentials.vault_key_file` | `"keychain"`, unset | `keychain` or `vault` ([§12.3](#123-security)) |
| `engine.idle_exit`             | `"10m"`       | How long the engine runs idle before it exits ([§2](#2-system-context)): 1 minute to 24 hours, or `"never"`; `never` on headless installs |
| `events.progress_interval`     | `"250ms"`     | Default `job.progress` batching                      |
| `update.check`, `update.channel` | `true`, `"stable"` | Update checks                                 |
| `welcome.version`              | `0`           | The welcome flow last finished or skipped (F-5.1) |
| `telemetry.crash_reports`      | `false`       | Opt-in reporting: crash reports are written locally while on; nothing is sent (no destination yet) ([§12.2](#122-observability)) |
| `extract.max_ratio`, `extract.max_size` | `100`, `"64GiB"` | Archive-bomb limits for the `extract` step |
| `extract.passwords`            | empty         | Global archive password list; values held in `CredentialPort`, config stores references |
| `plugins.allow_sideload`       | `true`        | Permit packages that come from no registry (a local file or URL, signed or not); `false` refuses them all and hides **Install from file…** ([PLUGINS §9.2](PLUGINS.md#92-sideloading)) |
| `plugins.auto_update`          | `true`        | Auto-install updates with unchanged capabilities     |
| `plugins.registry_url`, `plugins.registry_keys` | official registry | Index location and trusted keys |
| `remote.enabled`, `remote.listen` | `false`, `"127.0.0.1:8617"` | Remote mode                         |
| `experimental.<flag>`          | `false`       | Feature flags ([FEATURES §8](FEATURES.md#8-feature-flags)) |

**A refused start.** `bitwired` that refuses to start ends with a
`bw_core::exit` status, and the first line it writes on stderr is the
marked one, `bitwired: refused: {"kind": …, "reason": …}`: the kind
(`already_running`, `newer_database`, `invalid_settings`,
`invalid_config_file`, `invalid_policy`, the three `data_folder_*` and
`others_can_change` of §9.1, or none) and the reason only,
such as the file or variable and the rule it breaks.
`invalid_config_file` is a `config.toml` that holds the value refused or
is not TOML, so setting it aside lets the engine start; it ends with
`invalid_settings`' status. A file that is not TOML is named by its line
and column and the parser's message, never its text; a value it holds
that is refused is named by its key, the line and column of the key, and
the rule, never the value, which is the person's (a list's entry by its
place in the list). Its own `bitwired: <reason>` line and its notices,
such as a `config.toml` it does not read, come after. The marked line
names each own path by its folder's role, and so do its own line and
its notices unless stderr is a terminal (§9.1); a client that started
the engine names the folders it asked for in the roles' place, as a
message to the person names the file it is about; the log's copy of the
refusal writes the home folder as `~` (FEATURES F-7.3). The engine's standard error is a
terminal only when a person starts `bitwired` themselves. When the app
or the CLI starts the engine, the starting process reads it, keeping its
first 8 KiB to explain a failed start, and discards the rest. A client
tells the refusal by its kind and never reads a path out of the reason.
The line is JSON, so a line break in the reason is escaped and the
reason never starts a line of its own; a reason longer than 1,024
characters is cut there and ends with `…`, so the line stays within the
8 KiB of stderr a client keeps. A client that started the engine reads
the refusal from the first line only, and only when it is the marked
one, and words it itself; no other line is ever taken for the refusal
(the CLI shows them with `-v`). A kind a client does not know is read as
an unknown refusal, with its reason kept.

**Start with default settings acts only on the failed start it was pressed
against (#462).** The window sends `seenGeneration`, the generation of the
Start failed it shows (§10.1). The shell decides under the start lock, the
one that serialises starts and restarts, before it touches `config.toml`:

| State under the lock | What the shell does | Reply to the window that pressed it |
| --- | --- | --- |
| A session is connected, of any generation (another window started the engine) | Nothing: `config.toml` is untouched and no call is cut; the window joins the running engine as on a reconnect | `skipped: connected` |
| Still the Start failed of `seenGeneration` | Sets `config.toml` aside and starts with defaults; the new generation begins | `started` |
| A newer state than that Start failed: a newer refusal, which every window was told, or a session that opened and ended since | Nothing: the window shows the current state, and a refusal that still offers the action can be pressed again | `skipped: newer_refusal` |
| A start or restart in progress | The press waits for the lock, then applies the rows above to what that start left | as above |

Only the window that pressed it is told the outcome; a skip is told to no
other window. A skip writes `start_with_defaults_skipped {reason: connected}`
or `start_with_defaults_skipped {reason: newer_refusal}` to the shell's log,
with no path. On the wire the reply is `{kind: "started", info, savedAs}` or
`{kind: "skipped", reason: "connected" | "newerRefusal"}`.

#### Managed policy

An administrator sets keys for the whole machine in one place per system,
read as the engine starts, whatever its data folder:

| System          | Where                                                                  | Shape |
| --------------- | ---------------------------------------------------------------------- | ----- |
| Linux           | `/etc/bitwire/policy.toml`                                             | TOML as in `config.toml`: tables or dotted keys |
| FreeBSD         | `/usr/local/etc/bitwire/policy.toml`, where FreeBSD keeps the configuration of software it does not ship | The same TOML |
| macOS           | `/Library/Managed Preferences/io.github.carlelieser.bitwire.plist`, the file a device-scope configuration profile for the app's bundle identifier writes; a profile installed for one user writes under that user's folder and is not read | A property list of dictionaries or dotted keys; strings, numbers, booleans, and arrays only |
| Windows         | Values under `HKEY_LOCAL_MACHINE\Software\Policies\Bitwire`          | One value per key, named by the dotted key: `REG_DWORD` for a number, or 0 or 1 for a switch; `REG_SZ` for text, or for a number or list written as a variable writes it (`3`, `a, b`); `REG_MULTI_SZ` for a list. Value names are read without regard to case, as the registry does. `REG_EXPAND_SZ` is refused: the engine expands no variables, so the value must be `REG_SZ`; any other type, and a subkey, is refused too. Text, a list's items, and value and subkey names are read strictly: one that is not Unicode (a lone surrogate) refuses the policy, never read as a replacement character |

No file or key is no policy. A key the policy names is locked: its value
is the policy's, `settings.get` reports its source as `policy` with the
file or key as origin, `settings.patch` refuses it, and `settings.reset`
refuses it when it names the key; a reset of every key resets the others
and leaves it as the policy sets it. A reset of every key also leaves
`categories.builtin` and `categories.user` as they are, since categories are
the person's own data, like queues and downloads; a reset that names one of
them still resets it. It leaves `welcome.version` as it is too, so
restoring every setting leaves the welcome flow finished; a reset that
names it clears it. A policy is read at start only, as `config.toml` is:
a change applies after the engine restarts. A policy that exists and
cannot be read (not TOML, not a property list, a value of
another type), or that names a value its key refuses, refuses the start
with the reason naming the file or key, and the exit status 79, which the
shell tells apart from an invalid setting (78) to say that an administrator
must act; the engine never runs without a policy that is there, since that
would lift what it locks. No error ever quotes a line of a settings-bearing
file, the managed policy included: an administrator's file can hold proxy
credentials or hosts. The refusal of a policy file that is not TOML names
the file's path, line, column and the kind of parse error, and nothing more:
the parser's message, which quotes none of it, or `not UTF-8` at the first
byte that is not. A property list that cannot be read is named by its path,
the reader's kind of fault and its byte offset.

A policy key this version has no setting for does not refuse the start: a
fleet policy may be written for a newer version, and may name keys of the
table above that are not built yet. The engine skips it, logs a warning
for it at start, and lists it in `settings.get` under `policy.ignoredKeys`
so an administrator can see what did not apply.

Keys that must agree (`retry.base` not longer than `retry.cap`,
`connections.stall_after` shorter than `connections.read_timeout`, and no
name in `categories.user` that gives a category of `categories.builtin`'s
folder) are checked as a whole, on the values in effect after every
layer. At start every stored key is read first, each checked alone, and
only then each rule. A rule the stored values break is not in effect: the
stored values of all its keys are left out, so each key takes another
layer's value or its default, the engine starts, and `settings.get`
lists `settings_pair_refused` with the keys left out once in
`startWarnings`. Layers drop from the lowest upward until the rule holds,
and the file's value stays: only stored keys are left out. Stored values
are never deleted for this: the engine keeps them, and a change that
touches a key of the rule is checked with them. A change
(`settings.patch`, `settings.reset`) is checked against the rule as it will
be stored: a key it does not write is its stored value, left out or not,
else its default, and a change of both keys is checked as that pair. A
change that breaks a rule is refused, with `data.pair`
`{ keys, other: { key, value, source } }` naming the other key's value and
where it comes from (`your settings`, `the default`, `config.toml`, or the
variable, flag or policy). A change that makes a left-out rule hold brings
the stored values into force at once, as one change, and withdraws the
warning. A rule a layer no change writes already breaks refuses no change.
A built-in category named as one of the person's is set aside, not the
person's: both stored lists stay, `categories.builtin` leaves the set-aside
one out, `builtin_category_set_aside` names the person's names, and the
built-in returns when the person renames theirs; a change that keeps a
clash is refused as a category. When a value of a layer below the policy
disagrees with a key the policy fixes, the policy wins and the engine starts:
that value is left out, the topmost layer's first, and listed in
`policy.ignoredKeys` with its layer and the reason `conflicts_with_policy`
(and in the start warning). Two keys the policy fixes that disagree refuse
the start, naming the policy and both keys. Any other disagreement, between
layers below the policy or in a change, is `invalid_input` naming both keys
and where each value comes from. A disagreement a variable, a flag or
the policy made never refuses a change to another key. `proxy.mode`
`manual` without `proxy.manual.host` or `.port` is a rule between those
three keys alone, checked on a change only, never at the start, and
failing closed (the table above): like every rule, a change, a patch or
a reset, is refused for it only when it brings the proxy into that
disagreement, the values in effect before it agreeing and those after it
not; one that leaves the proxy as it was, in disagreement or not, is
accepted. So under a fixed manual mode the host alone, then the port
alone, is accepted, and resetting every key is refused only when it would
forget a stored host and port the proxy uses.

## 13. Key dependencies

| Concern        | Choice                               | Rationale                                    |
| -------------- | ------------------------------------ | -------------------------------------------- |
| Async runtime  | `tokio`                              | Ecosystem, mature I/O                        |
| HTTP           | `hyper` 1.x + `hyper-util`, `h3`/`quinn` (feature) | Low-level control over connections and ranges |
| TLS            | `rustls` + `rustls-platform-verifier`| Memory safety, OS trust store                |
| FTP / SFTP     | `suppaftp` (async, rustls), `russh` + `russh-sftp` | Pure Rust, async                 |
| BitTorrent     | `libtorrent-rasterbar` 2.0 via `cxx`, vendored and statically linked | Only complete v1/v2/hybrid + uTP + DHT + LSD implementation (ADR-0007) |
| DB             | `rusqlite` (bundled SQLite, FTS5), `refinery` | Single-file, transactional, zero-ops |
| Bitmaps        | `roaring`                            | Compact segment maps                         |
| Hashing        | `blake3`, `sha2`, `md-5`, `sha1`     | Cover common published checksums             |
| Archives       | `zip`, `tar` + `flate2`/`bzip2`/`xz2`/`zstd`, `sevenz-rust2`, `unrar` (RARLAB UnRAR) | UnRAR is the only complete RAR5 decoder (solid, multi-volume, encryption, recovery records) |
| Secrets        | `keyring`, `chacha20poly1305`        | OS keychains; request-context and vault encryption |
| WASM           | `wasmtime`, `wasmtime-wasi`          | Component Model, WASI 0.2, fuel/epoch limits |
| Signatures     | `sigstore`, `minisign-verify`        | Plugin bundles; index and update signatures  |
| Desktop        | Tauri 2, SolidJS, Vite               | Small binaries, native webview, fast UI      |
| UI components  | Kobalte, TanStack Virtual            | Accessible, actively maintained Solid primitives; virtualized lists (ADR-0012) |
| Serialization  | `serde`, `schemars`                  | API schema generation                        |
| Unicode properties | `icu_properties` 2.4 with its compiled data (Unicode 18.0.0) | General_Category, Canonical_Combining_Class, Joining_Type, Extended_Pictographic, and Grapheme_Cluster_Break for the rule for invisible characters (§12.3), from the Unicode Consortium's ICU4X, already built in through `idna`; `api/text-rule.json` carries each of them to the front end, which uses none of its JavaScript engine's own `\p{…}` classes for the rule, so both read one Unicode version |
| OS notifications | `objc2-user-notifications` 0.3 (macOS), `windows` 0.62 with `windows-registry` 0.6 (Windows), `zbus` 5 on `org.freedesktop.Notifications` (Linux) | Posted by the shell, which outlives a hidden window. Buttons and click activation: on macOS from the banner and Notification Center; on Linux wherever the notification server shows actions; on Windows from the toast and the Action Center. Windows hands an activation from the Action Center only to a registered COM activator ("Activating toast notifications from desktop apps", Microsoft Learn), so at each start the shell registers for the current user, as the Windows App SDK does for unpackaged apps: an AppUserModelID of its own (the bundle identifier with `.notifications`, `.notifications.debug` for debug builds) whose `CustomActivator` names a class whose `LocalServer32` is the running executable, and it registers that class with `CoRegisterClassObject`. Nothing depends on the installers' Start menu shortcut, so a build that was never installed notifies the same. macOS and Windows (`ToastNotifier.Setting`) report whether notifications are on; Linux cannot. `tauri-plugin-notification` has actions on mobile only |
| Login item     | An XDG autostart entry (Linux), `windows-registry` 0.6 (Windows), a bundled launch agent through `SMAppService.agent` (macOS; its binding not yet built) | Each system's own item, written by Bitwire with no plugin: `tauri-plugin-autostart`'s macOS mechanisms are a LaunchAgent it writes to `~/Library/LaunchAgents` or AppleScript, not a bundled agent that Service Management registers, and its Linux fallback names the program inside an AppImage's mount |
| Clipboard      | `objc2-app-kit` (macOS), `windows-sys` (Windows), `x11rb` with XFixes, `wl-clipboard-rs` on data-control, and GTK (Linux) | A change signal from the system on each: the change counts of macOS and Windows, XFixes selection events, data-control `selection` events, and GTK's owner-change while focused where the compositor has no data-control; the `NSPasteboard` detect methods before a macOS read |

**OS notifications after Bitwire quits.** A notification stays in the
system's list only where a later run can act on it. On Windows, activating
a toast in the Action Center after Bitwire quit makes Windows start the
activator's `LocalServer32`, a new run that never showed it. So a finished
or failed job's toast carries what each part does in its arguments,
`{id} {part} {verb} {job}` (`open`, `reveal`, or `show`, and the job's
ULID); every other toast carries `{id} {part}`, and its links or jobs stay
in the run's memory. The arguments come from outside the process, so the
shell takes them only in exactly that form: the id `bitwire-` and 32
lowercase hexadecimal digits from the OS random source, the part
`default` or a button id of at most 16 lowercase letters, one of the three
verbs, and a job id as the engine writes it; anything else does nothing.
They grant a process of the same user nothing it could not do itself. A
run acts on a carried effect only for an id it did not show, and on any id
once, since Windows tells an activation on the screen both to the toast
and to the activator. Open and Reveal wait until the run first connects to
the engine; Show waits for the main window to take the jobs. Job toasts
are shown in the group `jobs`, the others in `run`, which the shell
removes at exit (`RunEvent::Exit`) and at start.

macOS starts Bitwire too, to deliver a response that comes after it quit,
but only to a `UNUserNotificationCenter` delegate set before the app
finishes launching. `mac-usernotifications` sets its own on a worker
thread at first use and drops a response that no waiter of its run
expects, so the shell calls UserNotifications itself through
`objc2-user-notifications` and sets its delegate in the setup, which Tauri
runs inside `applicationDidFinishLaunching:`. Each notification's
`userInfo` holds, under each part's id (`default` or the button's), the
arguments a toast carries for that part, in the same form; a response is
taken only when the string under the part it names is exactly that form
and names the response's own request identifier, and only within 24
hours of the notification's delivery date. The center keeps no expiry, so
each notification shown and each response heard removes every delivered
one whose delivery date is 24 hours ago or more. At exit the
shell removes every delivered notification that carries no job, whatever
its age, then waits up to two seconds for each of two listings of the
delivered ones, the second confirming that those are gone, since the
process ends right after; at start, every delivered one that carries no job, or was delivered 24 hours
ago or more, other than this run's. One category per set of buttons
(`wording::BUTTON_SETS`) is registered at start, all at once since a
registration replaces the earlier set; their buttons are foreground
actions, and no category asks for the dismiss action, with which a
dismissal after Bitwire quit would start it for nothing. Two copies of the
app with the same bundle identifier, such as a debug build beside the
installed one, share one Notification Center: macOS can start one copy to
deliver a response while the other runs, and the single-instance plugin
ends that start before its delegate is set, so the response is lost. On Linux the
notification server cannot start Bitwire, so the shell removes its
unanswered notifications at exit, with `CloseNotification` to the server
that showed each, waiting at most two seconds for the servers to answer
so that a stalled one does not hold up quitting.

**An elevated Bitwire on Windows** registers no activator: it writes the
AppUserModelID without `CustomActivator`, removing one an unelevated run
wrote, and does not call `CoRegisterClassObject`. Otherwise an activation
from the Action Center would make Windows start the `LocalServer32`
unelevated, where the single-instance check probably cannot open the
elevated run's mutex and so lets a second shell and tray run against the
same engine. Its toasts are answered only while on the screen, which
Settings says, and it removes all of its toasts at exit and at start.

**Uninstalling on Windows** removes what the shell registered: both
installers delete the AppUserModelID key and the release activator's class
key under `HKCU\Software\Classes`, and `notification.png` in the local data
folder (NSIS through `NSIS_HOOK_POSTUNINSTALL` in `windows/hooks.nsh`, the
MSI through the `windows/notifications.wxs` fragment). The Action Center's
history for the id stays until its toasts expire: removing it takes the
notification API, which neither installer can call.

**Portable mode** (FEATURES F-7.2, not built) leaves no registry key or
file outside its folder, and this registration writes both at every start.
A portable run must therefore skip it, which leaves its toasts answerable
only on the screen as an elevated run's are, or undo it when it quits; the
icon would then live in the portable folder.

`bw-adapter-torrent`'s `libtorrent` cargo feature compiles the vendored
libtorrent with Boost's headers and no OpenSSL: the engine announces to
trackers itself over its own HTTPS stack, and the adapter never passes
libtorrent a tracker or a web seed (ADR-0007 addendum). Builds without it
stay pure Rust.

## 14. Testing strategy

| Level            | Scope                                                         | Tooling                                   |
| ---------------- | ------------------------------------------------------------- | ----------------------------------------- |
| Unit             | State machine, segmentation planner, sanitizer, limiter       | `cargo nextest`, `proptest`               |
| Port contract    | Every adapter of a port passes the same suite                 | `bw-testkit::contract::<Port>`            |
| Integration      | Engine + real adapters against a fault-injecting server       | `bw-testkit` server: drops, stalls, wrong ranges, changing ETag, 429, corrupt bytes |
| Fuzz             | Header parsers, filename sanitizer, Metalink, playlists, torrent FFI boundary | `cargo-fuzz`              |
| Model (views)    | `bw-app::views` order, selection and consistency              | Seeded model test against an independent recompute; every interleaving of writes with snapshot rounds for small lists; a wire replica compared with `job.list`; a mutation table in the PR |
| API contract     | OpenRPC schema vs. server vs. generated TS client             | Schema snapshot + generated client tests  |
| E2E (web, extension) | Front-end flows against the web build, extension capture | Playwright against the web build with a real engine (all OSes); Playwright + `web-ext` for the extension |
| E2E (desktop)        | The real desktop app and engine, shell flows included | In a VM per platform reverted to a clean snapshot each run (ADR-0014): W3C WebDriver (`tauri-driver` on Windows and Linux; on macOS an embedded server under the non-default `qa-webdriver` feature, started by the app's `--qa-webdriver-port <port>` argument and listening on 127.0.0.1 only, never in a release build), OS-level steps by input the hypervisor sends, screenshots from the guest framebuffer; steps wait on stated conditions with bounds. arm64 guests only; x64 is not run |
| Performance      | Throughput, CPU, RSS, cold start; tracked per commit          | `xtask bench` on dedicated runners; 5% regression gate |

No test reaches the person's keychain. `.cargo/config.toml` sets
`BITWIRE_KEYCHAIN=memory` for every process cargo runs, each test and the
daemons a test starts, and the engine then keeps its secrets in memory; a
test in `bw-engine` and one in `bitwired` fail when it is unset, so a run
without it fails rather than reaching the system's store. Tests of the
credential store's callers use the fake `CredentialPort`; the one test of
the real keychain is ignored, run by hand, under its own service and
instance id.

## 15. Build and release

- Targets: `aarch64/x86_64-apple-darwin`, `x86_64/aarch64-pc-windows-msvc`,
  `x86_64/aarch64-unknown-linux-gnu`, plus `x86_64/aarch64-unknown-linux-musl`
  and `x86_64-unknown-freebsd` for the engine and CLI.
- Packages: `.dmg` (Developer ID signed, notarized), `.msi` (Authenticode
  signed) + `winget`, `.AppImage`, `.deb`, `.rpm`, Homebrew cask, Docker image
  for the headless engine.
- Channels: `stable` and `beta`. A `nightly` channel is out of scope through v0.3.
- SBOM (CycloneDX) and SLSA provenance attached to each release.
- Third-party licenses: every bundled component keeps its own license, listed
  in `THIRD_PARTY_LICENSES` inside each package. UnRAR is freeware that allows
  redistribution but forbids using its code to build a RAR compressor; it is
  linked only into `bw-adapter-post` behind the `rar` Cargo feature, which
  official builds enable. Distributions that exclude non-free code build
  without it; `extract` then fails RAR inputs with `post_process` ("RAR
  support not included in this build") and the UI says so.

**Updates.** The desktop bundle contains the app, `bitwired`, `bitwire`, and
`bitwire-nmhost`, and updates as one unit through the Tauri updater; artifacts are
signed with the project's Ed25519 (minisign-format) key and unsigned or
mis-signed updates are refused. An update is applied on the next app start or
after the user confirms: the shell calls `engine.shutdown`, the engine
checkpoints and exits, files are replaced, and jobs resume from their
checkpoints. One check or install runs at a time, holding the shell's updates
turn; whoever also takes the session lock takes the turn first. Connecting
installs a kept update only when it gets the turn at once: while a check is
saving a package or an install runs, it leaves the kept update alone and
connects without waiting (#461). Headless installs update through their package manager or image
tag. Clients of a different version keep working through `api.hello`
negotiation.

Release notes are plain text: the update offer shows the first 12 lines of a version's notes and links to the release's page (FEATURES F-5.1); Markdown is not rendered.

**Rollback.** Reinstalling the previous release is the rollback path; the
database is restored from the pre-migration backup
([§8.1](#81-engine-state-sqlite)). A `stable` release reaches
everyone at once: a staged rollout is out of scope, since its trigger, a crash
rate from people's machines, cannot exist (SPEC §8). A release candidate whose
soak misses a SPEC §8 target is not released.

## 16. Architecture decision records

All records below are accepted unless marked superseded. Every ADR has a long-form record in
`docs/adr/` ([index](adr/README.md)).

| ADR  | Decision                                                      | Rationale                                                                 |
| ---- | ------------------------------------------------------------- | ------------------------------------------------------------------------- |
| [0001](adr/0001-rust-engine-tauri-desktop-single-engine.md) | Rust engine + Tauri desktop, single engine per user           | Memory safety and performance; one owner of state for every client        |
| [0002](adr/0002-hexagonal-core-shared-ports.md) | Hexagonal core; built-ins implement the same ports as plugins | Keeps the roadmap additive and the plugin contract honest                 |
| [0003](adr/0003-json-rpc-only-client-interface.md) | JSON-RPC 2.0 over local IPC as the only client interface      | One documented surface for desktop, CLI, extension, and remote            |
| [0004](adr/0004-swarm-protocols-swarmport.md) | Swarm protocols implement `ProtocolPort` + `SwarmPort`        | Keeps storage, scheduling, and budgets core-owned without forcing peer swarms into single-source byte ranges |
| [0005](adr/0005-wasm-component-plugins.md) | WASM Component Model for plugins; no native plugins           | Sandboxing and one portable package for every platform                    |
| [0006](adr/0006-sqlite-roaring-segment-state.md) | SQLite + Roaring bitmaps for segment state                    | Transactional checkpoints in one file; compact maps for large files       |
| [0007](adr/0007-bittorrent-libtorrent-rasterbar.md) | BitTorrent on `libtorrent-rasterbar` 2.0 via `cxx`            | No Rust crate covers v2/hybrid, uTP, and LSD; its pluggable disk interface fits `StoragePort`. Cost: C++ toolchain, confined to one feature-gated crate |
| [0008](adr/0008-web-ui-shares-desktop-front-end.md) | Web UI is the desktop front end with a WebSocket transport    | One UI to build, test, and translate; parity by construction              |
| [0009](adr/0009-static-signed-plugin-registry.md) | Plugin registry is a Git-reviewed, signed static index on a CDN | Auditable history, no service to run or secure, mirrors are plain file copies; an OCI registry adds a client and an operated service for no benefit at this scale |
| [0010](adr/0010-mobile-tauri-shells.md) | Mobile clients are Tauri 2 mobile shells over the shared front end | A four-person team cannot maintain a second native UI; the engine links in-process on Android |
| [0011](adr/0011-shadcn-solid-components.md) | UI components come from `shadcn-solid`; TanStack Virtual for long lists. **Superseded by 0012** | Accessible Solid components for WCAG 2.2 AA (NFR-C3); copied components stay ours to fix; CSS-variable tokens carry themes and densities across desktop, web, and mobile |
| [0012](adr/0012-own-component-layer-on-kobalte.md) | UI components are Bitwire's own layer on Kobalte primitives; TanStack Virtual for long lists | `shadcn-solid` and other Solid ports of shadcn are outdated and unmaintained; Kobalte is actively maintained, provides WAI-ARIA behavior for WCAG 2.2 AA (NFR-C3), and is unstyled, so the look is fully ours. Wrapping it keeps screens independent of the library |
| [0013](adr/0013-engine-held-list-views.md) | The job list is a view the engine holds, ordered and versioned | The client cannot infer which read saw which change, so the engine owns membership, order, selection, and lost events and sends versioned positional changes; a client holds only its window |
| [0014](adr/0014-end-to-end-qa-in-vms.md) | End-to-end QA drives the real desktop app in a VM per platform, by W3C WebDriver and hypervisor input, with screenshots from the guest framebuffer | Evidence shows the real window from a known state without the developer's display or host permissions; Apple ships no WKWebView driver, so macOS uses an embedded server that no release build contains |
