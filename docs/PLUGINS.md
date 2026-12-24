# Bitwire — Plugin System

| Field       | Value                  |
| ----------- | ---------------------- |
| Status      | Final draft            |
| Version     | 1.1                    |
| Updated     | 2026-12-09             |
| WIT package | `bitwire:plugin@1.0.0` |

Plugins let third parties add protocols, link resolvers, request signers,
verifiers, post-processing steps, notifiers, event handlers, scheduled tasks,
and UI contributions without forking Bitwire. They run as sandboxed
WebAssembly components with deny-by-default capabilities.

Related: [ARCHITECTURE.md §6](ARCHITECTURE.md#6-ports) (ports) and
[§11](ARCHITECTURE.md#11-plugin-host) (host), [SPEC.md](SPEC.md) FR-X1–X5,
NFR-R5, NFR-S4.

---

## 1. Goals

1. **Safe by construction.** A plugin can only do what its granted
   capabilities allow. No plugin can read arbitrary files, open arbitrary
   sockets, or crash the engine.
2. **Same contract as built-ins.** Plugins implement the core's ports; the
   scheduler, limiter, storage, and verifier treat them identically.
3. **Language-neutral.** Anything that compiles to a WASM component works.
   First-class SDKs: Rust, TypeScript/JavaScript, Go.
4. **Stable.** The WIT package is semver-versioned and built to grow within a
   major ([§10](#10-versioning-and-compatibility)); the engine supports the
   current and previous major for at least 12 months.
5. **Portable.** One `.bwx` package runs on every platform the engine runs on;
   capabilities a platform lacks degrade predictably ([§12](#12-platform-support)).

### Non-goals

- Native (dylib) plugins. Rejected for safety and portability (ADR-0005).
- Plugins that render arbitrary HTML/JS into the desktop app. UI is declarative only.
- Swarm protocols. `SwarmPort` is not exposed to plugins in 1.0.
- Replacing core infrastructure: `StoragePort`, `StatePort`, and
  `CredentialPort` are not pluggable. Writing to remote storage is a
  post-processing step (upload), not a download target.
- Dependencies between plugins or calls from one plugin into another. Shared
  code is linked into each component at build time.
- DRM circumvention, credential harvesting, or ad injection; such plugins are
  rejected from the registry and blocklisted.

## 2. Plugin kinds

A plugin package provides one or more **extensions**. Each kind is one
exported interface of the WIT package; a package may declare several
extensions of the same kind, told apart by `name`, and the host passes that
name to every call.

| Kind              | Backs                    | Examples                                                       |
| ----------------- | ------------------------ | -------------------------------------------------------------- |
| `resolver`        | `ResolverPort`           | GitHub release assets, file-host direct links, galleries, `.nzb` files |
| `protocol`        | `ProtocolPort`           | IPFS gateway, WebDAV, Gemini, NNTP                             |
| `request-signer`  | `RequestSignerPort`      | S3 presigned URLs, CDN tokens, expiring-link refresh           |
| `verifier`        | `VerifyPort`             | xxHash, ed2k, signify signatures                               |
| `post-processor`  | `PostProcessPort`        | Subtitle fetch, image convert, upload to cloud, PAR2 repair    |
| `notifier`        | `NotifyPort`             | ntfy, Matrix, Discord webhook, email                           |
| `event-handler`   | `EventSink` subscriber   | Webhooks, auto-tagging, media-server rescan, stats export      |
| `scheduled`       | `bw-app` timer           | RSS/Atom feeds, release watchers, metered-quota tracking       |
| `ui`              | client contract          | Settings, job columns and panels, actions, add-dialog fields, sign-in |

Custom rule behavior is expressed as a post-processor step named in a rule's
`post` list (`plugin:<plugin-id>/<name>`); there is no separate rule extension
kind. `ui` is at most one per package.

## 3. Package format

A plugin is distributed as `<id>-<version>.bwx`: a zip (max 32 MiB) containing

```text
bitwire-plugin.toml      manifest (required)
plugin.wasm              WASM component (required)
icon.svg                 64×64 icon (optional)
locales/<lang>.ftl       Fluent strings (optional)
README.md, LICENSE       (required for registry)
signature.sigstore.json  Sigstore bundle over the package digest (required for registry)
```

The **package digest** is the SHA-256 of the lines `<sha256-hex>  <path>\n`
for every other file in the archive, sorted by path.

The host reads a package strictly:

- Only the files above, and a `locales/` folder entry, may appear; any other
  file or folder, a duplicate path, a link, an encrypted entry, or a path
  that is absolute, uses `\`, or climbs with `..` refuses the package. Two
  locale files whose tags differ only in case are a duplicate.
- The archive is one plain zip that both the host and any zip reader read
  alike: its end-of-central-directory record is its last 22 bytes, with no
  archive comment, and its central directory runs from the offset that
  record names up to it. Data before the archive (a zip reader's "archive
  offset") or after it, a comment, a second end record, and every zip64
  archive form (the zip64 end record and locator, or a `0xFFFF` count or
  `0xFFFFFFFF` offset in the end record) refuse the package; a package is
  far below the sizes zip64 exists for. Zip64 extra fields on an entry are
  read, since sizes are checked on the inflated bytes anyway.
- At most 256 files, which unpack to at most 64 MiB together. Sizes are
  counted on the bytes actually inflated, never on the sizes the archive
  claims, and a file with a limit of its own is inflated no further than
  it. The manifest is at most 64 KiB and `icon.svg` at most 64 KiB; locales
  are UTF-8.
- `icon.svg` is the plugin's own markup: a client shows it only as an
  image (an `<img>` source, which runs no script and loads nothing), or
  after sanitising it to drawing elements, never as live SVG in its own
  document.
- `plugin.wasm` must be a component that validates, and its exports must
  cover `lifecycle` and the interface of every `[[extension]]` kind, at the
  `api` version.
- Before it is validated or compiled, `plugin.wasm` is read for how much
  code it holds, across all its core modules, and refused as
  `code-too-large` past any of: 15,000 functions, 1 MiB in one function
  body, 10,000 locals in one function, 1,000,000 locals across all its
  functions, 16 MiB of code in all. A component
  counts toward the function limit every core function and core import,
  and each canonical function, a `canon lower` three times for the code
  Wasmtime generates for it. A resolver
  built by rustc and wit-bindgen (`crates/bw-plugin-host/fixtures/resolver`,
  which the plugin host's tests build for `wasm32-wasip2` on demand into
  `target/plugin-fixture`)
  counts 688 functions, 51 KiB in its largest, 1,145 locals in one
  function, 3,752 locals in all and 187 KiB of code at debug, and 357,
  7 KiB, 46, 581 and 63 KiB at release; the limits leave at least 8
  times the most it needs. At each limit, Wasmtime 51 compiled the component in 0.10 s with 42 MiB at
  peak (one function's bytes), 0.03 s and 23 MiB (locals), and 2.3 s and
  29 MiB (code in all); the fixture took 0.28 s and 45 MiB at debug,
  0.15 s and 18 MiB at release (load average 4 to 7). At the function
  limit it took 0.59 s and 105 MiB for 15,000 core functions, 0.31 s and
  71 MiB for 3,749 lowerings of distinct imports into one module, and
  1.7 s and 116 MiB for 2,499 lowerings of functions another component
  lifts, each needing a fused adapter, the costliest way to reach it
  (load average 13 to 16). With every limit reached at once (15,000
  functions through 1,000 such lowerings and 8,998 core functions,
  16 MiB of code, 1 MiB in one body, 10,000 locals in one function and
  1,000,000 in all) it took 1.8 s and 151 MiB (load average 9 to 10).
  Apple M1 Max, one run each, an optimized build
  with the host's Wasmtime configuration, while other builds ran.
- The manifest's `api` and `min-engine` are checked, and an id in the
  reserved `bitwire.*` namespace is refused for any package that does not
  ship with the engine, as the package is read: no step holds a package
  that skipped these checks ([§3.1](#31-manifest)).
- Each refusal has a typed kind (`package` errors of `plugin.install`).

### 3.1 Manifest

```toml
[plugin]
id          = "dev.example.github-releases"   # reverse-DNS, unique, immutable
name        = "GitHub Releases"
version     = "1.2.0"                           # semver
description = "Resolve GitHub release pages into their assets."
authors     = ["Example Dev <dev@example.dev>"]
license     = "MIT"
homepage    = "https://github.com/example/bw-github-releases"
api         = "1.0.0"                           # bitwire:plugin version it targets
min-engine  = "0.2.0"

[[extension]]
kind  = "resolver"
name  = "releases"
match = ["https://github.com/*/*/releases/*"]   # URL globs the host pre-filters on

[[extension]]
kind     = "scheduled"
name     = "watch"
interval = "6h"

[[extension]]
kind  = "post-processor"
name  = "verify-assets"
scope = "job"

[[extension]]
kind  = "ui"

[capabilities]
network     = { hosts = ["github.com", "api.github.com", "objects.githubusercontent.com"] }
credentials = { keys = ["github-token"], purpose = "Raise API rate limits" }
storage     = { quota = "1MiB" }
engine      = { jobs = "write" }                # the `engine.jobs` capability
exec        = { programs = ["gpg"], optional = true }

[limits]                       # optional; cannot exceed host maximums
memory   = "64MiB"
timeout  = "10s"               # per call
```

- `[plugin]` requires `id`, `name`, `version`, `api`, and `min-engine`;
  `description`, `authors`, `license`, and `homepage` (an `http(s)` URL) are
  optional here, and the registry requires a license ([§9.3](#93-review-policy-summary)).
- `id` is reverse-DNS: two or more labels joined by `.`, each label 1 to 63
  of `a`–`z`, `0`–`9`, and `-`, neither starting nor ending with `-`, at
  most 128 characters in all. So an id never holds `/`, `:`, a quote, a
  bracket, an upper-case letter, or `_`, and names such as `__proto__` or
  `constructor` cannot be ids. A package whose id breaks this is refused
  at install.
- The `bitwire.*` id namespace is reserved for first-party plugins; a
  sideloaded package may not use it.
- `api` must equal the `bitwire:plugin` version the engine implements while
  the package is a release candidate ([§10](#10-versioning-and-compatibility));
  `min-engine` is compared with the engine's own version by major,
  minor, and patch alone: a pre-release part on either side is
  ignored, so a `-dev` or `-rc` build of a release takes the plugins
  that release takes.
- A key the format does not define is refused, and so is a key of another
  extension kind (`interval` on a resolver). Strings hold at most 1,024
  bytes and lists at most 64 items; there are at most 64 extensions.
- `name` is `[a-z0-9-]{1,32}`, unique per kind within the package, and
  defaults to `main`. `plugin:<id>` in a rule means `plugin:<id>/main`;
  everywhere the API names an extension (`job.add`'s `answers` and
  `stepOptions`, `job.planSteps`) it is written in full, `plugin:<id>/<name>`.
- Every `[[extension]]` must correspond to an exported interface, or the
  package is rejected at install.
- Any capability may be marked `optional = true`: install succeeds without
  it, and calls that need it fail with `host-error.unsupported` or
  `host-error.denied` ([§12](#12-platform-support)).

Keys per kind:

| Kind             | Required                                   | Optional                                       |
| ---------------- | ------------------------------------------ | ---------------------------------------------- |
| `resolver`       | at least one of `match`, `mime`, `extensions`, `magnet = true` | `resolve-again-depth` (≤ 3)   |
| `protocol`       | `match`                                    | —                                              |
| `request-signer` | `match`                                    | —                                              |
| `verifier`       | at least one of `algorithms`, `signatures` | —                                              |
| `post-processor` | —                                          | `scope` (`resource` default, `job`, `batch`)   |
| `notifier`       | —                                          | —                                              |
| `event-handler`  | `events`                                   | `when` (a `when` predicate, [§7.3](#73-when-predicates)) |
| `scheduled`      | `interval` (≥ 5 min)                       | `run-on-start` (default false)                  |
| `ui`             | —                                          | —                                              |

- `match` globs let the host answer adapter selection without instantiating
  the plugin ([ARCHITECTURE §6.6](ARCHITECTURE.md#66-adapter-registry)); a
  job's request context is passed only for URLs that match them.
- `mime` (e.g. `["application/x-nzb"]`) dispatches a URL to the resolver
  after the core's probe reports that content type; `extensions`
  (e.g. `[".nzb"]`) matches local files and URL paths; `magnet = true`
  receives magnet links.
- A `match` glob is `<scheme>://<host>[:<port>][<path>]`. The host is a
  host pattern of [§4](#4-capabilities) ("Host patterns"): a name, `*.` and
  a name (its subdomains, not the name itself), or `*` (any host: a
  scheme-only glob). In the path, `*` matches any run of
  characters, `/` included, against the path and query; a glob without a
  path matches every path.
- An `extensions` entry is `.` and up to 16 letters, digits, and dots,
  matched without regard to case against the end of a file name or URL
  path. Claims by `extensions` and `magnet` are scheme-level, so a built-in
  that handles the same input wins ([ARCHITECTURE §6.6](ARCHITECTURE.md#66-adapter-registry)).
- Each capability is a table: `notify = {}`, `files.read = {}` (a dotted
  key), `engine = { jobs = "write" }`. `hosts` is a list of host patterns
  like those of `match`, or the string `"*"`. `storage.quota` defaults to
  the 1 MiB of [§3.2](#32-limits).
- `[limits] timeout` sets the timeout of every call the plugin receives,
  each capped at that call's host maximum; without it each call has its
  default.
- `events` lists engine event kinds: `job.added`, `job.state`, `job.updated`,
  `job.removed`, `job.completed`, `job.failed`.

### 3.2 Limits

| Limit                                   | Default        | Host maximum |
| --------------------------------------- | -------------- | ------------ |
| Memory per instance                     | 64 MiB         | 256 MiB      |
| Call timeout (`resolve`, `probe`, `open`, `send`, `on-event`, `ui`, `lifecycle`, `verify-signature`) | 10 s | 60 s |
| Call timeout (`sign`, `refresh`)        | 1 s            | 5 s          |
| Call timeout (`scheduled.run`)          | 60 s           | 10 min       |
| Call timeout (`post-processor.run`)     | 10 min         | 60 min       |
| Idle timeout per `transfer.read`, `hasher.update` | 30 s  | 60 s         |
| Grace after cancellation                | 10 s           | 10 s         |
| Concurrent instances per plugin         | 2 (16 for `protocol`, 4 for `request-signer`) | 32 |
| Pending events per plugin               | 1,024          | 1,024        |
| Opaque `state` blob                     | 64 KiB         | 64 KiB       |
| KV store: key / value / total           | 256 B / 64 KiB / 1 MiB (cookie jars count) | total 16 MiB |
| `exec.run` captured output per stream   | 1 MiB          | 1 MiB        |
| `exec.spawn` output                     | streamed, unbounded | —       |
| UI schema document / form document      | 64 KiB         | 64 KiB       |
| CPU (fuel) per call                     | 5 × 10⁹ units  | 5 × 10⁹ units |
| Log line / lines per call / lines kept  | 2 KiB / 100 (then one "dropped" line) / 1,000 per plugin | same |
| stdout and stderr between drains        | 16 KiB, then dropped | 16 KiB |

Log lines are redacted before they are kept: a URL is cut to its scheme,
host, and port, as in the job log, and the line is shown by the rule of
[§7.5](#75-client-contract) for plugin text (`texts` in
`api/plugin-ui-cases.json`: Cc, Cf, Zl and Zp left out, ends trimmed), so
a message cannot start a forged line or reorder one. The guest's stdout
and stderr are drained into the log after every call, at most 16 KiB of
each between drains, one log line per line.

- The KV total counts every live key of the plugin as its key's bytes, its
  value's bytes, and 64 bytes for the row, so a store of empty values is
  bounded too. The store keeps the total with each write, so a write costs
  the same however many keys the plugin holds. A key over 256 bytes or a value over 64 KiB is refused
  (`host-error.invalid`) before it reaches the store. A write first drops
  the plugin's expired keys, and they stay dropped when the write is then
  refused for the quota (`host-error.quota-exceeded`).
- `kv.list-keys` pages through the keys of a prefix in byte order: the
  keys after `after` only, at most `limit` of them, and a reply stops before its
  keys' bytes pass 64 KiB. An empty list means there are no more. The
  store reads a page by range on the plugin and key, so a page costs the
  same however many keys lie outside it, and each key returned costs the
  call fuel at what its row counts against the quota: its bytes and 64.
  `limit` must be 1 to 1,000; any other value is refused (`invalid`).
- `log.write` and the `kv` imports take their host work off the call's
  fuel before the guest runs again, so the guest code after them runs only
  on what is left, and a call whose host work passes the fuel left ends out
  of fuel. The 1,000 units of any other import (WASI, `net`, `progress`) are
  checked against the fuel left and taken at the next `log` or `kv` import.

## 4. Capabilities

Capabilities are declared in the manifest, shown to the user at install, and
enforced by the host on every import call. Anything not declared is denied.
An update that adds capabilities requires re-approval; until approved, the
old version keeps running.

| Capability     | Grants                                                         | Scope parameters                       | Risk shown to user |
| -------------- | -------------------------------------------------------------- | -------------------------------------- | ------------------ |
| `network`      | Outbound HTTP(S) via `bitwire:plugin/http`                      | `hosts` allowlist (globs) or `"*"`; `local`; hosts from `url` settings fields | Medium / High for `*` or `local` |
| `sockets`      | TCP/UDP, name lookup (`wasi:sockets`), and `bitwire:plugin/tls` | `hosts`, `ports`; hosts from `url` settings fields | High |
| `credentials`  | Read/write named secrets via `bitwire:plugin/credentials`       | `keys`, `purpose`                      | Medium             |
| `storage`      | Private key-value store and cookie jars via `bitwire:plugin/kv`, `http` | `quota`                         | Low                |
| `files.read`   | Read this call's files under `/job` (post-processors, verifiers) | implicit per call                     | Low                |
| `files.write`  | Create and modify files under `/job`                            | implicit per call                      | Medium             |
| `files.fs`     | Pre-opened directories under `/mnt/<name>` (`wasi:filesystem`)  | user-picked directories                | High               |
| `exec`         | Run a host binary by declared name via `bitwire:plugin/exec`    | `programs` allowlist                   | High               |
| `engine.jobs`  | Engine API and events via `bitwire:plugin/engine`               | `"read"`, `"write"`, or `"control"`     | Medium / High for `control` |
| `notify`       | Show OS notifications via `bitwire:plugin/notifications`        | —                                      | Low                |

Always available, no grant: `log`, `progress`, the `/input` directory of a
resolver call, and the client effects an action returns
([§7.4](#74-actions-and-effects)). `net` is available with `network` or
`sockets`.

Rules:

- `http` requests go through the engine's HTTP stack, so they honor proxy
  settings, TLS validation, and per-host connection limits, and are
  attributed to the plugin in logs. Redirects are followed only to granted
  hosts.
- **Private addresses.** Loopback, private (RFC 1918, ULA), link-local, and
  CGNAT addresses are refused unless the host was granted with
  `local = true` or entered by the user in a `url` field. The check runs on
  the resolved address of every connection, including redirects, so DNS
  rebinding cannot reach them.
- **User-chosen hosts.** A `url` settings field with `grant = "network"` or
  `grant = "sockets"` adds its host (and port) to the grant when the user
  saves it, after a confirmation that names the host. Changing the field
  replaces that host; the Permissions tab lists it. The place is the URL's
  host in Punycode, lower case, without a user name or password and without
  one trailing dot (`example.com.` is `example.com`), read the same way for
  every scheme: the host of a `tcp`, `udp`, `irc`, or `ssh` address, as
  typed with its percent-escapes, is read as the host of an `http` address
  would be, never decoded first. So an escape of a character no host may
  hold makes it no host (`tcp://evil.com%2F.good.com:1`,
  `tcp://good.com%40evil.com:1`, `tcp://evil.com%3A80:1`, `tcp://a%00b:1`):
  the field refuses it (`notAUrl`) and it adds no place. So does a host
  with an empty label once the one trailing dot is dropped (`tcp://..:1`,
  `tcp://good.com..:1`, `https://a..b/`): it is no host, never `.` or
  `good.com.`. A numeric host is
  shown and granted in its canonical dotted form (`tcp://2130706433:22` and
  `tcp://0x7f.1:22` are `127.0.0.1`), an IPv6 one in brackets as the WHATWG
  URL Standard serializes it: lower case, RFC 5952's shortest form, and
  every group in hexadecimal, an IPv4-mapped address included
  (`[::ffff:127.0.0.1]` is `[::ffff:7f00:1]`, never the dotted tail an
  operating system may print). The address the plugin later connects to
  (an `http` request's URL, a `sockets` connection's host) is read by this
  same rule before it is compared with the grant, so `tcp://exa%6dple.com:1`
  and `tcp://example.com:1` are one place. Port 0 reaches nothing, so the field refuses it
  (`portZero`) and it adds no place. `network`
  grants the host on any port, `sockets` the host on the URL's port, or the
  scheme's default (80 for `http`/`ws`, 443 for `https`/`wss`); every other
  scheme has none, so a `sockets` field's address of one must name its port
  (`portRequired` until it does) and adds no place without one. A place is
  already reached when a `hosts` entry names it (`*` any host, `*.example.com`
  any host under `example.com` but not `example.com` itself) with, for
  `sockets`, its port in `ports` (no `ports`: any port), when `network = "*"`
  covers it (not for `sockets`), or when a field added it before; a
  capability the device lacks reaches nothing. Client and engine read this
  the same way (`grants` in `api/plugin-ui-cases.json`).
- **Host patterns.** A `hosts` entry, and a `match` glob's host, is `*`; a
  host written as the rule above reads it (a name in lower-case Punycode,
  or a dotted IPv4 address, so never `0x7f.1`, `2130706433`, `Example.com`,
  or a trailing dot); or `*.` and a name of at least two labels
  (`*.example.com`, never `*.com`). Labels hold at most 63 bytes and a
  name at most 253. Anything else refuses the manifest (`invalidGlob`).
  `*.<name>` covers names under it and never an IP address, so `*.1` and
  `*.0.1` are no patterns. The host a pattern is compared with is read by
  the rule above first, so `good.com.` is `good.com` and `good.com..` is no
  host, reached by no pattern; a client given a pattern it would refuse
  reads it as covering nothing.
- `sockets` traffic does not pass through the engine's HTTP stack or proxy;
  the install dialog says so. `net.proxy-for` tells a plugin which proxy
  applies so it can tunnel itself; proxy credentials are never exposed.
- `tls` connects with the engine's TLS stack (platform verifier,
  `tls.insecure_hosts`), so socket plugins need not ship trust roots.
- Credentials are namespaced by plugin id; a plugin can never read another
  plugin's or the user's job credentials.
- `/job` is a per-call staging directory on the target volume that contains
  only the call's files (hard links, or a rename where links are
  unsupported). A plugin never sees the rest of the download directory.
- `/input` is a read-only directory holding only the local file a resolver
  was asked to resolve.
- `files.fs` directories enter the grant only through a `path` settings field
  the user fills in ([§7](#7-declarative-ui)).
- `exec` resolves `programs` against `PATH` at grant time and pins the
  absolute path; arguments are passed as an array (no shell). Arguments under
  `/job` or `/mnt` are translated to host paths; the working directory is the
  staging directory. The child gets an empty environment plus `PATH` and the
  variables the call passes.
- `engine.jobs`: `read` lists jobs and receives events; `write` adds jobs and
  edits name, category, tags, and the plugin's own metadata; `control` also
  pauses, resumes, retries, and removes any job, pauses queues, and sets
  global limits. Private jobs are never visible to plugins through the engine
  API or events.
- High-risk capabilities show an explicit warning and are never auto-granted,
  even on update from a verified publisher.

## 5. Host integration

```text
                       ┌─────────────────── bitwired ───────────────────┐
  ProtocolPort ◄───────┤  PluginProtocolAdapter ──┐                      │
  ResolverPort ◄───────┤  PluginResolverAdapter ──┤                      │
  RequestSignerPort ◄──┤  PluginSignerAdapter ────┤                      │
  VerifyPort ◄─────────┤  PluginVerifyAdapter ────┼─► Instance pool ──────┼─► Wasmtime Store
  PostProcessPort ◄────┤  PluginPostAdapter ──────┤   (per plugin)       │    (fuel, epoch,
  NotifyPort ◄─────────┤  PluginNotifyAdapter ────┤                      │     memory limit)
  EventSink ──────────►┤  PluginEventDispatcher ──┤                      │
  bw-app timers ──────►┤  PluginTaskRunner ───────┘                      │
                       │  Capability broker ◄── host imports ◄───────────┤
                       └─────────────────────────────────────────────────┘
```

- **Compilation**: components are compiled from the stored package each
  time the engine starts them, one at a time and off the change lock
  ([§8.1](#81-sideloaded-plugins-in-this-engine)); nothing compiled is kept on disk, since
  Wasmtime loads compiled code safely only when it is exactly what it
  wrote, which a file in the data folder cannot promise. Cranelift where the platform allows runtime code
  generation; Wasmtime's Pulley interpreter elsewhere ([§12](#12-platform-support)).
- **Instances**: a pool per plugin ([§3.2](#32-limits)), evicted after 60 s
  idle. Instances keep no state between calls except through `kv`, the
  opaque `state` blobs the host carries ([§5.2](#52-resolution-and-sources)),
  and resources a call returned (`transfer`, `hasher`, `process`), which pin
  their instance until dropped. `lifecycle.init` runs once per new instance.
- **Limits**: memory cap per store (all its memories and tables together,
  a table element counted at the size of a pointer; a growth past it traps
  at once); fuel caps CPU for resolver, signer, and UI calls; epoch
  interruption bounds how long a call holds one of the engine's threads
  and ends it at its wall-time timeout. One OS thread per plugin host
  advances Wasmtime's epoch every 10 ms so a running guest yields; the
  timeout itself is measured on the engine's clock. The thread only
  ticks; it sits behind the host's epoch-ticker port (tests tick by hand),
  is started with the first call in flight and stopped with the last, so
  no thread ticks while no plugin call runs. Once the host drops, a new
  call is refused, and the thread ticks on only until the last call
  already in flight ends, which that call's timeout bounds. A guest yields to the engine's
  runtime at its first epoch check (a function entry or a loop header)
  after each tick. At each yield the call's timeout, measured on the
  engine's injected clock, is looked at before the guest runs again. A
  call thus holds an engine thread for at most one tick and the
  instruction it is running, and ends at its first epoch check after its
  timeout is seen, within one tick plus the runtime's timer latency. One
  instruction runs to its end: the longest is a `memory.fill` or
  `memory.copy` of the whole memory, measured at 22 ms for 256 MiB, the
  host maximum, and 5 ms for the 64 MiB default (first touch of the
  pages; 5 ms and 1.5 ms after; Apple M1 Max). A host import costs 1,000 units of fuel,
  `log.write` and the `kv` imports one more per byte they take or hand
  back (`kv.list-keys` 64 more for each key, [§3.2](#32-limits)), and
  the guest also yields every 100,000 units. A component may create at
  most 64 instances, 64 tables of 2²⁰ elements, and 16
  memories; a store holds at most 1,024 resources (streams, pollables);
  one `get-random-bytes` call returns at most 64 KiB; the native stack is
  512 KiB, and deeper recursion traps. A resolver built by a real
  toolchain runs within all of these at debug and at release.
- **Host memory outside the cap**: the memory cap counts the guest's
  memories and tables; the host also holds, per plugin, its compiled
  code, bounded by the code limits of [§3](#3-package-format) (at most
  151 MiB while compiling, measured once, on an Apple M1 Max under load, at every limit at once); per store,
  at most
  1,024 resources and 1,024 component-model handles (Wasmtime's default
  of 100,000 lowered to the resources' count); and, per import call, the
  arguments it lifts out of the guest: at most 65,792 bytes, a `kv.set`
  key and value at their limits, past which the call traps
  (`HostcallFuelExhausted`) before the host copies any of it, whether or
  not this host provides the import. The plugin log keeps at most 1,000
  lines and stdout and stderr 16 KiB each between drains.
- **Features**: the host sets every WebAssembly feature itself rather
  than taking a Wasmtime release's defaults. It enables the component
  model, multi-value, bulk memory, extended constants, SIMD, relaxed SIMD
  (deterministic, so a plugin cannot tell hosts apart), and multiple
  memories; shared memory and threads, 64-bit memories, tail calls, GC,
  stack switching, and the component-model extensions beyond WASI 0.2's
  are refused when the component is compiled.
- **Linking**: a component is linked when it is compiled, so one that
  imports anything outside WASI 0.2 and `bitwire:plugin` is refused before
  it runs. An import whose capability is missing returns
  `host-error.denied`, or `host-error.unsupported` when this host does not
  provide it, granted or not; `net`, which has no error to return, traps,
  and the call ends as `capability_denied`, its denial `unsupported` while
  neither `network` nor `sockets` is provided.
- **Cancellation**: when a job is paused or removed, or the engine stops,
  during a call, `progress.is-cancelled` turns true and blocking host imports
  return `host-error.cancelled`; after the grace period the call is
  interrupted.
- **Faults**: trap, timeout, or limit breach → the call returns
  `PluginError::Fault`, the job sees a normal adapter error (retryable per
  policy), and the fault counter increments. 5 faults in 10 minutes disables
  the plugin and notifies the user.
- **Async**: plugins target WASI 0.2 and see blocking calls; the host runs
  each call on a Wasmtime fiber, so a blocked plugin never blocks an engine
  thread.
- **WASI base**: clocks and random are provided; arguments and environment
  are empty; stdout/stderr go to the plugin log; the filesystem has no
  preopens and sockets are refused unless the matching capability is granted.

### 5.1 Transfers, signing, and verification

**Protocol plugins.** The core plans segments from `probe-result` exactly as
for built-ins. For each segment the host calls `open` on its own instance and
pulls bytes with `transfer.read`. The core paces what each read hands
over as it paces a built-in's streams, so the host acquires no tokens
itself; a guest runs only while called, so pacing reads paces its
upstream. Storage, checkpointing, and verification stay in
the core. `max-connections` caps the segment count, as does the instance
limit.

**Request signers.** For sources whose URL matches a signer's `match`, the
built-in `http` adapter calls `sign` before each range request (not per
chunk) and sends the returned URL and headers. A result with `valid-until`
is reused for that source until 30 s before it expires. On HTTP 401, 403, or
410, or a `link_expired` error, the adapter calls `refresh` once; a new URL
replaces the source's locator, and `none` demotes the source. Signer faults
are transient errors for that source.

**Verifiers.** The core computes MD5, SHA-1, SHA-256, SHA-512, and BLAKE3
itself, and checks OpenPGP, minisign, and Sigstore signatures. A checksum or
signature with any other `algorithms` / `signatures` value is handed to the
verifier that declares it: during `Verifying` the core streams the finalized
file into a `hasher` and compares `finish()` with the expected hex, and calls
`verify-signature` with the file staged under `/job`. A checksum no installed
verifier understands is shown as "Unsupported algorithm" and not enforced.

### 5.2 Resolution and sources

- **Inputs.** A resolver receives a `locator`: a URL, a magnet link, or a
  local file (staged read-only under `/input`). URL dispatch uses `match`;
  if no resolver matched and the core's probe reports a MIME type listed in
  a resolver's `mime`, the job returns to `Resolving` with that resolver and
  `probed-mime` set.
- **Layout.** `relative-path` places a resource below the job's folder
  (sanitized like any filename; `..` and absolute paths are rejected), so
  galleries and folder listings keep their structure.
- **Nested resolution.** A resource with `is-resolvable = true` is passed
  through resolver selection again, up to `resolve-again-depth` (default 1,
  max 3). A URL already seen in the chain is not resolved again.
- **Expiry.** Before opening a source within 60 s of its `expires-at`, or on
  `link_expired`, the core re-runs the resolver for the job's input and
  matches resources by `relative-path`, then name, to refresh their URLs
  (`job.refreshSource` does the same on demand).
- **State.** A resource's `state` is passed to `probe`; a `probe-result`
  `state` replaces it and is passed to every `open` of that source. Blobs are
  stored encrypted with the request context and deleted with the job.
- **Answers.** The add dialog's answers for a job are keyed by one
  resolver, `plugin:<id>/<name>` ([§7.5](#75-client-contract) "The add
  dialog"), and are passed in `request-context.answers` to that resolver
  alone. At run time they are dropped unless the job's own probe selects
  that resolver: when the registry, given what that probe found, comes to
  another resolver first, or the resolver answers `not-applicable` and
  another takes over, the answers reach no plugin; they are dropped, and
  the job is not refused.
- **Suggested steps.** `resolution.post` is appended to the job's pipeline
  unless a rule sets `post`; the selection dialog lists the suggested steps
  (F-1.6). They exist only after `resolve`, once the job does, so the add
  dialog never shows them: their `stepOptions` fields are asked in the
  selection dialog, and until it is built a suggested step runs with the
  options its `step-ref` carries.
- **Signatures.** `signature-url` is downloaded with the resource and checked
  as in F-4.3.

### 5.3 Post-processing scopes

| `scope`    | Runs                                                          | `files`                                 |
| ---------- | ------------------------------------------------------------- | --------------------------------------- |
| `resource` | Once per resource (default)                                   | That resource's current file            |
| `job`      | Once per job, after all its resources are finalized           | Every selected resource of the job      |
| `batch`    | Once per batch (F-1.5) when every job in it reached this step | Every file of every job in the batch    |

- Each step's `files` output is the next step's input; an empty list passes
  the inputs through unchanged. Paths listed in `removed` are deleted from
  the job's results. A `resource` step that follows a `job` step runs once
  per output file.
- A **batch** is the jobs one `job.add` call adds (F-1.5): a pasted list,
  an imported file, and a pattern's expansion are each one call, so one
  batch, while they fit in one call (10,000 inputs, 12 MiB of them from the
  add dialog); more is several calls, so several batches, and the step runs
  once for each. A `batch` step runs once for the jobs of the batch whose
  pipeline holds it, with one set of options: the call's
  `options.stepOptions` for it, never an entry's ([§7.5](#75-client-contract)
  "The add dialog").
- **Which steps a job runs.** The rules plan a job's pipeline as it is
  added, from the facts its entry carries (FEATURES F-3.6 "Facts at the
  add"), the same facts `job.planSteps` takes, so the add plans the steps
  the plan answered. When the job's own first response gives a type, size,
  or name that differs from them, the rules are judged again with the true
  facts, once, before any step runs ("Facts from the job"), and the
  pipeline is final from then; nothing else a rule applied at add changes.
  The add's `stepOptions`, an entry's and the call's, are stored with the
  job keyed by step and laid over whichever steps are in the final
  pipeline; values for a step not in it are dropped at that point, not at
  add, and the job's detail shows nothing for them. A `batch` step runs for
  the jobs of the batch whose final pipeline holds it.
- A `batch` step holds each job in `PostProcessing` until the last job of the
  batch arrives; jobs outside a batch run it with `job` scope. If the step
  fails, every job in the batch fails with its error.
- Steps report progress with `progress.report`; the detail pane shows it as
  "Running {n}%".

### 5.4 Events and scheduled tasks

- **Events.** Each `event-handler` extension receives the kinds it declared,
  filtered by its `when` predicate, in order per job and at most once per
  event. Delivery is asynchronous and never delays the engine. If the
  plugin's queue overflows, older events are dropped and the next delivery is
  a `resync` event; the handler re-reads state with `engine.list-jobs`.
  Requires `engine.jobs` (`read` or higher).
- **Notifiers** receive the triggering `engine-event` with each job
  notification, so they can format structured payloads without
  `engine.jobs`. Events for private jobs are never delivered to plugins, and
  their notifications carry no `event`.
- **Scheduled tasks.** `run` is called every `interval` (±10% jitter) while
  the engine runs, and once at start if `run-on-start`. Missed runs coalesce
  into one; a run still in progress skips the next tick. `bitwire plugin run
  <id>/<name>` triggers a run.
- Event handlers and scheduled tasks cannot prompt the user: `needs-input`
  from them is treated as `fatal`, and they return no UI effects.

### 5.5 Errors

| `plugin-error`      | Core effect                                             |
| ------------------- | ------------------------------------------------------- |
| `not-applicable`    | Next candidate adapter is tried                         |
| `transient`         | `Retry::Transient` (backoff)                            |
| `retry-after(s)`    | `Retry::TransientAfter`                                 |
| `change-source`     | `Retry::ChangeSource` (source demoted)                  |
| `auth-required`     | Job fails with `auth_required`; the problem alert offers the plugin's `signInAction` when declared |
| `needs-input(form)` | Job pauses with reason `input_required`; answers are passed in `request-context.answers` on the retried call, each replacing the add dialog's answer of the same field id and keeping the others |
| `job-error(failure)` | Job fails with `failure.kind` when it is one of `link_expired`, `remote_changed`, `no_source`, `http_status`, `checksum_mismatch`, `signature_invalid`, `post_process`, `archive_password`, `archive_incomplete`, `scan_rejected`; any other kind becomes `plugin_fault` |
| `fatal`             | Job fails; message shown to the user                    |

- `needs-input` is accepted from `resolve`, `probe`, and `post-processor.run`.
  The user answers in the job's problem alert or with `bitwire job answer`;
  answers are stored encrypted with the request context. They replace the
  add dialog's answers key by key: a field id both hold reads the
  `needs-input` answer, and one only the add dialog's answers hold keeps
  that value.
- Messages starting with `@` resolve from the plugin's Fluent files;
  `failure.args` are the Fluent arguments.

## 6. WIT package

The package lives in `wit/bitwire-plugin.wit`; its WASI 0.2.12 dependencies
are vendored under `wit/deps/`, copied from the Wasmtime release the host
pins, so the host's WASI imports and the vendored files are the same
release. Components built against an earlier WASI 0.2 release link too:
the host matches imports by semver. Every call into an extension names the
extension (`extension`), and most records end with `extra`
([§10](#10-versioning-and-compatibility)).

The checked-in package is `bitwire:plugin@1.0.0-rc.1`
([§10](#10-versioning-and-compatibility)): the package below less the
`protocol`, `verifier`, and `tls` interfaces and the `protocol-plugin` and
`verifier-plugin` worlds, which arrive with `1.0.0-rc.2`.

```wit
package bitwire:plugin@1.0.0;

interface types {
    record header { name: string, value: string }

    type metadata = list<tuple<string, string>>;

    record request-context {
        headers: list<header>,
        referrer: option<string>,
        user-agent: option<string>,
        answers: metadata,         // this resolver's add-dialog answers, then needs-input answers key by key
        extra: metadata,
    }

    record checksum { algorithm: string, hex: string }

    record remote-resource {
        name: string,
        relative-path: option<string>,
        url: string,
        size: option<u64>,
        mime: option<string>,
        checksums: list<checksum>,
        signature-url: option<string>,
        headers: list<header>,
        mirrors: list<string>,
        expires-at: option<u64>,   // Unix seconds
        is-resolvable: bool,
        state: option<list<u8>>,
        extra: metadata,
    }

    record step-ref { step: string, options: metadata }   // "extract", "plugin:<id>/<name>"

    record failure { kind: string, message: string, args: metadata }

    variant plugin-error {
        not-applicable,
        transient(string),
        retry-after(u32),          // seconds
        change-source(string),
        auth-required(string),
        needs-input(string),       // form document (§7.4)
        job-error(failure),
        fatal(string),
    }

    variant host-error {
        denied(string),            // capability not granted
        unsupported(string),       // capability not available on this platform
        quota-exceeded,
        cancelled,
        invalid(string),
        failed(string),
    }

    record file-range { path: string, offset: u64, length: option<u64> }   // path under /job

    variant body-chunk { bytes(list<u8>), file(file-range) }

    enum job-state {
        queued, starting, resolving, active, waiting,
        verifying, post-processing, complete, failed, paused,
    }

    record job-info {
        id: string,
        name: string,
        state: job-state,
        paused-reason: option<string>,
        url: string,
        queue: string,
        category: option<string>,
        tags: list<string>,
        size: option<u64>,
        completed-bytes: u64,
        speed: u64,                // bytes per second
        error: option<failure>,
        files: list<string>,       // final paths, once complete
        meta: metadata,            // this plugin's namespace only
        created-at: u64,
        completed-at: option<u64>,
        extra: metadata,
    }

    record engine-event {
        kind: string,              // "job.added", ..., or "resync"
        job: option<job-info>,
        previous-state: option<job-state>,
        at: u64,
        extra: metadata,
    }
}

// Exports

interface lifecycle {
    init: func(settings-json: string) -> result<_, string>;
    on-settings-changed: func(settings-json: string) -> result<_, string>;
    migrate: func(from-version: string) -> result<_, string>;
    shutdown: func();
    on-uninstall: func();
}

interface resolver {
    use types.{request-context, remote-resource, step-ref, metadata, plugin-error};

    record local-file { path: string, name: string, mime: option<string>, size: u64 }   // path under /input

    variant locator { url(string), magnet(string), file(local-file) }

    record resolve-request {
        extension: string,
        input: locator,
        context: request-context,
        probed-mime: option<string>,
        depth: u8,
        extra: metadata,
    }

    record resolution {
        title: option<string>,
        resources: list<remote-resource>,
        post: list<step-ref>,
        meta: metadata,
        extra: metadata,
    }

    resolve: func(request: resolve-request) -> result<resolution, plugin-error>;
}

interface protocol {
    use types.{request-context, checksum, metadata, plugin-error};

    record source {
        extension: string,
        url: string,
        context: request-context,
        state: option<list<u8>>,
    }

    record probe-result {
        size: option<u64>,
        has-ranges: bool,
        validator: option<string>,
        suggested-name: option<string>,
        mime: option<string>,
        checksums: list<checksum>,
        max-connections: option<u16>,
        modified: option<u64>,     // Unix seconds
        state: option<list<u8>>,
        extra: metadata,
    }

    record byte-range { start: u64, end: option<u64> }   // end exclusive; none = to the end

    resource transfer {
        read: func(max-bytes: u32) -> result<list<u8>, plugin-error>;   // empty list = end of range
    }

    probe: func(source: source) -> result<probe-result, plugin-error>;
    open: func(source: source, range: byte-range) -> result<transfer, plugin-error>;
}

interface request-signer {
    use types.{header, request-context, metadata, plugin-error};

    record outgoing {
        extension: string,
        method: string,
        url: string,
        headers: list<header>,
        context: request-context,
    }

    record signed {
        url: string,
        headers: list<header>,
        valid-until: option<u64>,  // Unix seconds
        extra: metadata,
    }

    sign: func(request: outgoing) -> result<signed, plugin-error>;
    refresh: func(request: outgoing) -> result<option<string>, plugin-error>;   // none = cannot refresh
}

interface verifier {
    use types.{metadata, plugin-error};

    resource hasher {
        update: func(data: list<u8>);
        finish: func() -> string;  // lowercase hex
    }

    record signature-check {
        extension: string,
        scheme: string,
        path: string,              // under /job
        signature: list<u8>,
        extra: metadata,
    }

    record signer { identity: string, key-id: option<string>, extra: metadata }

    new-hasher: func(extension: string, algorithm: string) -> result<hasher, plugin-error>;
    verify-signature: func(check: signature-check) -> result<signer, plugin-error>;
}

interface post-processor {
    use types.{metadata, plugin-error};

    enum scope { %resource, job, batch }

    record step-file {
        path: string,              // under /job
        job-id: string,
        resource-id: string,
        name: string,
        mime: option<string>,
        size: u64,
    }

    record step-input {
        extension: string,
        scope: scope,
        files: list<step-file>,
        job-ids: list<string>,
        options: metadata,
        extra: metadata,
    }

    enum file-role { primary, auxiliary }

    record output-file { path: string, job-id: string, role: file-role }

    record step-output {
        files: list<output-file>,  // empty = inputs pass through unchanged
        removed: list<string>,     // input paths the step consumed
        message: option<string>,
        meta: metadata,
        extra: metadata,
    }

    run: func(input: step-input) -> result<step-output, plugin-error>;
}

interface notifier {
    use types.{engine-event, metadata, plugin-error};

    enum severity { info, success, warning, failure }

    record notification {
        extension: string,
        title: string,
        body: string,
        severity: severity,
        event: option<engine-event>,
        extra: metadata,
    }

    send: func(notification: notification) -> result<_, plugin-error>;
}

interface event-handler {
    use types.{engine-event, plugin-error};

    on-event: func(extension: string, event: engine-event) -> result<_, plugin-error>;
}

interface scheduled {
    use types.{plugin-error};

    run: func(extension: string) -> result<_, plugin-error>;
}

interface ui {
    use types.{metadata, plugin-error};

    enum tone { info, success, warning, error }

    record toast { tone: tone, message: string }

    record sign-in {
        action-id: string,
        authorize-url: string,     // "{redirect_uri}" is replaced by the host
    }

    variant effect {
        show-toast(toast),
        copy-text(string),
        open-url(string),
        reveal-job(string),
        show-form(string),         // form document; submitting re-invokes on-action
        begin-sign-in(sign-in),
        refresh,
    }

    record action-call {
        action-id: string,
        job-ids: list<string>,
        values-json: string,       // submitted form values, or "{}"
    }

    record choice { value: string, label: string }

    record option-row {            // the add-dialog row a field is about (§7.5)
        link: option<string>,      // addDialog only: as its resolver gets it, no user name or password
        name: option<string>,      // stepOptions only: the name the job is saved under
        mime: option<string>,      // what the row's probe reported
    }

    record options-request {
        field-id: string,
        surface: string,           // "settings", "form", "addDialog/<name>", "stepOptions/<name>"
        values-json: string,       // the form's values now, never a secret
        row: option<option-row>,   // a row's own add-dialog section; none elsewhere
        extra: metadata,
    }

    describe: func() -> string;    // ui-schema v1 document
    on-action: func(call: action-call) -> result<list<effect>, plugin-error>;
    on-sign-in: func(action-id: string, callback-url: string) -> result<list<effect>, plugin-error>;
    options: func(request: options-request) -> result<list<choice>, string>;
}

// Host-provided imports

interface http {
    use types.{header, body-chunk, host-error};

    record request-options {
        timeout-ms: option<u32>,
        follow-redirects: bool,
        cookie-jar: option<string>,   // named, persisted jar; needs `storage`
    }

    record request {
        method: string,
        url: string,
        headers: list<header>,
        body: list<body-chunk>,       // empty = no body; chunks are sent in order
        options: request-options,
    }

    resource response-body {
        read: func(max-bytes: u32) -> result<list<u8>, host-error>;   // empty list = end
    }

    record response {
        status: u16,
        final-url: string,
        headers: list<header>,
        body: response-body,
    }

    send: func(request: request) -> result<response, host-error>;
}

interface kv {
    use types.{host-error};

    get: func(key: string) -> result<option<list<u8>>, host-error>;
    set: func(key: string, value: list<u8>, ttl-seconds: option<u32>) -> result<_, host-error>;
    delete: func(key: string) -> result<_, host-error>;
    list-keys: func(prefix: string, after: option<string>, limit: u32) -> result<list<string>, host-error>;
}

interface credentials {
    use types.{host-error};

    get: func(key: string) -> result<option<string>, host-error>;
    set: func(key: string, value: string) -> result<_, host-error>;
    delete: func(key: string) -> result<_, host-error>;
}

interface exec {
    use types.{body-chunk, metadata, host-error};

    record command {
        program: string,
        args: list<string>,
        env: metadata,
        stdin: list<body-chunk>,
        timeout-ms: option<u32>,
    }

    record exec-result { status: s32, stdout: list<u8>, stderr: list<u8> }

    enum pipe { stdout, stderr }

    resource process {
        read: func(source: pipe, max-bytes: u32) -> result<list<u8>, host-error>;   // empty list = closed
        wait: func() -> result<s32, host-error>;
        kill: func();
    }

    run: func(command: command) -> result<exec-result, host-error>;
    spawn: func(command: command) -> result<process, host-error>;
}

interface engine {
    use types.{header, checksum, metadata, remote-resource, step-ref, job-info, job-state, host-error};

    record job-filter {
        states: list<job-state>,   // empty = any
        queue: option<string>,
        tag: option<string>,
        limit: u32,
    }

    record new-job {
        url: string,
        resources: list<remote-resource>,   // non-empty: resolvers are skipped
        name: option<string>,
        directory: option<string>,
        queue: option<string>,
        category: option<string>,
        tags: list<string>,
        headers: list<header>,
        checksums: list<checksum>,
        post: list<step-ref>,
        is-paused: bool,
        batch: option<string>,
        extra: metadata,
    }

    record job-update {
        id: string,
        name: option<string>,
        category: option<string>,
        add-tags: list<string>,
        remove-tags: list<string>,
        meta: metadata,            // written to this plugin's namespace
        extra: metadata,
    }

    record queue-info { id: string, name: string, is-paused: bool, active: u32, waiting: u32 }

    record stats { download-speed: u64, upload-speed: u64, active: u32, queued: u32, extra: metadata }

    record limits { download: option<u64>, upload: option<u64> }   // bytes per second; none = unlimited

    get-job: func(id: string) -> result<job-info, host-error>;
    list-jobs: func(filter: job-filter) -> result<list<job-info>, host-error>;
    add-job: func(job: new-job) -> result<string, host-error>;
    update-job: func(update: job-update) -> result<_, host-error>;
    pause-job: func(id: string) -> result<_, host-error>;
    resume-job: func(id: string) -> result<_, host-error>;
    retry-job: func(id: string) -> result<_, host-error>;
    remove-job: func(id: string, is-data-deleted: bool) -> result<_, host-error>;
    list-queues: func() -> result<list<queue-info>, host-error>;
    pause-queue: func(id: string) -> result<_, host-error>;
    resume-queue: func(id: string) -> result<_, host-error>;
    get-stats: func() -> result<stats, host-error>;
    get-limits: func() -> result<limits, host-error>;
    set-limits: func(limits: limits) -> result<_, host-error>;
}

interface net {
    record proxy-info { kind: string, host: string, port: u16 }   // "http", "https", "socks5"

    proxy-for: func(url: string) -> option<proxy-info>;
    is-metered: func() -> bool;
    is-online: func() -> bool;
}

interface tls {
    use wasi:io/streams@0.2.12.{input-stream, output-stream};
    use types.{host-error};

    connect: func(host: string, port: u16, alpn: list<string>)
        -> result<tuple<input-stream, output-stream>, host-error>;
    upgrade: func(server-name: string, input: input-stream, output: output-stream)
        -> result<tuple<input-stream, output-stream>, host-error>;   // STARTTLS
}

interface progress {
    report: func(fraction: option<f32>, message: option<string>);
    is-cancelled: func() -> bool;
}

interface notifications {
    use types.{host-error};

    show: func(title: string, body: string) -> result<_, host-error>;
}

interface log {
    enum level { trace, debug, info, warn, error }

    write: func(level: level, message: string);
}

// Worlds

world base {
    include wasi:cli/imports@0.2.12;

    import http;
    import kv;
    import credentials;
    import exec;
    import engine;
    import net;
    import tls;
    import progress;
    import notifications;
    import log;

    export lifecycle;
}

world resolver-plugin       { include base; export resolver; }
world protocol-plugin       { include base; export protocol; }
world signer-plugin         { include base; export request-signer; }
world verifier-plugin       { include base; export verifier; }
world post-processor-plugin { include base; export post-processor; }
world notifier-plugin       { include base; export notifier; }
world event-plugin          { include base; export event-handler; }
world scheduled-plugin      { include base; export scheduled; }
```

- A test resolves `wit/` against the vendored WASI packages, then builds
  and validates a dummy component (`wit-component`'s dummy module, embedded
  and encoded as a component) for every world.
- A plugin that provides several kinds, or `ui`, defines its own world:
  `world my-plugin { include bitwire:plugin/resolver-plugin@1.0.0; include bitwire:plugin/scheduled-plugin@1.0.0; export bitwire:plugin/ui@1.0.0; }`.
  The host does not look at world names; it accepts any component whose
  imports it can satisfy and whose exports cover `lifecycle` and the manifest's
  extensions.
- Imports are always linkable but **fail at call time** with
  `host-error.denied` if the capability is not granted, or
  `host-error.unsupported` if the platform lacks it, so a single compiled
  component works under any grant set on any platform.
- `metadata` returned by a resolver or post-processor, or written with
  `engine.update-job`, is stored on the job under the plugin's id and is what
  job columns, job panels, and `when` predicates read.
- `kv` calls are individually atomic and last-writer-wins across instances;
  there are no transactions. Expired keys read as absent. The store and
  cookie jars are removed on uninstall.
- `http` bodies stream `file` chunks from `/job` without loading them into
  guest memory, which is how uploads of any size and multipart bodies are
  built. `follow-redirects = false` returns the 3xx response itself.
- `engine.list-jobs` returns at most 1,000 rows. Calls beyond the granted
  `engine.jobs` access fail with `host-error.denied`.
- `exec.spawn` streams output of any size; `progress.is-cancelled` lets a
  step kill its process when the job is cancelled.

## 7. Declarative UI

Plugins never inject HTML. `ui.describe` returns one JSON document conforming
to **ui-schema v1** (JSON Schema published as `api/ui-schema-1.json`), which
every client renders natively: the desktop app and web UI as forms, columns,
panels, and menu entries; the CLI as `bitwire plugin config <id> [key=value…]`
and `bitwire plugin action <id> <action> [job…]`.

```json
{
  "version": 1,
  "groups": [
    { "id": "account", "label": "@group-account" },
    { "id": "filters", "label": "@group-filters" }
  ],
  "settings": [
    { "id": "server", "type": "url", "label": "@settings-server", "group": "account",
      "grant": "network", "default": "https://api.github.com" },
    { "id": "token", "type": "secret", "label": "@settings-token", "group": "account",
      "credentialKey": "github-token" },
    { "id": "sign-in", "type": "button", "label": "@settings-sign-in", "group": "account",
      "action": "sign-in" },
    { "id": "prefer", "type": "select", "label": "@settings-prefer", "group": "filters",
      "options": ["latest", "prerelease"], "default": "latest" },
    { "id": "include", "type": "list", "label": "@settings-include", "group": "filters",
      "placeholder": "*.tar.gz", "pattern": "^[^/]+$" },
    { "id": "repo", "type": "select", "label": "@settings-repo", "group": "filters",
      "optionsFrom": "repos", "visibleWhen": "settings.token != ''" }
  ],
  "columns": [
    { "id": "tag", "label": "@column-tag", "metaKey": "release-tag" }
  ],
  "jobPanels": [
    { "id": "release", "label": "@panel-release", "when": "job.meta.release-tag != ''",
      "fields": [
        { "label": "@field-tag", "metaKey": "release-tag" },
        { "label": "@field-published", "metaKey": "published", "format": "datetime" }
      ] }
  ],
  "contextActions": [
    { "id": "copy-checksums", "label": "@action-copy-checksums", "when": "job.host == 'github.com'" }
  ],
  "globalActions": [
    { "id": "check-now", "label": "@action-check-now", "placement": "palette" }
  ],
  "addDialog": [
    { "extension": "releases", "fields": [
      { "id": "asset-filter", "type": "string", "label": "@add-asset-filter" }
    ] }
  ],
  "stepOptions": [
    { "extension": "verify-assets", "fields": [
      { "id": "require-signature", "type": "bool", "label": "@step-require-signature" }
    ] }
  ],
  "signInAction": "sign-in"
}
```

### 7.1 Elements

| Element            | Properties                                                                                   |
| ------------------ | -------------------------------------------------------------------------------------------- |
| `groups[]`         | `id`, `label`, optional `description`; settings render in group order, ungrouped first       |
| `settings[]`       | A field ([§7.2](#72-fields)) stored as plugin settings                                       |
| `columns[]`        | `id`, `label`, `metaKey` (a key of the plugin's job metadata), optional `align` (`start`, the default, or `end`), `format` |
| `jobPanels[]`      | `id`, `label`, optional `when`, `fields[]` of `label`, `metaKey`, optional `format`; a section in the job detail pane's Overview |
| `contextActions[]` | `id`, `label`, optional `when`; per selected jobs, invoked through `ui.on-action`            |
| `globalActions[]`  | `id`, `label`, `placement` (`palette`, the command palette, or `tray`, the tray menu); no job selection               |
| `addDialog[]`      | `extension` (a resolver), `fields[]`; shown in the add dialog for a row `job.probe` says that resolver takes ([§7.5](#75-client-contract) "The add dialog"); values arrive in `request-context.answers` |
| `stepOptions[]`    | `extension` (a post-processor), `fields[]`; rendered by the rule and job editors, and in the add dialog for a row whose pipeline `job.planSteps` says runs that step; values arrive in `step-input.options` |
| `signInAction`     | Action id offered by the `auth_required` problem alert and the plugin page                   |

A global action has no `when`: it is offered whenever its plugin runs. One
with placement `tray` is listed in the tray's **Plugins** submenu
([FEATURES §5](FEATURES.md#tray-and-menu-bar), "Tray actions of plugins"),
and runs as a palette action does; the shell cleans and bounds the list
again, so a label has no effect on the menu beyond its text. Only the main
window may send the list, as the bytes of its JSON: the shell measures them
before it reads any, and refuses a list over 64 KiB (65,536 bytes) as too
large. At most 32 actions, each with a token of at most 24 bytes and a
label of at most 80 characters (320 bytes), and a plugin's name of the same
size above them, come to about 24,000 bytes, so the cap is more than twice
what an honest window sends.

`format` is `text` (default), `bytes`, `number`, `datetime` (Unix seconds),
`duration` (seconds), or `url`.

An `addDialog` or `stepOptions` entry's fields send their values to the
plugin before a job exists, so a `secret`, a `path`, a `url` with a
`grant`, or a `button` among them, even one `visibleWhen` hides, refuses the
whole description, as a malformed key does ([§7.5](#75-client-contract)).

### 7.2 Fields

Every field has `id`, `type`, `label`, and optional `description`, `group`,
`default`, `required`, `placeholder`, and `visibleWhen` (a predicate over
`settings.<id>`, using the grammar of [§7.3](#73-when-predicates)).

| Type          | Value                     | Extra properties                                    |
| ------------- | ------------------------- | --------------------------------------------------- |
| `string`      | string                    | `pattern`, `minLength`, `maxLength`                 |
| `text`        | multi-line string         | `maxLength`                                         |
| `number`      | number                    | `min`, `max`, `step`                                |
| `bool`        | boolean                   | —                                                   |
| `select`      | string                    | `options` or `optionsFrom`                          |
| `multiselect` | list of strings           | `options` or `optionsFrom`                          |
| `list`        | list of strings           | `pattern`, `maxItems`                               |
| `map`         | object of strings         | `keyPattern`, `maxItems`                            |
| `secret`      | never sent to the plugin  | `credentialKey`                                     |
| `url`         | string (absolute URL)     | `schemes` (default `["https"]`), `grant` (`network` or `sockets`) |
| `path`        | directory                 | the choice is the `files.fs` grant                  |
| `button`      | none                      | `action`; invokes `ui.on-action` with the current form values |
| `info`        | none (read-only text)     | —                                                   |

- Settings are stored by the engine and passed to `lifecycle` as a JSON
  object keyed by `id`. `secret` values go to the keychain under
  `credentialKey` and are never included in that JSON.
- `optionsFrom` names an option source: the client calls `ui.options` with
  the field's id, its surface (`settings`, `form` for a `show-form` or
  `needs-input` form, `addDialog/<name>` or `stepOptions/<name>` for an
  extension's fields), the form's values, and for a row's own section of
  the add dialog that row ([§7.5](#75-client-contract) "The add dialog"),
  when the field is shown, and caches the result until they change.
- Neither the client nor the engine can check a value against a source's
  choices, which only the plugin knows; the engine checks everything else
  of a field ([§7.5](#75-client-contract)). A plugin checks the value of
  an `optionsFrom` field itself.
- Labels starting with `@` resolve from the plugin's Fluent files.
- A document that fails validation disables the plugin's UI contribution only.

### 7.3 `when` predicates

Side-effect-free expressions of at most 256 characters, evaluated by the
client per selected job; an action is shown when the predicate holds for
every selected job. Event handlers use the same grammar against the event's
job.

```text
expr    = and { "||" and }
and     = unary { "&&" unary }
unary   = "!" unary | "(" expr ")" | compare
compare = operand [ ("==" | "!=" | "<" | "<=" | ">" | ">=" | "=~") operand ]
operand = field | 'string' | number | "true" | "false"
```

Fields: `job.state`, `job.paused_reason`, `job.host`, `job.scheme`,
`job.ext`, `job.mime`, `job.size`, `job.queue`, `job.category`,
`job.adapter`, `job.error`, `job.resources`, `job.tag.<name>` (true when the
tag is set), `job.meta.<key>`, `selection.count`, `settings.<id>`. `=~` is a
glob match. An unknown field or a type mismatch evaluates to false.
`settings.<id>` of a `url` field reads the address's origin alone, in every
client and at every scope: `scheme://host`, with `:port` when the address
names one, the host as §4 reads it (`https://discord.com/api/webhooks/1/t`
reads `'https://discord.com'`), and `''` for an address with no host. A
client without `admin` scope is given no more than that (§7.5), so a
predicate holds alike in a `read` client and an `admin` one.

In the add dialog a field's `visibleWhen` also reads the row it is about as
`job.*`, before any job exists ([§7.5](#75-client-contract) "The add dialog").

### 7.4 Actions and effects

`ui.on-action` and `ui.on-sign-in` return a list of **effects** that the
client performs in order. Effects are only accepted in response to a user
gesture (an action, a button, a sign-in), never from events or scheduled
tasks.

| Effect          | Desktop and web                                  | CLI                         |
| --------------- | ------------------------------------------------ | --------------------------- |
| `show-toast`    | Toast with the tone                              | Printed line                |
| `copy-text`     | Copies to the clipboard                          | Printed to stdout           |
| `open-url`      | Opens `http`/`https` URLs in the default browser; other schemes refused | Printed URL |
| `reveal-job`    | Selects the job and opens its detail pane        | Prints the job id           |
| `show-form`     | Dialog built from the form document; submitting calls `on-action` with the same `action-id` and `values-json` | Prompts field by field |
| `begin-sign-in` | Sign-in flow below                               | Prints the URL, waits for the callback |
| `refresh`       | Re-reads `describe` and option sources           | —                           |

A **form document** is `{ "title", "message", "fields": [...], "submit" }`,
with fields as in [§7.2](#72-fields); `needs-input` errors carry the same
document.

**Sign-in.** For `begin-sign-in` the engine opens a single-use loopback
listener at `http://127.0.0.1:<random>/callback`, replaces `{redirect_uri}` in
`authorize-url`, and hands the address to the client as `beginSignIn
{ signInId, url }`; the client opens it in the browser (the desktop
through the shell's `open_web_link`), since the engine may run on another
machine than the person's browser. The first request to the
callback path (within 10 minutes) is passed to `ui.on-sign-in`, which
exchanges the code over `http` and stores tokens with `credentials`; the
browser tab is shown "You can close this tab." The plugin checks the OAuth
`state` value it generated. Device-code flows need no host support: the
plugin shows the code with `show-form` and polls.

### 7.5 Client contract

What every client does with a document, and the `plugin.*` methods it
reads them through ([ARCHITECTURE §9.2](ARCHITECTURE.md#92-protocol)).
`api/plugin-ui-cases.json` holds cases for predicates, field checks,
patterns, documents, and effects that the client and the engine both run,
and for labels (`texts`), which the client and the desktop shell's tray both run.
A case's context names what it holds as predicates read it: `job` with
`state`, `paused_reason`, … and `tag` (`{ <name>: true }`) and `meta`,
`selection` with `count`, and `settings`.

**Checking a document.** The client checks a description or form document
again, whatever the engine did, and refuses it whole when any of these
fails; a refused description turns the plugin's UI contribution off and
changes nothing else.

| Bound | Limit |
| ----- | ----- |
| JSON text | 64 KiB (§3.2), measured before any key is read |
| Nesting of objects and lists | 8 levels, measured without recursion |
| Fields in one list (`settings`, a form, one extension's fields) | 64 |
| `groups`, `columns`, `jobPanels` (each with 32 rows), `contextActions`, `globalActions` | 32, 16, 16, 32, 32 |
| `addDialog`, `stepOptions` | 16 each |
| Fixed choices of a field | 500 |
| `maxItems` of a `list` or `map` | 1,000; 100 when not given |
| `maxLength` and `minLength` | 4,096 characters (Unicode scalar values), also the length of any text field without one |
| Ids (`id`, `group`, `metaKey`, `action`, `optionsFrom`, `extension`, `credentialKey`) | `[A-Za-z0-9][A-Za-z0-9._-]{0,63}` |

Two fields of one list, or two groups, columns, panels, or actions, with
one id are refused. A key of the wrong type is refused; a key the client
does not know is ignored, and a field of a `type` it does not know is
left out (§10). A field whose bounds cannot all hold (`min` above `max`,
`minLength` above `maxLength`, a `step` of 0 or less), or whose `default`
fails its own field check below (against fixed choices only), is refused
with its document. A value a later minor version may add is treated the same
way: an `align`, `format`, or toast `tone` the client does not know reads
as the default (`start`, `text`, `info`), and a global action whose
`placement`, or a `url` field whose `grant`, it does not know is left
out. `options` entries are strings (value and label alike) or
`{ value, label }` objects.

**Bounds on a value.** These bound a value a field holds, not the
document: a value beyond one is refused under its field ("Field checks"
below), and the document and the field's other values stay as they are.

| Bound on a value | Limit |
| ----- | ----- |
| Pattern steps of one check of a `list` or `map` field, all its matches together (`tooMuchWork`) | 1,048,576 |
| A `list` entry, a `map` key, a `map` value, with a pattern or without (`itemTooLong`, `keyTooLong`, `valueTooLong`) | 4,096 characters each |

**Text.** Labels and every other plugin string are text, never markup.
The client leaves out every character of general category Cc, Cf, Zl, or Zp
(controls, bidi marks, embeddings, overrides, and isolates, zero-width
characters, the byte order mark, tag characters, and line and paragraph
separators), except where it joins: a zero-width non-joiner where RFC 5892
Appendix A.1 allows it (after a virama, or between letters that join), a
zero-width joiner after a virama or where it joins an emoji sequence
(UAX #29 rule GB11), and the tags of an emoji flag tag sequence (UTS #51
ED-14a on U+1F3F4, alone or followed by U+FE0F, its tags shaped as a subdivision id: two letters or
three digits, then one to four letters or digits) are kept (ARCHITECTURE
§12.3). It also leaves out lone surrogates, and multi-line text keeps its
line breaks, line and paragraph separators among them, as line feeds. The
ends are trimmed; then it cuts the text, counted in code points, and ends
a cut one with "…", leaving out a joiner the cut parts from what it joins:
labels, titles, choices, submit labels, and
column headings at 80; descriptions, a form's `message`, and toasts at
500; an `info` field's text (its `description`) and the README at 4,000; a metadata value in a column or
panel at 200. The engine resolves `@` labels from the plugin's Fluent files
before it sends a document, so an `@` the client sees is shown as typed.

The same cleaning applies, once, where the client reads a plugin's words
from outside a document: from `plugin.list`, the name, version, publisher
name, an update's version, and each word of a capability's scope (hosts,
keys, programs; at most 64 of each) at 80, a chosen folder at 200, the
description, `blockReason`, and a credential's `purpose` at 500, and the
README at 4,000; from `plugin.logs`, each message at 500 (the newest 200
entries) and each task name at 80; a job's `plugin.name` at 80; and the
message of a refusal the plugin may have written (1401, 1402, a field's
1104) at 500.

**Attribution.** Whatever a plugin writes is shown as the plugin's. Every
sheet, form, and dialog with a plugin's content starts its title area with
a line the client draws, "From {plugin}" (the name as `plugin.list` gives
it), which the document cannot remove, restyle, or come before; the
document's title follows it as plain text.

**Predicates.** A predicate longer than 256 characters, or one that does
not follow the grammar of §7.3, never holds; the document keeps it. Literals
are single-quoted strings (`\` escapes the next character), numbers
(`-1.5`), `true` and `false`. `==` and `!=` compare two values of one type,
and ordering compares two numbers; any other pair, and any unknown field,
makes the comparison false, so `!` before it makes it true. An operand alone
holds only when it is the boolean `true`. `=~` matches the whole text against
a glob (`*` any run of characters, `?` one), case-sensitively. `job.state`
and `job.paused_reason` read the API's names (`post_processing`,
`input_required`); `job.host` and `job.scheme` come from the job's link,
`job.ext` is the name's last extension lowercased without its dot,
`job.size` is the total size (unknown until known), `job.error` the
failure's kind. `settings.<id>` reads the form's current value; a `secret`
reads `''` when none is saved or typed and `'saved'` otherwise, a `url` its
origin alone (§7.3), and a list or map is unknown.

**Patterns.** `pattern` and `keyPattern` are a small language of their
own, which both sides run in time linear in the text. It reads like a
regular expression but is not one: what follows is the whole of it, and
anything else is refused with its document, as is a pattern of more than
256 characters or whose size passes 4,000. It works on code points, has no
flags, and is case-sensitive.

```text
pattern    = branch { "|" branch }
branch     = { piece }
piece      = atom [ quantifier [ "?" ] ] | "^" | "$"
quantifier = "*" | "+" | "?" | "{" count "}" | "{" count ",}" | "{" count "," count "}"
atom       = literal | "." | escape | class | "(" pattern ")" | "(?:" pattern ")"
escape     = "\d" | "\D" | "\w" | "\W" | "\s" | "\S" | "\n" | "\r" | "\t" | "\" punct
class      = "[" [ "^" ] item { item } "]"
item       = char [ "-" char ] | "\d" | "\w" | "\s"
char       = any code point but "\" and "]" | "\n" | "\r" | "\t" | "\" punct
punct      = one of  \ ^ $ . | ? * + ( ) [ ] { } / -
literal    = any code point but  \ ^ $ . | ? * + ( ) [ ] { }
count      = digits, at most 1,000; in "{n,m}", n ≤ m
```

- `.` is any code point but U+000A; `\d` is `0`–`9`; `\w` is `A`–`Z`,
  `a`–`z`, `0`–`9`, and `_`; `\s` is U+0009–U+000D and U+0020; `\D \W \S`
  are everything else, and are refused inside a class.
- A class matches one code point in any of its items, or with `^` first,
  one in none of them. A `]` in a class is written `\]`, so `[]`, `[^]`,
  and `[]a]` are refused. An unescaped `-` is itself only as the first or
  last item; elsewhere it makes a range, whose ends are single characters
  in order (`[z-a]`, `[a-b-c]`, `[0-\d]` are refused).
- `^` and `$` hold only at the start and end of the whole text and take no
  quantifier. Groups do not capture. A lazy `?` after a quantifier is
  accepted and changes nothing.
- A pattern matches anywhere in the text unless `^` and `$` pin it.

A pattern's size is the work of building it, read from its tree before
anything is built: 1 for a literal, `.`, class, `^`, or `$`; 1 plus the
sizes of its items for a sequence (an empty one, as in `()`, is 1); the
sizes of the branches plus one less than their number for `|`; and for an
item of size s repeated, 1 + n·s + (m − n)·(s + 1) for `{n,m}` and
1 + n·s + s + 1 for `{n,}` (`*` is `{0,}`, `+` `{1,}`, `?` `{0,1}`). A
repeat of an item that adds no states still costs its count, so
`((){1000}){1000}` is refused.

A match steps through each state of the pattern at most once per position
of the text, so it takes at most size × (length + 1) steps. A pattern is
compiled for the longest text its field takes (`maxLength`, else 4,096
characters, which is also the most for a `list` entry, a `map` key, or a
`map` value), and
one whose size × (that length + 1) passes 1,048,576 is refused with its
document; a longer text never matches it. Every match one check of a `list`
or `map` field makes is charged against one budget of 1,048,576 steps, so
checking a whole field costs no more than matching one text; a check that
would pass the budget stops there and refuses the value (`tooMuchWork`,
with the budget), whose message names the pattern's cost, not the field's
size. Nothing else bounds a field's text in all: a field without a pattern,
and a map's values, cost no steps, and are bounded only by each entry's,
key's, and value's own 4,096 characters. The engine charges the same budget when
it checks a value, so a value it saved passes the client's check and can be
saved again unchanged, while the rules it was saved by hold ("Saved values
under later rules" below).

**Field checks.** An empty value (`""`, no value, an empty list or map)
passes unless `required`; a `bool` is never empty. Then: `string` against
`maxLength`, `minLength`, then `pattern`; `text` against `maxLength` only
(§7.2 gives it no other bound, so a `minLength` or `pattern` on it is
ignored); `number` against `min`,
`max`, then `step`, counted from `min` (or 0); `select` and `multiselect`
against the choices, once loaded; `list` against `maxItems`, then each
entry (at most 4,096 characters, `itemTooLong`, then `pattern`); `map`
against `maxItems`, then each key (not empty, at most 4,096 characters,
`keyTooLong`, then `keyPattern`), then repeated keys, then each value (at
most 4,096 characters, `valueTooLong`); `url` must be absolute and of one of
`schemes`, then a host that reads as one (§4; `notAUrl`) when it has a host
or a `grant`, then no user name or password (`userInfo`, below), then a
port other than 0 (`portZero`), then, for `sockets`, a port
(`portRequired`). The first problem found is the field's. The engine checks
a value `plugin.setSettings` sends the same way and refuses it with the
same problem (`validations` in `api/plugin-ui-cases.json`).

**Saved values under later rules.** A value the engine saved can break a
rule added after it was saved, by an update of the plugin (a new `pattern`,
a choice dropped) or of Bitwire (a `url` with a user name or password).
`plugin.getSettings` never returns a user name or password, at any scope:
the engine takes them out of a saved `url` value as it reads it and names
the field in `userInfoRemoved`; the form shows the cleaned address with a
note that they were taken out (FEATURES §5 "Plugins"), and **Save** stores
it cleaned. Any other saved value loads as the engine saved it, whatever
the client's check says: its field shows its problem from the start, and
while the person leaves it as it is it stops no save, so **Save** sends the
other fields and leaves that one out, and the engine keeps it as saved.
Once the person changes it, it is checked as any edited value. An empty
saved value is no value to keep, so a `required` field left empty still
stops **Save**. `plugin.setSettings` checks only the values it is sent and
keeps every field it is not sent as saved.

**Secrets.** Only a `secret` field holds a secret. Every other field's
value is plain settings: the plugin reads it as a value, the form shows it,
and `plugin.getSettings` returns it with `read` scope, a `url` value to a
client without `admin` scope as its origin alone. Of the other types only
`url` has places for a secret in its own syntax. A user name and password
before the host (`tcp://user:pw@nas:7000`,
`https://u:token@ntfy.example/`) are refused: a `url` value with either, a
user name alone included, is refused (`userInfo`) by the client and the
engine, and a `default` with one refuses its document; the field's message
sends the person to the plugin's password or token field. A path, query,
or fragment can hold a token too (a webhook address,
`https://discord.com/api/webhooks/{id}/{token}`, or `?token=`), and the
client cannot tell one from an ordinary path, so `plugin.getSettings`
returns a `url` value's path, query, and fragment only at `admin` scope;
below it the value is its origin (scheme, host, port; §7.3), as a `secret`
is only whether one is saved. `string`, `text`, `list`, `map`, `number`,
`select`, `multiselect`, `bool`, and `path` have no such place: their text
means what the plugin says it means, so a plugin that asks for a secret in
one, or that asks for an address whose path, query, or fragment carries a
token in a `url` field rather than a `secret` one, is refused at review
(§9.3, credential exfiltration), as the client cannot tell a secret from
other text.

A `secret` field's value is sent only to `plugin.setSettings`,
which stores it in the keychain under `credentialKey`; the plugin reads it
there through `credentials`, never as a value. It is never in
`plugin.invoke` values (a `button` of a settings form sends the other
values), `plugin.options` settings, a predicate (a secret reads `'saved'`
or `''`), a log entry, a toast, or an error's words. A form document
(`show-form`, `needs-input`) sends its values to the plugin, so one with a
`secret` field is refused, even one hidden by `visibleWhen`.

**Effects.** At most 16 effects of one answer are performed, in order. One
of a kind the client does not know, or malformed, is left out. `openUrl`
and `beginSignIn` open only absolute `http` and `https` addresses; any
other is refused, and so are `showForm` with a form that fails its check
and `copyText` of more than 64 Ki characters. A toast without a `tone` is
`info`. An address opens only when it is `http` or `https` with a host,
at most 8 KiB, and carries no user name or password (`https://github.com@evil.com/`
goes to `evil.com`); the desktop opens it through the shell's
`open_web_link` command, which checks all of this again and refuses with
the reason. The client and the shell read links as `links` in
`api/plugin-ui-cases.json` says, which also names where each goes. The client opens nothing a plugin asks for until the person
confirms a dialog that names the address's host and port (FEATURES §5
"Plugins").

**The add dialog.** Which plugin fields a row of the add dialog shows comes
from the engine's answers about that row, never from the client's reading
of a manifest's globs. A row shows a resolver's fields when `job.probe`
names that resolver as the first one its link would be given to, and a
step's fields when `job.planSteps` says the rules give the row's job that
step, judged on the row as it is now. The plan holds for the facts it was
given: `job.add` judges the rules on the same facts, which the entry
carries, and plans the same steps, and only the job's own first response,
should it give other facts, plans them again (FEATURES F-3.6). A resolver
may still answer `not-applicable` ([§5.2](#52-resolution-and-sources)
"Answers"); values for a resolver or step that does not act on the job
reach no plugin.

- **The resolver.** `job.probe` answers, beside what it found, `plugin`
  `{ id, extension }`: the resolver the adapter registry selects first for
  the link ([ARCHITECTURE §6.6](ARCHITECTURE.md#66-adapter-registry)) when
  it is a running plugin's (enabled, or awaiting approval of an update),
  by its `match`, `extensions`, or `magnet`, or else by its `mime` once the
  probe reports that type ([§5.2](#52-resolution-and-sources)). A link no
  running plugin's resolver comes first for has none.
- **The steps.** `job.planSteps` ([ARCHITECTURE §9.2](ARCHITECTURE.md#92-protocol))
  answers, for each row, the plugin post-processors of the pipeline the
  rules (FEATURES F-3.6) and the default profile give a job added with the
  facts `job.add` judges them on ("Facts at the add"): the row's current
  link, typed name, probed `suggestedName`, `mime`, and `size`, and
  category, the call's queue, and the connection's source:
  `{ pluginId, extension, scope }` ([§5.3](#53-post-processing-scopes)),
  at most 16, in pipeline order. The dialog asks again once 300 ms pass
  without a change to any of them, with the name preview, and only about
  the rows whose question changed since their plan was answered (a change
  of queue changes every row's): at most 500 inputs to a call, one call
  after another, and an answer to an earlier question is dropped, with the
  calls still to come for it. After a refusal that says the plan is out of
  date it asks about every row. Only these steps show: those a resolver
  suggests exist only after `resolve` ([§5.2](#52-resolution-and-sources)
  "Suggested steps").
- **Sections.** The resolver's `addDialog` entry and each step's
  `stepOptions` entry with fields is a section under its own "From
  {plugin}" line (the name as `plugin.list` gives it), keyed by plugin and
  extension, so another extension of the same plugin is another section
  and starts from its defaults. A `resource` or `job` step's section is the
  row's own, beside its resolver's. A `batch` step's is shared by a batch
  ([§5.3](#53-post-processing-scopes)): it shows below Queue with "Applies
  to {n} rows", the rows of that batch whose plan holds the step. The dialog
  sends one `job.add` for each way of treating a duplicate (FEATURES §5
  "Add dialog"), each a batch of its own, so a batch step that rows of
  several such calls run shows a section for each call, the later ones
  saying whose rows they are ("Applies to {n} rows that replace a
  download", "Applies to {n} rows added again"). When a call's rows are
  more than one `job.add` takes (FEATURES F-1.5), they are several batches,
  each taking the section's options, and the step runs once for each; the
  section says so under its line, from the moment the rows are more than
  one call takes until they are not: "These rows are more than one add
  takes, so they are added in several batches, and this step runs once for
  each, with these options." Whether they are is exact: more than 10,000
  rows, or more than 12 MiB of their entries as the call would send them.
- **Plugins not shown.** A plugin the probe or the plan names that
  `plugin.list` shows not running (the engine answered from a newer list
  than the client's) shows no section and sends nothing, and the row says
  "{plugin} is turned off, so its options aren't used." A running plugin
  whose description the client refused shows none and sends nothing, so
  the plugin uses its defaults, and the row says "{plugin}'s options can't
  be shown, so its defaults are used." A description that has not arrived
  holds **Download**: pressed, it waits for that description, at most 5 s
  on the client's clock, then adds if the sections it brings pass their
  checks; past the wait it adds nothing, each such row says "{plugin}'s
  options haven't loaded, so its defaults will be used.", and the next
  **Download** adds without them.
- **Values.** Each field starts at its `default`. Nothing is remembered
  between adds: the values go when the dialog closes, like everything else
  typed in it, and a row's go when its link leaves the list. A row probed or
  planned again keeps the values of a section whose plugin and extension
  stay, and starts a new one from its defaults; a plugin's update keeps the
  values of fields that keep their id and type.
- **Predicates.** `visibleWhen` reads `settings.<id>` as the section's own
  values, and the row as `job.host` and `job.scheme` (its link), `job.ext`
  (of its typed name, else its probe's, else the last segment of its
  link's path as written),
  `job.mime` and `job.size` (what its probe found), and `job.queue` (the
  queue chosen); every other `job.` field is unknown before the add, and a
  shared section reads every `job.` field as unknown.
- **Option sources.** Asked as in a settings form, with the section's
  values and the surface `addDialog/<name>` or `stepOptions/<name>`; a
  row's own section also sends the row, bounded by what the extension is
  given anyway: a resolver's, the link as `resolve-request` carries it
  (without a user name or password, which leave a URL input at the add,
  ARCHITECTURE §9.2; none when longer than 8 KiB) and the probed type; a
  step's, the name it will be saved under and the probed type, as
  `step-file` carries them. The request context, a shared section's rows,
  and nothing else of the dialog are sent. Only the sections drawn ask:
  those of the row shown (the only row, or the one picked) and the shared
  ones. A row never shown is checked without a source's choices, and
  **Download** sends its values, its defaults, for the engine to check and
  the plugin to judge.
- **Fields refused.** These fields send their values to the plugin before
  any job exists, so a `secret` field among them refuses the description, as
  it refuses a form (above, "Secrets"); so do a `path` field and a `url`
  field with a `grant`, which change a grant only from the plugin's settings
  ([§4](#4-capabilities)), and a `button`, which has no job to act on
  ([§7.1](#71-elements)).
- **Sending.** A row's `job.add` entry carries `answers`
  `{ "plugin:<id>/<name>": values }` for its resolver and `stepOptions`
  `{ "plugin:<id>/<name>": values }` for its `resource` and `job` steps. A
  `batch` step's values go once in the call, in `options.stepOptions`,
  never in an entry. Every entry of a row the dialog planned carries the
  facts it was planned with, `mime`, `suggestedName`, and `size` as its
  probe found them, whether or not it carries values: the engine judges the
  rules on them (FEATURES F-3.6 "Facts at the add") and reads them for the
  checks below. They are advice, and grant nothing a client could not
  already choose. A dialog that plans nothing, as without plugins, sends
  none, and the add judges by the link and name until the job's first
  response. `values` holds
  each shown field's value as JSON, a map as an object; an empty one (`""`,
  `[]`, `{}`, none) is left out, never sent, and a section with no value
  left is not sent. In the WIT's string pairs a string is itself, and a
  number, boolean, list, or map is its JSON text (`"true"`, `"4"`, `["a"]`).
- **Bounds.** At most 1 key in an entry's `answers`, 16 in an entry's or
  the call's `stepOptions`, and 64 in one section's values, each value
  within its field's bounds ("Checking a document": 4,096 characters, 1,000
  items).
- **Precedence.** A step runs with the values the add sent for it laid key
  by key over the options its rule's step carries: a field sent wins, and
  one left out keeps the rule's. The values are stored with the job keyed
  by step and laid over whichever steps are in its final pipeline
  ([§5.3](#53-post-processing-scopes) "Which steps a job runs"): values for
  a step not in it are dropped at that point, not at add, and so are a
  batch step's for the jobs of the call whose final pipeline does not run
  it; the job's detail shows nothing for dropped values.
- **What the engine checks**, against each plugin's description when the
  add is made, so a plugin gets no value its description does not allow
  but a source's choices, which only it can check. The first refusal found
  refuses the call, as `invalid_params` with `data.path` at the map, the
  extension, or the field (ARCHITECTURE §9.2): in `job.add`'s stage 1, after the queue id, the call's
  `options.stepOptions`; in stage 3, for each entry after its request
  options and secrets and before its checksums, its `answers` and then its
  `stepOptions` (ARCHITECTURE §9.2). Keys of a map are taken in sorted
  order (by code point; ids are ASCII), never in the order sent. For each
  set of values:
  1. The set as a whole: more keys in the map than its bound, or a key
     that is not `plugin:<id>/<name>` by the grammar of [§3.1](#31-manifest)
     (`data.path` then ends at the map); no running plugin with that id; an
     extension of it that is not a resolver (`answers`) or a post-processor
     (`stepOptions`); `answers` for a resolver other than the one the
     registry selects first for the entry's `input` and `mime`, as
     `job.probe` names it; an entry's `stepOptions` for a `batch` step, or
     the call's for a `resource` or `job` step; a plugin whose description
     the engine refused; values that are not an object (`notAnObject`), or
     an object of more than 64 keys (`tooManyKeys`, `data.path` at the set).
  2. Each key, in sorted order: an id that names no field of the
     extension's that holds a value (`unknownField`), then a value of the
     wrong JSON type for its field (`wrongType`): `string`, `text`, `url`,
     and `select` take a string, `number` a finite number, `bool` a
     boolean, `list` and `multiselect` a list of strings, and `map` an
     object of strings, so `null`, and an empty value of another type
     (`""` for a number, `[]` for a string), are the wrong type.
  3. Empty values (`""`, `[]`, `{}`) are dropped, and so are values of
     fields whose `visibleWhen` does not hold, judged in one pass with no
     cascade: every predicate reads the values left once empties are
     dropped, a hidden field's own value among them, so a field hidden
     here hides no other in turn. They read as the dialog reads them, from
     those values and the entry: `job.host` and `job.scheme` of its
     `input`, `job.ext` of its `name`, else of its `suggestedName`, else of
     the last segment of its `input`'s path as written, `job.mime`,
     `job.size`, and `job.queue` (the call's queue, else the
     default one's id); in the call's `options.stepOptions` every `job.`
     field is unknown.
  4. Each field still shown, in sorted order of id: `required` without a
     value, then the field checks above but a source's choices.

  `data.path` is `inputs[N].answers["plugin:<id>/<name>"]["<field id>"]`,
  `inputs[N].stepOptions["plugin:<id>/<name>"]["<field id>"]`, or
  `options.stepOptions["plugin:<id>/<name>"]["<field id>"]`, without the
  field when the refusal is of the whole set, and without the key too when
  the key is what is refused; no id or step name holds a quote or a
  bracket, so the path reads one way (`addPaths` in the cases). The cases'
  `addValues` hold one set's checks and `addChecks` a whole call's order.
- **Refusals shown.** The client checks the same before sending, with a
  source's choices once loaded. A field's refusal, the engine's or its
  own, shows under that field until the field is edited, and the row
  reads "Options refused" (the engine's) or "Options not valid" (its own)
  with "See {plugin}", **Download** disabled meanwhile; a `required` field
  says so once it was edited or **Download** pressed. A refusal of a whole
  set means the probe or the plan the row was drawn from is out of date: it
  shows at the top of the section, the row is probed and planned again,
  and the new answers clear it; the row reads "Options refused" until then.

**Methods.** The client's side of the `plugin.*` methods; names are
camelCase on the wire, as in every other method. Until the engine ships
them, the desktop's plugin gateway reports no plugins, calls none of
them, reads no plugin in a `job.probe` answer, and plans no steps.

| Method | Params | Result |
| ------ | ------ | ------ |
| `plugin.list` | — | `{ plugins: PluginView[], canSideload }`; a `PluginView` is `id`, `name`, `version`, `description`, `publisher?` `{ name, isVerified }`, `homepage?`, `license?`, `readme?`, `status` (`enabled`, `disabled`, `updateNeedsApproval`, `faulted`, `blocklisted`), `blockReason?`, `isSideloaded`, `hasUi`, `capabilities[]` (`name`, `scope`, `risk`, `isOptional`, `state`: `granted`, `revoked`, `unavailable`; `scope` has `hosts?`, `ports?`, `isAnyHost?`, `isLocal?`, `fieldHosts?` `{ fieldId, host, port? }[]`, `isFromFields?` when a `url` field adds hosts, `keys?`, `purpose?`, `quota?`, `programs?`, `access?`, `folders?`), `update?` `{ version, addsCapabilities, newCapabilities[] }`, `newCapabilities` being those the new version asks for that this one doesn't (each a capability as above, `state` `revoked`) |
| `plugin.inspect` | `{ path }` | `{ plugin: PluginView, extensions[] { kind, name, intervalSeconds? }, verification, packageHash }`: what the `.bwx` at `path` on this device would install, read and checked without installing anything. `plugin` is the row `plugin.list` would show once installed (`status` `disabled`, `isSideloaded` true), its `capabilities` those the manifest asks for; `kind` is one of §2's kinds: `resolver`, `protocol`, `signer`, `verifier`, `postProcessor`, `notifier`, `events`, `scheduled`, or `ui`; `verification` is `verified` (signed by a verified publisher, so `publisher.isVerified`), `signed`, or `unsigned`; `packageHash` is the package's SHA-256, lower-case hex. A file that is no plugin package, or one that can't install on this device, is refused with the reason |
| `plugin.ui` | `{ id }` | `{ id, document }`: the `ui.describe` document with `@` labels resolved |
| `plugin.options` | `{ id, fieldId, surface, settings, row? { link?, name?, mime? } }` | `{ choices: { value, label }[] }`; `settings` holds the form's values, never a secret; `surface` and `row` as `options-request` (§6, above "The add dialog") |
| `plugin.invoke` | `{ id, actionId, jobIds, values }` | `{ effects[] }`, each `{ kind, … }`: `showToast { tone, message }`, `copyText { text }`, `openUrl { url }`, `revealJob { jobId }`, `showForm { form }`, `beginSignIn { signInId, url }` (the engine has opened its listener and put in `{redirect_uri}`), `refresh` |
| `plugin.getSettings` | `{ id }` | `{ values, userInfoRemoved? }`, `values` by field id; `userInfoRemoved` names the `url` fields whose saved user name and password the engine took out before answering; a `secret` is `true` when one is saved, and to a client without `admin` scope a `url` is its origin alone (scheme, host, port), its path, query, and fragment left out. `read` scope: it holds no secret's text, since a secret's value is never in it, a `url` value never carries a user name or password, and below `admin` none carries a path, query, or fragment ("Secrets" above); every client's `settings.<id>` predicates read a `url`'s origin (§7.3), so a read-only client's predicates read what an admin's do |
| `plugin.setSettings` | `{ id, values }` | `{}`; a `secret` sent as a string replaces the saved one, `null` removes it; a field not in `values` keeps its saved value ("Saved values under later rules" above) |
| `plugin.logs` | `{ id }` | `{ entries[] { at, level, message }, calls, faults, peakMemoryBytes, droppedEvents, tasks[] { name, lastRunAt?, nextRunAt? } }` |
| `job.answer` | `{ id, values }` | `{}`; resumes a job paused with `input_required` |
| `job.probe` | as ARCHITECTURE §9.2 | adds `plugin?` `{ id, extension }` (above, "The add dialog") |
| `job.planSteps` | as ARCHITECTURE §9.2 | `{ rows[] { steps[] { pluginId, extension, scope } } }` |
| `job.add` | an entry adds `answers?` and `stepOptions?` `{ ["plugin:<id>/<name>"]: values }`, and `mime?`, `suggestedName?`, `size?`, the facts its row was planned with; `options` adds `stepOptions?` for `batch` steps | as ARCHITECTURE §9.2 |

`plugin.enable` and `plugin.disable` take `{ id }`; `plugin.update` takes
`{ id, version }`, the version the person reviewed (`update.version` as
`plugin.list` gave it), and the engine refuses it when that is no longer
the update on offer, so what installs is what was approved; the client
asks for approval when `update.addsCapabilities` is true or
`update.newCapabilities` lists any, and approves neither when the two
disagree; `plugin.uninstall` takes `{ id, keepCredentials }`; `plugin.grant` and
`plugin.revoke` take `{ id, capability }`; `plugin.install` takes
`{ path, packageHash }` (a `.bwx` on this device, and the `packageHash`
`plugin.inspect` gave for it: the engine refuses the install when the file's
hash is no longer that one, so what installs is what the person reviewed);
`plugin.run` takes `{ id, task }`. Each answers `{}` and is followed by
`plugin.changed`. The client installs nothing without the install review
(FEATURES §5 "Install review") of the package `plugin.inspect` read.

A value a field refuses is `invalid_input` (1104) with `data.path`
`values.<field id>`, and the client shows its message under that field.
Any other refusal of the plugin's own (`on-settings-changed`, `on-action`
returning an error, `ui.options` failing) is `plugin` (1401) with the
plugin's message as `message`; a missing capability is
`capability_denied` (1402) with `data.capability`. `data.pluginId` names
the plugin in both. The client never reads either message for its kind.

`plugin.changed` carries `{ seq, id, change }`, `change` being `installed`,
`uninstalled`, `enabled`, `disabled`, `updated`, `settings`, `faulted`, or
`signIn`, which also has `signIn { signInId, outcome: done | failed |
expired, effects[] }`; the engine expires a sign-in after 10 minutes, so
the client keeps no timer for it.

`job.get` and `job.list` report, for a job a plugin touched, `plugin`
`{ id, name }` (where an `input_required` or `adapter_disabled` pause or
an `auth_required` failure came from), `inputForm` (the `needs-input`
form document), `pluginMeta` (each plugin's metadata, by plugin id),
`adapter`, and `resources` (their count), which predicates, columns, and
panels read.

## 8. Lifecycle

```text
discover ─► download ─► verify signature ─► review capabilities ─► install
   ─► compile (cache) ─► [migrate] ─► init(settings) ─► enabled ◄─► disabled ─► uninstall
```

| Event            | Host behavior                                                                 |
| ---------------- | ----------------------------------------------------------------------------- |
| Install          | Verify signature & digest; check required capabilities exist on this platform; show manifest + capability review (`plugin.inspect`); user approves; install the reviewed package by its hash (`plugin.install`) |
| Enable           | Compile/cache, instantiate, call `lifecycle.init`; failures keep it disabled   |
| Update available | Background check (if enabled); auto-update only if capabilities unchanged      |
| Update applied   | `plugin.update` names the reviewed version and is refused for any other; `migrate(from-version)` once, before the first `init` of the new version; failure rolls back to the previous version |
| Settings change  | `on-settings-changed`; invalid settings rejected with the plugin's message    |
| Disable / engine exit | `shutdown` (5 s, best effort); in-flight calls finish or time out; adapters deregistered; jobs using it move to `Paused` |
| Uninstall        | `on-uninstall` (10 s, grants still active, e.g. to revoke remote tokens); remove package, cache, KV store, cookie jars; optionally keep credentials (asked) |

CLI equivalents: `bitwire plugin install <id|path|url>`, `list`, `enable`,
`disable`, `update`, `uninstall`, `grant <id> <capability>`, `revoke`,
`config`, `action`, `run <id>/<name>`, `logs <id>`; `bitwire job answer <id>
key=value…` answers `needs-input`.

### 8.1 Sideloaded plugins in this engine

How the engine runs the rows above for a package installed from a file:

- **Inspect** reads the file (an absolute path to a regular file of at most
  32 MiB), checks it as an install would, and runs none of its code. On
  Unix the file is opened without blocking and the open handle, not the
  path, must be a regular file, so a named pipe is refused at once; on
  Windows a network share (`\\server\share`, `\\?\`, `\\.\`) or a device
  name (`NUL`, `COM1`…) is refused before anything is opened.
  `packageHash` is the package's content digest (§3). `verification` is
  `unsigned` for every package until the engine checks signatures.
- **Install** refuses when `plugins.allow_sideload` is off, when the hash
  changed, when the id is installed, and when the package declares a kind
  this engine does not run yet. It compiles and links the component before
  storing anything, so one importing outside WASI and `bitwire:plugin` is
  never stored. A required capability this engine does not provide refuses
  the install (`plugin`, 1401, with `data.capability`); its message says
  the plugin needs a newer version of Bitwire and names what the
  capability lets it do in the words the desktop app titles it with
  ("it needs a newer version of Bitwire to show notifications"). It grants each
  required capability that is not high risk ([§4](#4-capabilities)); a
  high-risk one, and every optional one, starts revoked until
  `plugin.grant`. `packageHash` is the consent the engine checks: it is
  the digest of the package whose manifest the person reviewed, and any
  other package is refused. A capability that a newer engine provides is
  never granted by the engine's update: it waits for a new approval.
  Reading, checking, compiling and a first instantiation of the package
  happen before the engine's change lock is taken, so a slow file or
  compilation holds no other `plugin.*` change; the lock covers storing
  the plugin and its `init`. Wasmtime checks the type of each export only
  when a component is instantiated, so install instantiates the package
  once under every guard and drops it. Instantiating runs only the core
  modules' start functions, and calls none of the component's exports;
  they run with no capability granted, and what they log or count goes to
  a log and counters of the check's own, never the plugin's: an export of
  the right name and the wrong type refuses the install
  (`package`, 1400) before anything is stored. A package stored by an
  older engine that fails the same check at engine start stays off as
  `faulted`. Compiling cannot be cancelled; it is bounded by the code
  limits of [§3](#3-package-format): compiling a component at every
  limit at once (15,000 functions) takes 1.8 s and 151 MiB at peak,
  measured once, on an Apple M1 Max under load, so one plugin can hold
  the compile turn for about that long. It then starts the plugin; if
  `init` fails the plugin stays installed and off, and `plugin.changed`
  reports `installed` and then `faulted`.
- **Compiling**: every start compiles the stored package (§5
  "Compilation"): at engine start, enable, and a grant change that
  restarts a plugin, as well as install. One package compiles at a time,
  on a blocking thread, and never while the change lock is held: a
  `plugin.*` change waits for no compilation but its own. A start waiting
  for its turn reads nothing until then, and ends there if the call that
  asked for it is dropped. At engine start
  this happens in the background, one plugin after another; the fixture
  resolver compiles in 0.15 s at release and 0.28 s at debug.
- **Status**: off by the person is `disabled`; off after a failed `init`,
  or on but not running, is `faulted`. A plugin whose stored manifest no
  longer reads is listed as `faulted`, named by its id, with the reason
  as its description, and the rest are listed as usual.
- **Faults** are counted where each call ends, a refused `init`
  included. Once a plugin has 5 within 10 minutes every call to it is
  refused, and a start that brings it there stores it off for its faults
  (`faulted`) with the reason in its log. Enabling it again forgives them.
- **Disable** saves the plugin as off before calling its `shutdown`, so
  an engine that stops in between does not start it again. A stored
  package starts only if its digest is the one recorded at install.
- **Engine start and exit**: the engine starts the plugins that were on in
  the background once it serves, so `plugin.*` answers meanwhile; a plugin
  whose package is missing or whose `init` fails or runs past its timeout
  stays off with the reason in its log and lists as `faulted`, and the
  rest still start. If the plugin host itself cannot be created, the
  engine runs without it: `plugin.list` is empty and every other
  `plugin.*` call is `plugin` (1401) saying why. On exit every running
  plugin's `shutdown` runs at once, all of them within one 5 s bound on
  the engine's clock. A compilation still running at exit is waited for
  at most 5 s more (Tokio leaves blocking work behind only when the
  runtime is shut down with a timeout, `shutdown_timeout`; dropped, it
  waits for it without end), then the engine exits without it.
- **Grant and revoke** take only capabilities the manifest asks for
  (`capability_denied`, 1402, otherwise). A running plugin is shut down and
  started again under the new grants; it is compiled again before the
  change lock is taken. A capability whose imports this engine does not
  provide yet shows `unavailable`, granting it is refused as `plugin`
  (1401) with `data.capability` and the same message as at install, and
  its imports answer `unsupported`.
- **Uninstall** runs `on-uninstall` only for a running plugin, then removes
  the package, the key-value store, the log, and the counters.
  `keepCredentials` changes nothing until the `credentials` import exists.
- **Errors**: an unreadable `path` is `invalid_input` (1104) with
  `data.path` `path`; an unknown id is `not_found` (1101) and an installed
  one `duplicate` (1103), both with `data.pluginId`; a refused package, a
  changed hash, sideloading off, a required capability not provided, a
  grant of a capability not provided, and a missing plugin host are
  `plugin` (1401).
- **Strings** a plugin chose are cut before a client sees them: `name` to 64
  characters; `description`, `publisher.name`, and `license` to 280;
  `homepage` to 2,048; each scope entry to 255, and each scope list to 64
  entries. Each is first shown by the [§7.5](#75-client-contract) text
  rule (`bw_core::plugin::text`): Cc, Cf, Zl, and Zp left out, ends
  trimmed.
- **Scopes**: `plugin.list` and `plugin.logs` are `read` methods
  (ARCHITECTURE §9); neither holds a secret, and every string in them is
  cleaned as above. The other `plugin.*` methods need `admin`.
- **Fields of later slices** are left out or empty, as their data does
  not exist yet: no `PluginView` has `readme`, `blockReason`, or `update`,
  and `status` is never `updateNeedsApproval` or `blocklisted`; no scope
  has `fieldHosts`, `isFromFields`, or `folders`; no sign-in is begun, so
  neither `beginSignIn` nor `plugin.changed`'s `signIn` is sent; in
  `plugin.logs`, `droppedEvents` is 0 and `tasks` is empty. Each log
  entry's `message` reads `source: message`, where `source` is the
  extension or the import that wrote it, or `engine` for the engine's
  own lines.
- **Counters** in `plugin.logs`: `calls` counts every call since the engine
  started, instantiating included; `faults` those that faulted in the last
  10 minutes; `peakMemoryBytes` the most linear memory an instance held.

## 9. Distribution

### 9.1 Registry

The registry is a signed static index reviewed in Git and served from a CDN
(ADR-0009). It ships in v0.3.

| File                              | Contents                                                              |
| --------------------------------- | --------------------------------------------------------------------- |
| `index.json`                      | `serial`, `expires`, plugin summaries, digests of every per-plugin file, blocklist |
| `index.json.minisig`              | Ed25519 signature by the registry key                                 |
| `plugins/<id>.json`               | Versions: package digest, size, `api`, `min-engine`, extension kinds, capabilities, publisher identity, yanked flag |
| `blobs/sha256/<digest>.bwx`       | Immutable packages                                                    |

- **Publishing**: `bitwire-plugin publish` signs the package and opens a pull
  request against the index repository naming the release URL and package
  digest. Registry CI fetches the package, validates the manifest, runs the
  conformance suite, checks imports against declared capabilities, and applies
  the review policy. On merge the package is copied to `blobs/` and the index
  is regenerated and signed.
- **Package signing**: Sigstore keyless signing of the package digest, tied
  to the publisher's OIDC identity. The first release binds a plugin id to
  that identity; later releases must come from it or from an identity the
  owner has added.
- **Verification by the engine**, all offline after download: the index
  signature against the embedded registry keys (current and next); `serial`
  not lower than the last seen and `expires` in the future (defeats rollback
  and freeze); the blob's digest against the index; the Sigstore bundle
  (certificate chain and transparency-log inclusion against the embedded
  Sigstore trust root) with the certificate identity equal to the publisher
  identity in the index.
- **Refresh**: every 24 h and on demand; the index expires after 7 days.
  Requests carry no identifiers and can be disabled (NFR-S7).
- **Verified publisher** badge after domain verification of the id's
  reverse-DNS prefix; does not bypass capability review.
- **Yank and blocklist**: the signed index carries the blocklist; blocklisted
  plugins are disabled on the next refresh, with a user-visible reason.
- **Mirrors and private registries** are copies of the same file layout
  signed with their own key (`plugins.registry_url`, `plugins.registry_keys`).

What the person sees of the registry in Bitwire (browsing, installing, updates, the blocklist, reporting) is in FEATURES F-6.3.

### 9.2 Sideloading

Installing a local `.bwx` or URL is allowed with a clear "unverified" warning
(none for a package signed by a verified publisher); a signature is
optional. Organizations can enforce `plugins.allow_sideload = false` and a
private registry through managed policy
([ARCHITECTURE §12.4](ARCHITECTURE.md#124-configuration)): the engine then
refuses every package that comes from no registry, signed or not, and
`plugin.list` reports `canSideload` false, so the client offers no way to
install from a file.
`bitwire plugin dev ./my-plugin` sideloads a build directory and hot-reloads it.

### 9.3 Review policy (summary)

Rejected: DRM circumvention, malware, credential exfiltration, ad/affiliate
injection, obfuscated code without source, capabilities broader than the
stated purpose (including `network = "*"` or `local = true` where a `url`
field would do). Required: source link, license, README describing every
requested capability.

## 10. Versioning and compatibility

| Change                                         | Version bump of `bitwire:plugin` |
| ---------------------------------------------- | -------------------------------- |
| New optional interface, extension kind, or world | Minor                          |
| New documented key in an `extra` map, a ui-schema property, an event kind, or a `failure.kind` | Minor |
| New field in a record / new variant or enum case | Major (WIT records are not extensible) — batched |
| Removed/renamed function or type               | Major                            |
| Host behavior change visible to plugins        | Minor + changelog                |

- **Growing within a major.** Records that are expected to grow end with
  `extra: metadata`. A minor version may define new keys there, documented in
  the changelog with their type and meaning; both sides ignore keys they do
  not know. In the next major, established keys become fields. String-typed
  kinds (`engine-event.kind`, `failure.kind`, `checksum.algorithm`) grow the
  same way.
- This document specifies `1.0.0`. Engines v0.2–v0.4 ship release candidates
  (`1.0.0-rc.1` without `protocol`, `verifier`, and `tls` in v0.2,
  `1.0.0-rc.2` with them in v0.3); the package is frozen at engine v1.0.
  Plugins built against a release candidate must be rebuilt for the next one.
- After 1.0 the engine embeds adapters for the current and previous major WIT
  version. `min-engine` gates installation; `api` gates instantiation.
- Plugins target WASI 0.2. Native async (WASI 0.3) arrives in a later minor
  as additional worlds.

## 11. SDKs and tooling

| Tool / SDK          | Description                                                                 |
| ------------------- | --------------------------------------------------------------------------- |
| `bitwire-plugin` (Rust crate) | `wit-bindgen` bindings, typed helpers (`extra` keys, ui-schema builders, OAuth and multipart helpers), one attribute macro per kind (`#[resolver]`, `#[post_processor]`, `#[scheduled]`, …); targets `wasm32-wasip2` |
| `@bitwire/plugin` (TS) | Types + `jco componentize` build; same interfaces and helpers           |
| `bitwire-plugin-go` | TinyGo (`wasip2`) bindings via `wit-bindgen-go` (v0.3)                       |
| `bitwire-plugin` CLI     | `new` (templates per kind), `build`, `test` (runs against an in-process engine with recorded HTTP fixtures), `pack`, `publish` |
| Conformance suite   | Port contract tests from `bw-testkit` exposed as `bitwire-plugin test --conformance` |
| Dev mode            | `bitwire plugin dev ./my-plugin` hot-reloads on rebuild, streams logs; `--platform android` denies desktop-only capabilities with `unsupported` |

A guide for plugin authors, with a walkthrough per kind and a generated reference, is in [docs/plugins](plugins/README.md). The walkthroughs and the reference are not written yet: until they are, that folder holds only its index.

### 11.1 Example: resolver in Rust

```rust
use bitwire_plugin::{resolver, http, Locator, PluginError, RemoteResource, ResolveRequest, Resolution};

#[resolver(name = "releases")]
fn resolve(request: ResolveRequest) -> Result<Resolution, PluginError> {
    let Locator::Url(url) = request.input else { return Err(PluginError::NotApplicable) };
    let (owner, repo, tag) = parse_release_url(&url).ok_or(PluginError::NotApplicable)?;
    let api = format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{tag}");
    let release: Release = http::get_json(&api)?;

    Ok(Resolution {
        title: Some(release.name),
        meta: vec![("release-tag".into(), tag)],
        resources: release.assets.into_iter().map(|asset| RemoteResource {
            name: asset.name,
            url: asset.browser_download_url,
            size: Some(asset.size),
            ..RemoteResource::default()
        }).collect(),
        ..Resolution::default()
    })
}
```

### 11.2 Example: post-processor in TypeScript

```ts
import { definePostProcessor, log, progress } from "@bitwire/plugin";
import { convertImage } from "./convert";

export const postProcessor = definePostProcessor("convert", ({ files, options }) => {
  const target = options.get("target") ?? "webp";
  const outputs = files.map((file, index) => {
    progress.report(index / files.length, file.name);
    log.info(`converting ${file.path} to ${target}`);
    return { path: convertImage(file.path, target), jobId: file.jobId, role: "primary" };
  });
  const removed = options.get("keep") === "true" ? [] : files.map((file) => file.path);
  return { files: outputs, removed };   // needs files.read and files.write
});
```

### 11.3 Example: scheduled feed watcher in Rust

```rust
use bitwire_plugin::{scheduled, engine, http, kv, NewJob, PluginError};

#[scheduled(name = "feed")]
fn run() -> Result<(), PluginError> {
    let feed = http::get_text(&settings().feed_url)?;           // host granted via a `url` field
    for item in parse_feed(&feed).into_iter().filter(matches_filters) {
        if kv::get(&item.guid)?.is_some() { continue; }
        engine::add_job(NewJob { url: item.link, tags: vec!["feed".into()], ..NewJob::default() })?;
        kv::set(&item.guid, b"1", Some(90 * 24 * 3600))?;         // needs engine.jobs = "write"
    }
    Ok(())
}
```

## 12. Platform support

| Capability / feature     | macOS, Windows, Linux | Android                     | iOS                    |
| ------------------------ | --------------------- | --------------------------- | ---------------------- |
| Plugin execution         | Cranelift             | Cranelift                   | No engine (remote client only) |
| `network`, `sockets`, `tls`, `credentials`, `storage`, `engine.jobs`, `notify` | Yes | Yes | — |
| `files.read`, `files.write` | Yes                | Yes                         | —                      |
| `files.fs`               | Yes                   | `unsupported`               | —                      |
| `exec`                   | Yes                   | `unsupported`               | —                      |
| `begin-sign-in`, `open-url`, `copy-text` | Yes   | Yes                         | Yes (on the remote client) |

- Where a platform forbids runtime code generation, the host runs plugins on
  Wasmtime's Pulley interpreter with the same limits; CPU-bound plugins are
  slower there.
- Install is refused when a capability the manifest does not mark `optional`
  is unavailable on the platform, with a message naming it. Optional ones
  fail at call time with `host-error.unsupported`, and the plugin page lists
  them as "Not available on this device".
- Registry entries record extension kinds and capabilities, so Browse hides
  plugins that cannot install on the current platform.

## 13. First-party plugins

Shipped and maintained by the Bitwire team, both to dogfood the API and to
keep the core small. Until the registry ships, Bitwire's own plugins come with Bitwire and stay off until the person installs them from Settings → Plugins; from then on they are offered from the registry like any plugin.

| Plugin                    | Kinds                                                     | Milestone |
| ------------------------- | --------------------------------------------------------- | --------- |
| `bitwire.github-releases` | resolver, scheduled (release watch), ui                   | v0.2      |
| `bitwire.ntfy`            | notifier, ui (server as a `url` field)                    | v0.2      |
| `bitwire.webhook`         | event-handler, ui (endpoint as a `url` field)             | v0.2      |
| `bitwire.feeds`           | scheduled, ui (F-1.7 RSS/Atom before it moves into core)  | v0.2      |
| `bitwire.ffmpeg-remux`    | post-processor (`resource` scope, `exec: ffmpeg`, streamed progress) | v0.3 |
| `bitwire.par2`            | post-processor (`batch` scope, `exec: par2`)              | v0.3      |
| `bitwire.s3`              | protocol, resolver (bucket prefixes), request-signer, post-processor (multipart upload), ui | v0.4 |
| `bitwire.webdav`          | protocol, resolver (folder listings), post-processor (upload), ui | v0.4 |

### 13.1 The four v0.2 plugins: what is common

- **Installing.** The four come with Bitwire and update with it. Settings → Plugins lists them under "From Bitwire" with a one-line description and **Install** each, which turns one on after showing its permissions as for any plugin (F-6.2). A site the person types into a plugin's field is granted with no new question, and the permissions list it as "Sites you entered: {hosts}".
- **Network.** Each reaches only the hosts its settings name, which its permission line names ("Connects to {hosts}").
- **Secrets.** Each secret field (a token, a signing secret) is a secret field (DESIGN §4.6), stored in the keychain, never given to the plugin, and sent only to the host it is for.
- **Source.** Downloads a plugin adds have source `feed` for rules (F-3.6). The detail pane's Overview says "Added by {plugin}".
- **A status line** per configured item: "Checked {time}" or "Last sent {time}", or "Couldn't {check, send}: {reason}". A failure also shows on the plugin's row in Settings → Plugins as "Needs attention".
- **Send test** where a plugin sends: "Test sent." or "{host} refused it: {reason}."

None of the four is built yet: until each is, Bitwire does not ship it, and Settings → Plugins has no "From Bitwire" list to turn it on from.

### 13.2 `bitwire.github-releases`

- **Resolver.** A link to a release, `github.com/{owner}/{repo}/releases/tag/{tag}`, `/releases/latest`, or `/releases` (the latest), opens F-1.6's selection dialog with the release's files: name, size, all checked but the source code archives, which are listed last and unchecked.
  - A file named `SHA256SUMS`, `*.sha256`, or `checksums.txt` in the release gives the matching files their checksums, and isn't itself checked.
- **Watch releases.** A list in the plugin's settings. Each row has:
  - **Repository** (`owner/name` or its link; "Enter a repository such as owner/name.");
  - **Files** (a name pattern such as `*linux-x86_64*.tar.gz`; blank: all but source archives);
  - **Pre-releases** (off);
  - **When a release comes out:** Download its files (the default) or Only notify;
  - **Folder** and **Queue** (blank: as any add).
  - Checked every 6 hours (**Check every:** 1 hour, 6 hours, or 24 hours).
  - Adding a row records the current latest release as seen, "Watching from {tag}", so nothing old downloads.
  - A new release notifies "New release of {repo}: {tag}" and, by its setting, adds its files.
  - Row status: "Checked {time} · latest {tag}", "Repository not found.", or "Waiting: GitHub's limit resets at {time}.".
- **Access token** (optional, secret): "For private repositories and a higher GitHub limit."
- Connects to `github.com`, `api.github.com`, and GitHub's file host.

This plugin is not built yet: until it is, a release link is added as the one link it is, and nothing watches a repository's releases.

### 13.3 `bitwire.ntfy`

A notifier.

- **Server:** a link, default `https://ntfy.sh`.
- **Topic:** required, 1–64 letters, digits, `-` or `_`: "Enter a topic of letters, digits, - or _."
- **Access token:** optional, secret.
- **Send for:** Completed (on), Failed (on), Queue finished (off).
- **Leave out names:** off. When on, alerts say "A download finished" and give no name or host.
- Under the fields: "Each alert sends the download's name and host to {server}." With Leave out names on: "Alerts send no names."
- Alerts:
  - "{name} finished" with "{size} from {host}";
  - "{name} failed" with "{reason}", at high priority;
  - "{queue} finished" with "{n} downloads".
- Connects to the server's host.

This plugin is not built yet: until it is, Bitwire sends no alert to an ntfy server.

### 13.4 `bitwire.webhook`

An event handler.

- **Endpoint:** a link; `https://`, or `http://` only for this computer: "Use an https:// link, or http:// only for this computer."
- **Events:** Added, Completed (on), Failed (on), Removed, Queue finished.
- **Signing secret:** optional, secret. When set, each request carries `X-Bitwire-Signature: sha256={hmac of the body}`.
- **Include file paths:** off. When off, the body names a download by id, name, host, size, and state only.
- The body is JSON: `{event, time, job: {id, name, host, size, state, folder?}}` or `{event, time, queue: {id, name, count}}`, documented in the plugin's page.
- Under the fields: "Each event sends the download's name and host to {host}." When paths are on: "…, and where it's saved."
- A failed delivery is tried again after 1 s, 5 s, and 30 s, then dropped and shown in the status line: "Couldn't send {event}: {reason}."
- Connects to the endpoint's host.

This plugin is not built yet: until it is, Bitwire sends no event to a webhook.

### 13.5 `bitwire.feeds`

Scheduled; F-1.7's RSS/Atom until it moves into core.

- **Feeds:** a list, each with:
  - **Feed** (a link; its title becomes its name);
  - **Check every:** 15 minutes, 1 hour (the default), 6 hours, or 24 hours; a feed's own `ttl` that is longer wins;
  - **Include** and **Exclude:** words separated by commas, matched in the item's title ignoring case, or a `/pattern/`.
    - An item is taken when it has an Include word (or Include is blank) and no Exclude word.
    - "This isn't a valid pattern: {reason}."
  - **Then:** Download, Add paused, or Only notify;
  - **Folder** and **Queue**.
- An item's link is its enclosure, else its own link through the resolvers (F-1.6).
- Items are remembered by their id, else their link, and never taken twice.
- Adding a feed marks its current items as seen, unless **Also take the items there now** is checked when it is added.
- Row status: "Checked {time} · {n} new", or "Couldn't read the feed: {reason}."
- Notification per new item when Then is Only notify: "{feed}: {title}".
- Connects to each feed's host.

This plugin is not built yet: until it is, Bitwire reads no feed.

### 13.6 The two v0.3 plugins: what is common

- Bundled and installed as the four of §13.1 are, with the same status line and "Needs attention".
- Each runs a program the person installs themselves; Bitwire never downloads or bundles it.
- **The program** (plugin settings): found on the system's path, else chosen with **Choose…**. The line reads "Using {program} {version} at {path}." or "{program} isn't installed. Install it, then choose it here if Bitwire doesn't find it."
- While it's missing, the step is offered but marked "Needs {program}", and a download reaching it fails the step: "{program} isn't installed, so this step didn't run. The downloaded files are untouched."
- Permission line: "Runs {program} on downloaded files."
- A failed step never removes or changes a downloaded file.

Neither is built yet: until each is, Bitwire does not ship it, and its step is offered nowhere.

### 13.7 `bitwire.ffmpeg-remux`, the step "Combine into one file"

A post-processor.

- Offered in the add dialog's Steps, in a rule's Steps, and by F-2.11's **Combine into MP4/MKV**, for stream downloads and for video files (`.ts`, `.mp4`, `.mkv`, `.webm`, `.mov`).
- Options:
  - **Format:** MP4 (the default) or MKV.
  - **Keep the separate files:** off.
- The line: "Changes the container without changing the video, so it's quick and loses nothing."
- It combines a stream's video, the chosen audio, and the chosen subtitles into `{name}.mp4` or `{name}.mkv`, with each audio and subtitle track tagged with its language. Subtitles go into MP4 as its text track.
- The conflict policy applies.
- After a good combine, the separate files are moved to the Trash unless they are kept. A `.ts` alone becomes one `.mp4`.
- Progress in the row reads "Combining · {percent}".
- Failures:
  - "MP4 can't hold this video's {codec}. Choose MKV." (with **Retry as MKV**);
  - "FFmpeg couldn't combine the files: {reason}." ({reason} is FFmpeg's last error line, as data).
- It never re-encodes.

This plugin is not built yet: until it is, Bitwire combines no files, and F-2.11's streams stay as the separate files it saves.

### 13.8 `bitwire.par2`, the step "Check and repair with PAR2"

A post-processor.

- Offered, and added by default, for a batch (F-1.5) containing a `.par2` file. It runs once, after every download in the batch has finished or failed.
- Options:
  - **Repair damaged files:** on.
  - **Remove recovery files after a good check:** off.
- It verifies the batch's files against the PAR2 set, and repairs them when that's on and the recovery blocks suffice.
- Results, shown on each download's Integrity tab and as the step's line:
  - "Checked with PAR2: every file is complete.";
  - "Repaired {n} files with PAR2.";
  - "PAR2 couldn't repair {n} files: {k} more recovery blocks are needed." (the step fails);
  - "{n} files PAR2 expected are missing." (the step fails, naming them in the Integrity tab).
- After a good repair, the damaged copies PAR2 sets aside (`{name}.1`) are moved to the Trash.
- Missing files that the batch's downloads failed to fetch make **Retry** on the batch's failed downloads, then the check, the suggested action: "Retry the failed downloads, then check again."
- A failed download whose file PAR2 rebuilds becomes Completed, its Integrity tab saying "Rebuilt by PAR2 from the recovery files." The step's line counts it among "Repaired {n} files with PAR2.". "Retry the failed downloads, then check again." applies only when PAR2 couldn't rebuild them.
- Only this step's result can complete a failed download. The rebuilt file goes through the normal finish, and a known checksum still applies; one that fails it stays Failed. Removed downloads are never passed to PAR2 or brought back.

This plugin is not built yet: until it is, Bitwire checks and repairs nothing with PAR2.
