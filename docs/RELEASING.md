# Releasing

The **Release** workflow (`.github/workflows/release.yml`) builds the desktop
bundle on all six targets in [ARCHITECTURE §15](ARCHITECTURE.md#15-build-and-release).
Each bundle holds the app, `bitwired`, `bitwire`, and `bitwire-nmhost`.

| Platform      | Packages                |
| ------------- | ----------------------- |
| macOS         | `.app`, `.dmg`          |
| Windows x64   | `.msi`, NSIS `.exe`     |
| Windows arm64 | NSIS `.exe` (WiX can't build ARM64) |
| Linux         | `.deb`, `.rpm`, `.AppImage` |

## Versions

The workspace version decides what a build announces. Main carries the next release's version with `-dev`. A release commit sets the plain version or its `-rc.N`, and its tag is `v` and that version. A build whose version has a pre-release part announces `Z` as the fourth character of its peer-id prefix; only a plain version sends `0`.

`cargo xtask release-check --tag <tag>` fails unless the tag is `v` and the
workspace version. `cargo xtask check-version` fails when the workspace
version has no pre-release part. Run `cargo xtask check-version` on the head
before every push to main or to a `release/*` branch; CI is disabled, so
nothing runs it for you. The Release workflow runs `release-check` on the tag.
Patch releases come from release branches, which carry the next patch with
`-dev` between releases.

A release is cut on `release/X.Y`: the release commit sets the plain
version and is followed, in the same push, by the commit that sets
the next patch's `-dev`, so no branch head is ever a plain version.
The tag names the release commit, and `release-check` fails unless
that commit is on `release/X.Y`. `release/X.Y` is cut from main, the two
commits go in one push or one PR, and main moves to the next minor `-dev` in
its own PR.

The Windows MSI takes a numeric version: `X.Y.Z-rc.N` is built as
`X.Y.Z.N`, and a `-dev` dry run as `X.Y.Z.0`; every other bundle
keeps the version as it is. The **Release** workflow sets it for the MSI
alone, from `cargo xtask wix-config`. Windows Installer compares only the
first three fields when it looks for an upgrade, so an rc and its release are
one version to it. Whether Tauri's WiX template allows same-version upgrades
is not verified: the first rc dry run must install the rc MSI, then the
release's, and show a single install left. If it shows two, the template's
`MajorUpgrade` needs `AllowSameVersionUpgrades`.

## Dry run

Run **Release** from the Actions tab (or `gh workflow run release.yml`). The
packages are uploaded as workflow artifacts. Nothing is published.

## Before each release

- [ ] Compare IANA's [IPv4](https://www.iana.org/assignments/iana-ipv4-special-registry)
  and [IPv6](https://www.iana.org/assignments/iana-ipv6-special-registry)
  Special-Purpose Address Registries with the table in
  `crates/bw-core/src/special_addresses/table.rs` and the copy of the
  registry's rows in its test. If a registry changed, update both and the
  dates in the table's doc comment.
- [ ] Build the torrent adapter for release with its `libtorrent` feature and
  run `cargo xtask check-bridge-symbols` (CONTRIBUTING, "The libtorrent
  feature"): no test-only bridge symbol may ship.
- [ ] Run `cargo xtask check-release-features`: no release build may turn
  on a QA-only feature, such as the desktop shell's `qa-webdriver`, the
  WebDriver server QA drives the macOS app through
  ([ADR-0014](adr/0014-end-to-end-qa-in-vms.md)). The Release workflow runs
  it too.
- [ ] Run `cargo xtask check-bundled-binaries`: the workflow builds and
  stages, and the release Tauri config names, every binary
  [ARCHITECTURE §15](ARCHITECTURE.md#15-build-and-release) puts in the
  bundle (the list is `BUNDLED` in `xtask/src/bundled_binaries.rs`). The
  Release workflow runs it too.

## Signing

Signing turns on per platform when its secrets exist. Without them the build
still succeeds and the packages are unsigned.

**macOS (Developer ID + notarization).** Needs an Apple Developer Program
membership. Add these repository secrets:

| Secret | Value |
| --- | --- |
| `APPLE_CERTIFICATE` | Base64 of the "Developer ID Application" certificate exported as `.p12` |
| `APPLE_CERTIFICATE_PASSWORD` | The `.p12` export password |
| `APPLE_SIGNING_IDENTITY` | e.g. `Developer ID Application: Name (TEAMID)` |
| `APPLE_ID` | The Apple ID used for notarization |
| `APPLE_PASSWORD` | An app-specific password for that Apple ID |
| `APPLE_TEAM_ID` | The 10-character team ID |

**Windows (Authenticode).** Not wired up yet: it needs a code-signing
certificate (or Azure Trusted Signing account) first. Tauri signs through
`bundle.windows.signCommand`, which will read the credentials from secrets.

**Updates (Ed25519).** The app installs only updates signed with the
project's key. Until the key exists, builds have no public key and say "This
build doesn't get updates." To set it up, once:

1. Run `pnpm tauri signer generate -w <file outside the repository>` and
   choose a password. Keep a backup: without this key, installed apps can
   never be updated again.
2. Add the private key and its password as the repository secrets
   `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
3. Put the public key in `plugins.updater.pubkey` in
   `apps/desktop/tauri.conf.json` and commit it.

## Updates

With the key in place, **Release** also builds a signed update package per
platform and the feeds as the `update-feeds` artifact. A feed is one JSON file
per channel, which the app reads from the assets of the release tagged
`updates`:

| Version | Feeds |
| --- | --- |
| Stable, such as `0.2.0` | `stable.json` and `beta.json` |
| Pre-release, such as `0.2.0-1` | `beta.json` |

The part after the hyphen must be a number, because MSI packages allow nothing
else. Switching from Beta to Stable never installs an older version; the app
waits until stable is newer.

Publishing is by hand for now: upload the packages to the release `v<version>`
first, then replace the feeds in the release `updates`. To stop a bad release,
put the previous feed back; apps that downloaded it but have not installed it
drop it at their next check.

To try an update without publishing, build two versions with `--config`
overrides for `version`, `identifier`, and `plugins.updater` (a throwaway key,
`endpoints` on `http://127.0.0.1`, `dangerousInsecureTransportProtocol`), and
serve a feed written by `cargo xtask update-feed <packages> <output> --url
<base>`.

## Third-party notices

cargo-deny lists the licenses of the crates a package holds. A package
built with `bw-adapter-torrent`'s `libtorrent` feature also holds C++ that
is not a crate, and its `THIRD_PARTY_LICENSES` carries these by hand, all
from the folder the `vendor-torrent` xtask unpacks (`.vendor/torrent`),
from the archives pinned in `crates/bw-adapter-torrent/vendor/sources.toml`:

| Component | License | Notice to carry | Packages |
| --- | --- | --- | --- |
| libtorrent-rasterbar 2.0.16 | BSD-3-Clause | `libtorrent/LICENSE` (it holds `COPYING`'s text and the sections below) | all |
| libtorrent's `puff.cpp` (Mark Adler) | zlib-style | the `puff.c` section of `libtorrent/LICENSE`, and the notice in `libtorrent/include/libtorrent/puff.hpp` | all |
| libtorrent's `src/ed25519` (Orson Peters) | zlib, and public domain | `libtorrent/src/ed25519/LICENSE` | all |
| libtorrent's `deps/try_signal` | BSD-3-Clause | `libtorrent/deps/try_signal/LICENSE` | all |
| libtorrent's `sha1.cpp` and `sha256.cpp` | public domain | their sections of `libtorrent/LICENSE` | Linux |
| libtorrent's `include/libtorrent/aux_/route.h` (Apple, and the University of California) | APSL-2.0, and BSD-4-Clause with the advertising clause | the file's own header, and the `route.h` section of `libtorrent/LICENSE` | macOS |
| Boost 1.93.0 (headers) | BSL-1.0 | `boost/LICENSE_1_0.txt` | all |

What each platform compiles is in ADR-0007's addendum, "Notices". The
advertising clause asks that advertising which mentions a feature or use
of `route.h` acknowledge the University of California, Berkeley and its
contributors. APSL-2.0 is not accepted for a package yet (TODO, "Needs
the maintainer"): no macOS package ships the feature until that is
decided.

The front end also bundles npm packages, which cargo-deny does not see. Only
the package below is listed so far; the licences of the other bundled npm
packages are not yet audited or listed (#392):

| Component | License | Notice to carry | Packages |
| --- | --- | --- | --- |
| `@fluent/bundle` 0.19.1 (Mozilla) | Apache-2.0 | the Apache License 2.0 text; the package ships no `NOTICE` file | all |

## Still to do

- Publishing the packages and feeds to GitHub releases from the workflow.
- SBOM (CycloneDX), SLSA provenance, and `THIRD_PARTY_LICENSES` in each package.
- musl and FreeBSD builds of the engine and CLI.
