# Bitwire — Plugin System

| Field       | Value                  |
| ----------- | ---------------------- |
| Status      | Final draft            |
| Version     | 1.0                    |
| Updated     | 2026-12-08             |
| WIT package | `bitwire:plugin@1.0.0` |

Plugins let third parties add protocols, link resolvers, post-processing
steps, notifiers, and UI contributions without forking Bitwire. They run as
sandboxed WebAssembly components with deny-by-default capabilities.

Related: [ARCHITECTURE.md §6](ARCHITECTURE.md#6-ports) (ports) and
[§11](ARCHITECTURE.md#11-plugin-host) (host), [SPEC.md](SPEC.md) FR-X1–X4,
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
4. **Stable.** The WIT package is semver-versioned; the engine supports the
   current and previous major for at least 12 months.
5. **Portable.** One `.bwx` package runs on every platform the engine runs on.

### Non-goals

- Native (dylib) plugins. Rejected for safety and portability (ADR-0005).
- Plugins that render arbitrary HTML/JS into the desktop app. UI is declarative only.
- Swarm protocols. `SwarmPort` is not exposed to plugins in 1.0.
- DRM circumvention, credential harvesting, or ad injection; such plugins are
  rejected from the registry and blocklisted.

## 2. Plugin kinds

A plugin package provides one or more **extensions**, at most one per kind.
Each kind is one exported interface of the WIT package.

| Kind              | Port it backs     | Examples                                                       |
| ----------------- | ----------------- | -------------------------------------------------------------- |
| `resolver`        | `ResolverPort`    | GitHub release assets, file-host direct links, gallery pages   |
| `protocol`        | `ProtocolPort`    | IPFS gateway, S3 presigned, WebDAV, Gemini, custom CDN tokens  |
| `post-processor`  | `PostProcessPort` | Subtitle fetch, image convert, upload to cloud, PAR2 repair    |
| `notifier`        | `NotifyPort`      | ntfy, Matrix, Discord webhook, email                           |
| `ui`              | client contract   | Settings forms, job columns, context-menu actions              |

Custom rule behavior is expressed as a post-processor step named in a rule's
`post` list (`plugin:<plugin-id>`); there is no separate rule extension kind.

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
match = ["https://github.com/*/*/releases/*"]   # URL globs the host pre-filters on

[[extension]]
kind  = "ui"

[capabilities]
network     = { hosts = ["github.com", "api.github.com", "objects.githubusercontent.com"] }
credentials = { keys = ["github-token"], purpose = "Raise API rate limits" }
storage     = { quota = "1MiB" }

[limits]                       # optional; cannot exceed host maximums
memory   = "64MiB"
timeout  = "10s"               # per call
```

- The `bitwire.*` id namespace is reserved for first-party plugins.
- `match` is required for `resolver` and `protocol` extensions. The host
  answers adapter selection from these globs without instantiating the plugin
  ([ARCHITECTURE §6.6](ARCHITECTURE.md#66-adapter-registry)), and passes a
  job's request context only for URLs that match them.
- Every `[[extension]]` must correspond to an exported interface, or the
  package is rejected at install.

### 3.2 Limits

| Limit                                   | Default        | Host maximum |
| --------------------------------------- | -------------- | ------------ |
| Memory per instance                     | 64 MiB         | 256 MiB      |
| Call timeout (`resolve`, `probe`, `open`, `send`, `ui`, `lifecycle`) | 10 s | 60 s |
| Call timeout (`post-processor.run`)     | 10 min         | 60 min       |
| Idle timeout per `transfer.read`        | 30 s           | 60 s         |
| Concurrent instances per plugin         | 2 (16 for `protocol`) | 32    |
| KV store: key / value / total           | 256 B / 64 KiB / 1 MiB | total 16 MiB |
| `exec` captured output per stream       | 1 MiB          | 1 MiB        |
| UI schema document                      | 64 KiB         | 64 KiB       |

## 4. Capabilities

Capabilities are declared in the manifest, shown to the user at install, and
enforced by the host on every import call. Anything not declared is denied.
An update that adds capabilities requires re-approval; until approved, the
old version keeps running.

| Capability     | Grants                                                         | Scope parameters                       | Risk shown to user |
| -------------- | -------------------------------------------------------------- | -------------------------------------- | ------------------ |
| `network`      | Outbound HTTP(S) via `bitwire:plugin/http`                      | `hosts` allowlist (globs), or `"*"`    | Medium / High for `*` |
| `sockets`      | TCP/UDP and name lookup via `wasi:sockets` (`protocol` plugins only) | `hosts`, `ports`                  | High               |
| `credentials`  | Read/write named secrets via `bitwire:plugin/credentials`       | `keys`, `purpose`                      | Medium             |
| `storage`      | Private key-value store via `bitwire:plugin/kv`                 | `quota`                                | Low                |
| `files.read`   | Read this job's files under `/job` (post-processors)            | implicit per call                      | Low                |
| `files.write`  | Create and modify files under `/job`                            | implicit per call                      | Medium             |
| `files.fs`     | Pre-opened directories under `/mnt/<name>` (`wasi:filesystem`)  | user-picked directories                | High               |
| `exec`         | Run a host binary by declared name via `bitwire:plugin/exec`    | `programs` allowlist                   | High               |
| `engine.jobs`  | Read jobs / add jobs via `bitwire:plugin/engine`                | `"read"` or `"write"`                  | Medium             |
| `notify`       | Show OS notifications via `bitwire:plugin/notifications`        | —                                      | Low                |

Rules:

- `http` requests go through the engine's HTTP stack, so they honor proxy
  settings, TLS validation, and per-host connection limits, and are
  attributed to the plugin in logs. Redirects are followed only to granted
  hosts.
- `sockets` traffic does not pass through the engine's HTTP stack or proxy;
  the install dialog says so.
- Credentials are namespaced by plugin id; a plugin can never read another
  plugin's or the user's job credentials.
- `/job` is a per-call staging directory on the target volume that contains
  only the current job's files (hard links, or a rename where links are
  unsupported). A plugin never sees the rest of the download directory.
- `files.fs` directories enter the grant only through a `path` settings field
  the user fills in ([§7](#7-declarative-ui)).
- `exec` resolves `programs` against `PATH` at grant time and pins the
  absolute path; arguments are passed as an array (no shell). Arguments under
  `/job` or `/mnt` are translated to host paths; the working directory is the
  staging directory.
- High-risk capabilities show an explicit warning and are never auto-granted,
  even on update from a verified publisher.

## 5. Host integration

```text
                    ┌───────────────── bitwired ─────────────────┐
  ProtocolPort ◄────┤  PluginProtocolAdapter ──┐                 │
  ResolverPort ◄────┤  PluginResolverAdapter ──┼─► Instance pool ─┼─► Wasmtime Store
  PostProcessPort ◄─┤  PluginPostAdapter ──────┤   (per plugin)  │    (fuel, epoch,
  NotifyPort ◄──────┤  PluginNotifyAdapter ────┘                 │     memory limit)
                    │  Capability broker ◄── host imports ◄──────┤
                    └────────────────────────────────────────────┘
```

- **Compilation**: components are compiled once with Cranelift and cached in
  an owner-only directory (`<data_dir>/plugins/cache`, keyed by wasm digest,
  Wasmtime version, and target).
- **Instances**: a pool per plugin ([§3.2](#32-limits)), evicted after 60 s
  idle. Instances are stateless between calls except through the `storage`
  capability; `lifecycle.init` runs once per new instance.
- **Limits**: memory cap per store; epoch interruption enforces wall-time
  timeouts; fuel caps CPU for resolver and UI calls.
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

**Protocol plugins and the transfer engine.** The core plans segments from
`probe-result` exactly as for built-ins. For each segment the host calls
`open` on its own instance and pulls bytes with `transfer.read`, after
acquiring the same number of tokens from the job's bandwidth bucket; a guest
runs only while called, so pacing reads paces its upstream. Storage,
checkpointing, and verification stay in the core. `max-connections` caps the
segment count, as does the instance limit.

**Error mapping.**

| `plugin-error`      | Core effect                                             |
| ------------------- | ------------------------------------------------------- |
| `not-applicable`    | Next candidate adapter is tried                         |
| `transient`         | `Retry::Transient` (backoff)                            |
| `retry-after(s)`    | `Retry::TransientAfter`                                 |
| `change-source`     | `Retry::ChangeSource` (source demoted)                  |
| `auth-required`     | Job fails with `auth_required`                          |
| `fatal`             | Job fails; message shown to the user                    |

## 6. WIT package

The package lives in `wit/bitwire-plugin.wit`; its WASI 0.2.9 dependencies are
vendored under `wit/deps/`.

```wit
package bitwire:plugin@1.0.0;

interface types {
    record header { name: string, value: string }

    record request-context {
        headers: list<header>,
        referrer: option<string>,
        user-agent: option<string>,
    }

    record checksum { algorithm: string, hex: string }

    record remote-resource {
        name: string,
        url: string,
        size: option<u64>,
        mime: option<string>,
        checksums: list<checksum>,
        headers: list<header>,
        mirrors: list<string>,
    }

    type metadata = list<tuple<string, string>>;

    variant plugin-error {
        not-applicable,
        transient(string),
        retry-after(u32),          // seconds
        change-source(string),
        auth-required(string),
        fatal(string),
    }

    variant host-error {
        denied(string),            // capability not granted
        quota-exceeded,
        invalid(string),
        failed(string),
    }
}

// Exports

interface lifecycle {
    init: func(settings-json: string) -> result<_, string>;
    on-settings-changed: func(settings-json: string) -> result<_, string>;
}

interface resolver {
    use types.{request-context, remote-resource, metadata, plugin-error};

    record resolution {
        title: option<string>,
        resources: list<remote-resource>,
        meta: metadata,
    }

    resolve: func(url: string, context: request-context) -> result<resolution, plugin-error>;
}

interface protocol {
    use types.{request-context, checksum, plugin-error};

    record probe-result {
        size: option<u64>,
        has-ranges: bool,
        validator: option<string>,
        suggested-name: option<string>,
        mime: option<string>,
        checksums: list<checksum>,
        max-connections: option<u16>,
    }

    record byte-range { start: u64, end: option<u64> }   // end exclusive; none = to the end

    resource transfer {
        read: func(max-bytes: u32) -> result<list<u8>, plugin-error>;   // empty list = end of range
    }

    probe: func(url: string, context: request-context) -> result<probe-result, plugin-error>;
    open: func(url: string, context: request-context, range: byte-range) -> result<transfer, plugin-error>;
}

interface post-processor {
    use types.{metadata, plugin-error};

    record step-input {
        path: string,              // under /job
        job-id: string,
        mime: option<string>,
        options: metadata,
    }

    record step-output {
        path: string,
        is-input-kept: bool,
        message: option<string>,
        meta: metadata,
    }

    run: func(step: step-input) -> result<step-output, plugin-error>;
}

interface notifier {
    use types.{plugin-error};

    enum severity { info, success, warning, failure }

    record notification {
        title: string,
        body: string,
        job-id: option<string>,
        severity: severity,
    }

    send: func(notification: notification) -> result<_, plugin-error>;
}

interface ui {
    describe: func() -> string;    // ui-schema v1 document
    on-action: func(action-id: string, job-ids: list<string>) -> result<_, string>;
}

// Host-provided imports

interface http {
    use types.{header, host-error};

    record request {
        method: string,
        url: string,
        headers: list<header>,
        body: option<list<u8>>,
    }

    resource response-body {
        read: func(max-bytes: u32) -> result<list<u8>, host-error>;   // empty list = end
    }

    record response { status: u16, headers: list<header>, body: response-body }

    send: func(request: request) -> result<response, host-error>;
}

interface kv {
    use types.{host-error};

    get: func(key: string) -> result<option<list<u8>>, host-error>;
    set: func(key: string, value: list<u8>) -> result<_, host-error>;
    delete: func(key: string) -> result<_, host-error>;
    list-keys: func(prefix: string) -> result<list<string>, host-error>;
}

interface credentials {
    use types.{host-error};

    get: func(key: string) -> result<option<string>, host-error>;
    set: func(key: string, value: string) -> result<_, host-error>;
    delete: func(key: string) -> result<_, host-error>;
}

interface exec {
    use types.{host-error};

    record exec-result { status: s32, stdout: list<u8>, stderr: list<u8> }

    run: func(program: string, args: list<string>) -> result<exec-result, host-error>;
}

interface engine {
    use types.{header, metadata, host-error};

    record job-summary {
        id: string,
        name: string,
        state: string,
        url: string,
        size: option<u64>,
        meta: metadata,
    }

    record new-job {
        url: string,
        directory: option<string>,
        queue: option<string>,
        headers: list<header>,
    }

    get-job: func(id: string) -> result<job-summary, host-error>;
    list-jobs: func(state: option<string>, limit: u32) -> result<list<job-summary>, host-error>;
    add-job: func(job: new-job) -> result<string, host-error>;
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
    include wasi:cli/imports@0.2.9;

    import http;
    import kv;
    import credentials;
    import exec;
    import engine;
    import notifications;
    import log;

    export lifecycle;
}

world resolver-plugin       { include base; export resolver; }
world protocol-plugin       { include base; export protocol; }
world post-processor-plugin { include base; export post-processor; }
world notifier-plugin       { include base; export notifier; }
```

- CI resolves `wit/` against the vendored WASI 0.2.9 packages with
  `wasm-tools component wit`, then builds and validates a dummy component
  (`component embed --dummy` → `component new` → `validate`) for every world.
- A plugin that provides several kinds, or `ui`, defines its own world:
  `world my-plugin { include bitwire:plugin/resolver-plugin@1.0.0; export bitwire:plugin/ui@1.0.0; }`.
  The host does not look at world names; it accepts any component whose
  imports it can satisfy and whose exports cover `lifecycle` and the manifest's
  extensions.
- Imports are always linkable but **fail at call time** with
  `host-error.denied` if the capability is not granted, so a single compiled
  component works under any grant set.
- `metadata` returned by a resolver or post-processor is stored on the job
  under the plugin's id and is what job columns and `when` predicates read.
- `kv` calls are individually atomic and last-writer-wins across instances;
  there are no transactions. The store is removed on uninstall.
- `engine.list-jobs` returns at most 1,000 rows; `add-job` requires
  `engine.jobs = "write"`.

## 7. Declarative UI

Plugins never inject HTML. `ui.describe` returns one JSON document conforming
to **ui-schema v1** (JSON Schema published as `api/ui-schema-1.json`), which
every client renders natively: the desktop app and web UI as forms, columns,
and menu entries; the CLI as `bitwire plugin config <id> [key=value…]`.

```json
{
  "version": 1,
  "settings": [
    { "id": "token", "type": "secret", "label": "@settings-token", "credentialKey": "github-token" },
    { "id": "prefer", "type": "select", "label": "@settings-prefer",
      "options": ["latest", "prerelease"], "default": "latest" },
    { "id": "include", "type": "string", "label": "@settings-include", "placeholder": "*.tar.gz" }
  ],
  "columns": [
    { "id": "tag", "label": "@column-tag", "metaKey": "release-tag" }
  ],
  "contextActions": [
    { "id": "copy-checksums", "label": "@action-copy-checksums", "when": "job.host == 'github.com'" }
  ]
}
```

| Element          | Properties                                                                                   |
| ---------------- | -------------------------------------------------------------------------------------------- |
| `settings[]`     | `id`, `type`, `label`, optional `description`, `default`, `required`, `placeholder`; `options` for `select`/`multiselect`; `min`/`max` for `number`; `credentialKey` for `secret` |
| `columns[]`      | `id`, `label`, `metaKey` (a key of the plugin's job metadata), optional `align`              |
| `contextActions[]` | `id`, `label`, optional `when`; invoked through `ui.on-action`                             |

- Field types: `string`, `number`, `bool`, `select`, `multiselect`, `secret`, `path`, `info`.
- Settings are stored by the engine and passed to `lifecycle` as a JSON
  object keyed by `id`. `secret` values go to the keychain under
  `credentialKey` and are never included in that JSON.
- Labels starting with `@` resolve from the plugin's Fluent files.
- A document that fails validation disables the plugin's UI contribution only.

**`when` predicates** are side-effect-free expressions of at most 256
characters, evaluated by the client per selected job; an action is shown when
the predicate holds for every selected job.

```text
expr    = and { "||" and }
and     = unary { "&&" unary }
unary   = "!" unary | "(" expr ")" | compare
compare = operand [ ("==" | "!=" | "<" | "<=" | ">" | ">=" | "=~") operand ]
operand = field | 'string' | number | "true" | "false"
```

Fields: `job.state`, `job.host`, `job.scheme`, `job.ext`, `job.mime`,
`job.size`, `job.queue`, `job.category`, `job.adapter`, `job.meta.<key>`,
`selection.count`. `=~` is a glob match. An unknown field or a type mismatch
evaluates to false.

## 8. Lifecycle

```text
discover ─► download ─► verify signature ─► review capabilities ─► install
   ─► compile (cache) ─► init(settings) ─► enabled ◄─► disabled ─► uninstall
```

| Event            | Host behavior                                                                 |
| ---------------- | ----------------------------------------------------------------------------- |
| Install          | Verify signature & digest; show manifest + capability review; user approves  |
| Enable           | Compile/cache, instantiate, call `lifecycle.init`; failures keep it disabled   |
| Update available | Background check (if enabled); auto-update only if capabilities unchanged      |
| Settings change  | `on-settings-changed`; invalid settings rejected with the plugin's message    |
| Disable          | In-flight calls finish or time out; adapters deregistered; jobs using it move to `Paused` |
| Uninstall        | Remove package, cache, KV store; optionally keep credentials (asked)          |

CLI equivalents: `bitwire plugin install <id|path|url>`, `list`, `enable`,
`disable`, `update`, `uninstall`, `grant <id> <capability>`, `revoke`,
`config`, `logs <id>`.

## 9. Distribution

### 9.1 Registry

The registry is a signed static index reviewed in Git and served from a CDN
(ADR-0009). It ships in v0.3.

| File                              | Contents                                                              |
| --------------------------------- | --------------------------------------------------------------------- |
| `index.json`                      | `serial`, `expires`, plugin summaries, digests of every per-plugin file, blocklist |
| `index.json.minisig`              | Ed25519 signature by the registry key                                 |
| `plugins/<id>.json`               | Versions: package digest, size, `api`, `min-engine`, capabilities, publisher identity, yanked flag |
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

### 9.2 Sideloading

Installing a local `.bwx` or URL is allowed with a clear "unverified" warning;
a signature is optional. Organizations can enforce
`plugins.allow_sideload = false` and a private registry through managed
policy ([ARCHITECTURE §12.4](ARCHITECTURE.md#124-configuration)).
`bitwire plugin dev ./my-plugin` sideloads a build directory and hot-reloads it.

### 9.3 Review policy (summary)

Rejected: DRM circumvention, malware, credential exfiltration, ad/affiliate
injection, obfuscated code without source, capabilities broader than the
stated purpose. Required: source link, license, README describing every
requested capability.

## 10. Versioning and compatibility

| Change                                         | Version bump of `bitwire:plugin` |
| ---------------------------------------------- | -------------------------------- |
| New optional interface or new world            | Minor                            |
| New field in a record / new variant case       | Major (WIT records are not extensible) — batched |
| Removed/renamed function or type               | Major                            |
| Host behavior change visible to plugins        | Minor + changelog                |

- This document specifies `1.0.0`. Engines v0.2–v0.4 ship release candidates
  (`1.0.0-rc.1` without `protocol` in v0.2, `1.0.0-rc.2` with it in v0.3);
  the package is frozen at engine v1.0. Plugins built against a release
  candidate must be rebuilt for the next one.
- After 1.0 the engine embeds adapters for the current and previous major WIT
  version. `min-engine` gates installation; `api` gates instantiation.
- Plugins target WASI 0.2. Native async (WASI 0.3) arrives in a later minor
  as additional worlds.

## 11. SDKs and tooling

| Tool / SDK          | Description                                                                 |
| ------------------- | --------------------------------------------------------------------------- |
| `bitwire-plugin` (Rust crate) | `wit-bindgen` bindings, typed helpers, `#[resolver]` / `#[post_processor]` macros; targets `wasm32-wasip2` |
| `@bitwire/plugin` (TS) | Types + `jco componentize` build; same interfaces                         |
| `bitwire-plugin-go` | TinyGo (`wasip2`) bindings via `wit-bindgen-go` (v0.3)                       |
| `bitwire-plugin` CLI     | `new` (templates), `build`, `test` (runs against an in-process engine), `pack`, `publish` |
| Conformance suite   | Port contract tests from `bw-testkit` exposed as `bitwire-plugin test --conformance` |
| Dev mode            | `bitwire plugin dev ./my-plugin` hot-reloads on rebuild, streams logs            |

### 11.1 Example: resolver in Rust

```rust
use bitwire_plugin::{resolver, Resolution, RemoteResource, RequestContext, PluginError, http};

#[resolver]
fn resolve(url: String, _context: RequestContext) -> Result<Resolution, PluginError> {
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
    })
}
```

### 11.2 Example: post-processor in TypeScript

```ts
import { definePostProcessor, log } from "@bitwire/plugin";
import { convertImage } from "./convert";

export const postProcessor = definePostProcessor(({ path, options }) => {
  const target = options.get("target") ?? "webp";
  log.info(`converting ${path} to ${target}`);
  const outputPath = convertImage(path, target);   // needs files.read and files.write
  return { path: outputPath, isInputKept: options.get("keep") === "true" };
});
```

## 12. First-party plugins

Shipped and maintained by the Bitwire team, both to dogfood the API and to
keep the core small. Installed on demand, not bundled.

| Plugin                    | Kind              | Milestone |
| ------------------------- | ----------------- | --------- |
| `bitwire.github-releases` | resolver          | v0.2      |
| `bitwire.ntfy`            | notifier          | v0.2      |
| `bitwire.ffmpeg-remux`    | post-processor (`exec: ffmpeg`) | v0.3 |
| `bitwire.par2`            | post-processor (`exec: par2`)   | v0.3 |
| `bitwire.s3`              | protocol          | v0.4      |
| `bitwire.webdav`          | protocol          | v0.4      |
