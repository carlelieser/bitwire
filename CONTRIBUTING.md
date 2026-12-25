# Contributing

## UI changes

Render a UI change in a browser before opening the pull request: run
`pnpm preview:fake` in `apps/ui`, open the scenario that shows the change, in
light and dark, and say in the PR what you saw. Passing tests do not replace
this. If no scenario can show the change, extend the fake engine under
`apps/ui/src/preview/`. [apps/ui/README.md](apps/ui/README.md) explains the
scenarios.

Text a person reads comes from the string catalogue, never from a screen's
code; *Strings and the catalogue* in the same README says how to add a message
and how to extract a screen.

## The browser extension

`apps/extension` holds the browser extension, one TypeScript code base with a
manifest per browser (Chromium MV3 and Firefox MV3). Run these in that
folder:

| Command | What it does |
| --- | --- |
| `pnpm check` | Type-check |
| `pnpm test` | Unit tests |
| `pnpm build` | Type-check, then write `dist/chromium` and `dist/firefox`, each a folder the browser loads unpacked |
| `pnpm smoke` | Builds Chromium and starts it with the extension through Playwright; checks the service worker starts and the manifest loads |
| `pnpm lint` | Builds Firefox and runs `web-ext lint` on it |

Playwright and `web-ext` are development tools and ship in nothing. The smoke
uses Playwright's own Chromium; install it once with
`pnpm exec playwright install chromium`.

Load `dist/chromium` from `chrome://extensions` (Developer mode, Load
unpacked) or `dist/firefox` from `about:debugging` (This Firefox, Load
Temporary Add-on, `manifest.json`). `extension-ids.toml` lists the ids the
extension is known by.

## Running the desktop app

Build the engine once, then start the app with the engine and data folder
kept apart from your own:

```sh
cargo build -p bitwired
BITWIRE_DATA_DIR=/tmp/bitwire-dev pnpm tauri dev
```

Run both from the repository root. `tauri dev` starts the UI dev server on
port 1420 and the app finds `bitwired` beside its own binary. A debug build
that finds none there starts the one built into its own `target` folder.

The running app is unpackaged, so macOS has no bundle for it, and OS
notifications there need the packaged debug app, signed again after
bundling since the bundler signs only its binary:

```sh
cargo build -p bitwired
pnpm tauri build --debug --bundles app
codesign --force --deep -s - target/debug/bundle/macos/Bitwire.app
open --env BITWIRE_DATA_DIR=/tmp/bitwire-dev target/debug/bundle/macos/Bitwire.app
```

The bundle holds no `bitwired`; the debug app starts the one in
`target/debug`. When the checkout is in a folder macOS protects, such as
Documents or Desktop, macOS asks once whether Bitwire may open files there
before the engine can start.

### The QA WebDriver server

QA drives the macOS app through W3C WebDriver from a server built into
the shell ([ADR-0014](docs/adr/0014-end-to-end-qa-in-vms.md)); Windows
and Linux use `tauri-driver` instead. The server
([`tauri-plugin-wdio-webdriver`](https://crates.io/crates/tauri-plugin-wdio-webdriver),
pinned exactly) is compiled in only with the shell's non-default
`qa-webdriver` feature, and only on macOS. It starts only when the app is
given a port, as `--qa-webdriver-port 4445` or `--qa-webdriver-port=4445`.
A debug app bundled with the UI starts with it so:

```sh
cargo build -p bitwired
pnpm tauri build --debug --bundles app --features qa-webdriver
target/debug/bundle/macos/Bitwire.app/Contents/MacOS/bitwire-desktop --qa-webdriver-port 4445
```

A plain `cargo build -p bitwire-desktop --features qa-webdriver` loads the
UI from the dev server instead, so its window stays empty unless
`pnpm --filter @bitwire/ui dev` is running.

The server listens on 127.0.0.1 alone and refuses a request with an
`Origin` header or a `Host` that is not loopback on its port. Without the
argument the app opens no port. With a value that is not a port from 1 to
65535, or with the argument given twice, it says so and exits with status
2. A port already in use leaves the app running without the server and
without a message, so a client waits for `GET /status` to answer
`"ready": true` before it opens a session. The window looks the same
either way. A new version of the plugin is read, like the first, before
its pin moves.

## Tests

Run the Rust tests from the repository root with
[cargo-nextest](https://nexte.st), which runs each test in its own process:

```sh
cargo nextest run --workspace --locked --no-fail-fast
```

`.config/nextest.toml` names any test still running after a minute and
never retries one. Because each test has its own process, a test owns all
of its state: no statics, environment variables, temp paths or ports shared
with another test, and no order between tests.

A crate's integration tests are one test binary, `tests/it`: each file is
a module declared in `tests/it/main.rs`, and shared code is an ordinary
module of it (`tests/it/support`). Every binary is linked on its own and
checked by macOS on its first run, so a new test file goes in `tests/it/`
with a `mod` line, never directly in `tests/`. A file stays a binary of its
own only when it must: it sets its process's environment
(`bw-adapter-fs/tests/system_trash.rs`, `bw-rpc-client/tests/relative_data_dir.rs`),
or its tests start it as a stand-in engine that ignores being asked to
stop (`apps/desktop/tests/stop`).
A test that runs its own binary as a child names itself with
`bw_testkit::executable::test_name(module_path!(), ...)`.

The plugin host's tests build a resolver plugin for `wasm32-wasip2`
(`crates/bw-plugin-host/fixtures/resolver`) into `target/plugin-fixture`.
The first run fetches that crate's dependencies (`wit-bindgen`) from
crates.io, so it needs the network once; later runs use the cache.

### The libtorrent feature

`bw-adapter-torrent` compiles libtorrent and its C++ bridge only with its
`libtorrent` feature, which the run above leaves off. A change to that
crate, its C++, or the swarm port also passes a second gate. Fetch the
pinned sources once (into `.vendor/torrent`, ignored by git; `--from
<folder>` takes archives already downloaded), then build, lint, and test
the crate with the feature:

```sh
cargo xtask vendor-torrent
cargo build -p bw-adapter-torrent --features libtorrent --all-targets --locked
cargo clippy -p bw-adapter-torrent --features libtorrent --all-targets --locked -- -D warnings
cargo nextest run -p bw-adapter-torrent --features libtorrent --locked --no-fail-fast
```

It needs a C++17 compiler and nothing else from the system: no Boost
library, no OpenSSL ([ADR-0007](docs/adr/0007-bittorrent-libtorrent-rasterbar.md)).

The crate's own tests also turn on its `test-support` feature (a
dev-dependency on itself), which compiles a few `test_` reads of
libtorrent's state on both sides of the bridge. A release build must hold
none of them; check one with:

```sh
cargo build --release -p bw-adapter-torrent --features libtorrent --locked
cargo xtask check-bridge-symbols
```

No crate has doc examples to run, so every library sets `doctest = false`.
A crate that gains one removes that line, and
`cargo test --workspace --doc --locked` then runs as well.

Builds are faster with [sccache](https://github.com/mozilla/sccache), which
is optional: install it and set `[build] rustc-wrapper = "sccache"` in your
own `~/.cargo/config.toml`, not the repository's.

A test must pass or fail the same way on any machine, however slow. So an
assertion follows an event, never a duration:

- Don't sleep to let something happen, and don't poll against a deadline.
  Wait for the event itself: a state commit, a published event, a stream at
  a gate, a line a process prints, its exit.
- Don't read the real clock. Async tests run with
  `#[tokio::test(start_paused = true)]` and give the engine a clock on
  Tokio's time (`PausedClock` in `bw-testkit`). Paused time moves only once
  every task waits, so a timer in a test fires only when nothing else is
  left to happen.
- Bound a wait in paused time, never in real time. The bw-app tests'
  `Watch::until` and `Fixture::wait_for` do this for you.
- A test that drives a real process or a real socket from another thread
  waits on its events with no deadline; CI's timeout ends one that hangs.
- Over real sockets, paused time is no bound either: when the runtime
  parks while bytes are still in the kernel, it jumps to the next timer.
  Such a test runs the server and the engine on a `ManualClock` and moves
  it only once their events show the bytes arrived
  (`bw-engine/tests/it/support/capped.rs`).
- No widened tolerances, retries, or lower-bound-only timing checks.

`cargo xtask check-test-time` fails CI on a real sleep, a read of std's
clocks, a Tokio timer in a file whose tests run on real time, or a Tokio
`timeout` or `sleep` in a file whose paused tests open a real socket or a
test kit server (allow-list in `xtask/src/paused_sockets.rs`). It also
scans the library code of the test-support crates (`bw-testkit`): that code
names no Tokio timer, sleep, or clock read, and waits on the clock a test
injects, a gate, or an event instead. A place that reads the clock only as an origin and never waits on it can go on the
allow-list in `xtask/src/test_time.rs`, with its reason.

`cargo xtask check-release-features` fails when a release build would
turn on a QA-only feature, listed with its crate in the table in
`xtask/src/release_features.rs` (now the desktop shell's `qa-webdriver`).
It looks for the feature through its crate's default features, and for
its name or `all-features` in:

- any `.json`, `.json5` or `.toml` file in `apps/desktop` but its
  `Cargo.toml`;
- any workflow, since no workflow may name a QA feature;
- the root `package.json`;
- `.cargo/config.toml`;
- a file one of those passes to `--config` or `-c`.

A config made while a workflow runs, or a repository variable, is out of
its sight.

`cargo xtask check-bundled-binaries` fails when the release bundle leaves
out a binary: each of `BUNDLED` in `xtask/src/bundled_binaries.rs` must be
in the Release workflow's build line and staging loop (whose copy must name
the file `$bin-$triple$exe`) and in `externalBin` of
`apps/desktop/tauri.release.conf.json`. Comment lines do not count. Keep
`BUNDLED` in step with ARCHITECTURE §15 by hand.

`cargo xtask check-layers` also fails on a direct write to the terminal in
the desktop shell: `eprintln!`, `eprint!`, `println!`, `print!`, `dbg!`,
`stderr()` or `stdout()` anywhere in `apps/desktop/src` outside
`logged.rs` or a top-level `logged/` folder, test code left out
(`xtask/src/shell_lines.rs` lists what it does not see). It also fails
when it cannot tell where an inline `#[cfg(test)]` module ends (its
braces do not balance on a `}` line at the `mod` line's indent), and
when `apps/desktop/src` is missing or holds no file to read. The shell
writes each line through
`logged::said("fixed words")`, `logged::failed("what", Why::…)`,
`logged::counted("fixed words", count)`, or, for a window's line the
activation code builds, `logged::window_line`, so one
sink sees them all. The check is a structural guard, not a proof: it
cannot see a renamed import, `io::stderr` used as a value, a raw
descriptor write, a panic's message through the default hook (#301), or
a child process that inherits stdio, and it knows test code by file name,
so declare a `tests.rs`, `*_tests.rs` or `tests/` file only under
`#[cfg(test)]`. It counts braces in literals and after `//`, so a test
module holding a lone `'{'` fails it loudly.

## Dependencies

A dev-only tool (an npm devDependency or a CLI used only to build or test) may carry MPL-2.0 or another weak copyleft licence when nothing of it ships in a release. Anything that ships follows deny.toml's list.

## Checks

GitHub CI is off, so these run on your machine before a pull request
merges, each on its own, from the repository root:

```sh
cargo fmt --all --check
cargo xtask check-layers
cargo xtask check-test-time
cargo xtask check-release-features
cargo xtask check-bundled-binaries
cargo xtask check-fuzz-lock
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo nextest run --workspace --locked --no-fail-fast
```

`check-fuzz-lock` fails when `fuzz/Cargo.lock` holds a version of a crate
that `Cargo.lock` doesn't hold. After a change to `Cargo.lock`, refresh the
fuzz lock from it, never by resolving it fresh, which can pick newer versions
than the workspace pins: copy `Cargo.lock` over `fuzz/Cargo.lock`, then run
`cargo metadata --offline --manifest-path fuzz/Cargo.toml --format-version 1`
once. That keeps every version still used and drops the rest.

When a change touches the desktop shell, a QA-only feature, or
`check-release-features`, the shell is also linted and tested with its QA
feature on (on macOS, where the feature has code):

```sh
cargo clippy -p bitwire-desktop --features qa-webdriver --all-targets --locked -- -D warnings
cargo nextest run -p bitwire-desktop --features qa-webdriver --locked --no-fail-fast
```

and, in `apps/ui`, `pnpm check`, `pnpm test` and `pnpm build`; and, in
`apps/extension`, `pnpm check`, `pnpm test`, `pnpm build`, `pnpm lint` and
`pnpm smoke`.

## Merging

Pull requests land on `main` in merge trains, so that main only ever holds a
commit a passing run of the checks above ran on:

- **Intake.** A train takes up to six pull requests. Each must be open, not
  conflicting with `main`, past its one review (or small enough to need
  none), and have passed the checks once on its own branch. Rank 1 fixes go
  first, then by number.
- **Build.** A branch `train/<UTC yyyymmdd-hhmm>` is cut from the current
  `main`, and each pull request is merged into it in order with
  `git merge --no-ff`, never a rebase. One that conflicts with an earlier
  one waits for the next train.
- **Gate.** The checks run once on the train branch.
- **Land.** On a pass, `main` is fast-forwarded to the train
  (`git push origin train/…:main`, never forced), and each pull request
  shows as merged. If `main` moved meanwhile, the push is refused and the
  train is rebuilt.
- **Fail.** On a failure the train is halved, and the checks run on the
  first half, which lands if it passes; otherwise it is halved again. The
  one failing pull request goes back to its author as an issue. A failure
  that passes on a straight rerun lands the train, and the flaky test is
  filed as a bug.

While a train runs, nothing else is pushed to `main`. A pull request is not
brought level with `main` again after its own passing run unless it
conflicts.
