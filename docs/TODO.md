# Deferred work

What finished v0.1 items left out. [ROADMAP](ROADMAP.md) has the plan and
[FEATURES](FEATURES.md) has the full specs; this file tracks the gaps between
them and the code. When you defer something, add it here; when you build it,
delete its line in the same commit.

"Target" is a v0.1 phase or item from the roadmap. "Unscheduled" means no one
has decided yet.

State as of item 2.14 (auto-update).

## Engine

| Item | Waiting on | Target |
| --- | --- | --- |
| Per-host (16) and global (64) connection caps | Per-host limits | Phase 3 |
| Retry one failed connection instead of the whole attempt | Retry work | Phase 3 |
| Per-queue speed limits | Bandwidth limiter | Phase 3 |
| Send cookies and custom headers with downloads | Encrypted request-context storage | Phase 3 |
| Verify checksums | — | Phase 4 |
| Full filename sanitizer; today only the last path part is kept and control characters and trailing dots are dropped | — | Phase 4 |
| Faster no-overwrite rename (`renameat2`, `MoveFileExW`) | Finalize hardening | Phase 4 |
| Undo for files moved to the Trash; the API can't restore them | Toasts | Unscheduled |
| Replace the `trash` crate: 5.4.2 (December 2026) is its last release, and an advisory for that would fail `cargo deny` | A maintained library, or our own code | Unscheduled |
| Skip host-profile writes for private jobs | Private jobs | Unscheduled |
| `resume.on_remote_change`: `fail` and `trust`; today it always restarts | — | Unscheduled |
| `engine.pauseAll` doesn't hold back jobs added later | Decide whether it should | Unscheduled |
| Check for a name clash when renaming before the download starts; today it surfaces at finalize | — | Unscheduled |

## API

| Item | Waiting on | Target |
| --- | --- | --- |
| `job.get` `include`: `log` and `request` | Stored job events; stored request and response headers | Unscheduled |
| `job.add` name and checksum options; per-job connections, speed limit, headers, sign-in, user agent, and referrer | Per-job request options | Phase 3 |
| Edit those same fields with `job.update` | Per-job request options | Phase 3 |
| Capture scope for the browser extension; every connection gets admin access today | Browser extension | Phase 3 |
| `job.forget`: check log files and telemetry for traces | Log files, telemetry | Phase 5 |

Job data the API doesn't report, which the detail pane needs:

- [ ] The engine's error message (only the error `kind` is sent)
- [ ] Space needed and volume name when the disk is full
- [ ] Type, whether the download can resume, and category
- [ ] Elapsed time and average speed
- [ ] Each connection's host and retry count, and the host's learned limit
- [ ] Sources, and checksum results

## Settings

| Item | Waiting on | Target |
| --- | --- | --- |
| `config.toml`, `BITWIRE_*` variables, and command-line flags as settings layers | — | Unscheduled |
| Managed policy that locks keys | — | Unscheduled |
| `bitwire config`, including `config show --effective` | CLI | Phase 4 |
| Check that the download folder exists and is writable; today only that the path is absolute | — | Unscheduled |
| Keys for features not built yet, such as speed limits and file conflicts | Their features | With each feature |

Running downloads keep the settings they started with. This is by design for now.

## Desktop

### Window and job list

| Item | Waiting on | Target |
| --- | --- | --- |
| Sidebar contents: states, queues, categories, live counts; only the product name is there | Not in the roadmap breakdown | Unscheduled |
| Reorder queues in the sidebar | Sidebar, stored queue order | Unscheduled |
| Reconnect by itself when the engine stops (after 1, 2, and 4 s); today the banner only offers **Restart engine** | — | Unscheduled |
| Quit a stuck engine this shell did not start, and one that an update waits on; **Restart engine** kills only the engine the shell started, 10 s after asking it to stop (no SIGTERM step at 5 s) | A decision on signalling the `engine.lock` holder (FEATURES, Restart engine) | Unscheduled |
| Toasts; failed actions use a banner and **Copy** changes its own label | Toast component | Unscheduled |
| Context menu, including the detail pane's **⋯** | — | Unscheduled |
| Delete with its confirmation dialog | — | Unscheduled |
| Open and Reveal in the list, including `Enter` on a finished job; the tray menu has both | Commands for the window | Unscheduled |
| Resize and reorder columns | — | Unscheduled |
| "Retry in" detail on waiting jobs; dim rows while the engine is disconnected | — | Unscheduled |
| Search and filter | History search | Phase 4 |

### Settings window

| Item | Waiting on | Target |
| --- | --- | --- |
| General: category folders, open at login, clipboard watching, language | Their features | With each feature |
| Downloads: file conflicts, checksum discovery, history retention; only **Clear completed** is there | Their features | With each feature |
| Connections: per-server and total limits, changed remote files, insecure hosts | Per-host limits; engine keys | Phase 3 |
| Advanced: idle exit, diagnostics, experimental flags | Their features | With each feature |
| Sections for Notifications, Limits, Proxies, Browser, Categories, Privacy, and Plugins | Their features | With each feature |
| **Reveal** for the data folder; it only shows the path | Desktop shell command | Unscheduled |
| "Cleared {n} downloads" as a toast with **Undo**; it shows under the button today | Toasts | Unscheduled |

### Tray and menu bar

| Item | Waiting on | Target |
| --- | --- | --- |
| **Speed limit** submenu and its **Custom…** window | Bandwidth limiter | Phase 3 |
| "{n} more…", "Show all", and "{n} failed downloads" open the views they name; today they open the main window | Sidebar | Unscheduled |
| Failures count as seen once the main window has focus, not once the Failed view is open | Sidebar | Unscheduled |
| Remember unseen failures after the app quits | — | Unscheduled |
| Upload speed while seeding | Torrents | Unscheduled |
| Drop links on the Dock or menu bar icon | F-1.3 | Phase 3 |
| Stop an idle engine after **Quit Bitwire** | Idle exit | With the feature |

### Updates

| Item | Waiting on | Target |
| --- | --- | --- |
| Publish packages and feeds from the release workflow; they are uploaded as workflow artifacts | The real signing key | Phase 5 |
| Staged rollout of stable releases (10%, 50%, 100% over 72 h), with a halt on crashes | Crash reports | Unscheduled |
| `nightly` channel | — | Unscheduled |
| **Check for updates** in the command palette and on the "older than your data" screen | Those screens | Unscheduled |
| Release notes, and download progress in percent | — | Unscheduled |

### Add dialog

| Item | Waiting on | Target |
| --- | --- | --- |
| Name and checksum fields, and the Advanced section | `job.add` options | Phase 3 |
| **Choose…** for the folder; the shell command exists and the settings window uses it | — | Unscheduled |
| Name-clash messages | Conflict handling | Phase 4 |
| Free-space warning | — | Unscheduled |
| Sign-in for protected links | Credentials | Phase 3 |
| Open from drag and drop or the clipboard toast | F-1.2, F-1.3 | Phase 3 |
| Quick add, and the standalone window when the main window is hidden | — | Unscheduled |

### Detail pane

| Item | Waiting on | Target |
| --- | --- | --- |
| Log and Request tabs | `include`: `log`, `request` | Unscheduled |
| Sources tab | Source data in the API | Unscheduled |
| Integrity tab; failed blocks in the segment map | Checksums | Phase 4 |
| Post-processing rows | Post-processing (F-4.4) | v0.2 |
| **Sign in…** for `auth_required`; it offers Retry today | Credentials | Phase 3 |
| **Answer…** and **Turn on {plugin}** | Plugins | v0.2 |

## Not verified yet

- [ ] CI has not run on these branches; nothing is pushed
- [ ] `cargo-deny`: not installed locally, so licenses were checked by hand
- [ ] `aws-lc-sys` builds on Windows arm64 and Linux arm64
- [ ] The Windows storage code (sparse files) has been compiled but never run
- [ ] Moving files to the Trash on Windows and Linux; it was run on macOS
- [ ] The crash test on Windows and on CI hardware
- [ ] The nightly 1,000-kill run: estimated at one hour and 4 GB of disk, never measured
- [ ] The desktop app on Windows and Linux, including the tray, taskbar progress, and badges; it was run on macOS only
- [ ] The Linux desktop code has never been compiled
- [ ] In the desktop app: the folder picker, **Open** and **Reveal** on a file that exists, and theme changes reaching the other window
- [ ] Installing an update on Windows and Linux; it was run on macOS with a throwaway key
- [ ] Killing a stuck engine on Windows; the tests are Unix-only
- [ ] The signed packages and feed steps of the release workflow
- [ ] Job list scrolling with real frame timing; it was measured from a script
- [ ] Cookies stay off cross-host redirects; the test server can't redirect

## Needs the maintainer

- [ ] Signing: an Apple Developer ID, the secrets in [RELEASING](RELEASING.md), and a Windows signing route (phase 5, before the beta)
- [ ] The real update signing key: three steps in [RELEASING](RELEASING.md#signing)
