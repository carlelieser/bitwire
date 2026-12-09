# Releasing

The **Release** workflow (`.github/workflows/release.yml`) builds the desktop
bundle on all six targets in [ARCHITECTURE §15](ARCHITECTURE.md#15-build-and-release).
Each bundle holds the app, `bitwired`, and `bitwire`.

| Platform      | Packages                |
| ------------- | ----------------------- |
| macOS         | `.app`, `.dmg`          |
| Windows x64   | `.msi`, NSIS `.exe`     |
| Windows arm64 | NSIS `.exe` (WiX can't build ARM64) |
| Linux         | `.deb`, `.rpm`, `.AppImage` |

## Dry run

Run **Release** from the Actions tab (or `gh workflow run release.yml`). The
packages are uploaded as workflow artifacts. Nothing is published.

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

**Updater (Ed25519).** Not wired up yet: generate the key with
`pnpm tauri signer generate`, store the private key as
`TAURI_SIGNING_PRIVATE_KEY`, and put the public key in the updater config.

## Still to do

- Publishing to a GitHub release and the update channels.
- SBOM (CycloneDX), SLSA provenance, and `THIRD_PARTY_LICENSES` in each package.
- musl and FreeBSD builds of the engine and CLI.
