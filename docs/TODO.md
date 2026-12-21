# Deferred work

Work that cannot be done yet, written down so it is not lost. Nothing else
belongs here. [ROADMAP](ROADMAP.md) has the plan and [FEATURES](FEATURES.md)
has the full specs.

An item belongs in this file only when one of these is true:

- It depends on a feature that is not built. "Waiting on" names that feature.
- It needs a decision or a resource that only the maintainer can give. It goes
  under "Needs the maintainer".
- It is built but could not be checked on the real system. It goes under "Not
  verified yet", saying what was run and what was not.

None of these is a reason to add an item:

- The work is large.
- The work needs an engine or API change.
- The spec does not cover a detail. Make the conventional choice and write it
  into the spec in the same change.

In those cases, do the work.

When you build an item, delete its line in the same commit. When the feature
an item waits on is built, the item is due. A change should leave this file
shorter, not longer.

"Target" is a v0.1 phase or item from the roadmap. "Unscheduled" means no one
has decided yet.

## Engine

| Item | Waiting on | Target |
| --- | --- | --- |
| Per-queue speed limits | Bandwidth limiter | Phase 3 |
| Send cookies and custom headers with downloads | Encrypted request-context storage | Phase 3 |
| Verify checksums | — | Phase 4 |
| Undo for files moved to the Trash; the API can't restore them | Engine restore API | Unscheduled |
| **Undo** on the toasts after **Remove** and **Clear completed**, which should bring back the rows (and, for "Moved {n} files to the Trash.", the files); `job.remove` has no inverse | Engine restore API | Unscheduled |
| Replace the `trash` crate: 5.4.2 (December 2026) is its last release, and an advisory for that would fail `cargo deny` | A maintained library, or our own code | Unscheduled |
| Skip host-profile writes for private jobs | Private jobs | Unscheduled |
| A job that waits out another job's `Retry-After` before its probe shows as `Starting` with no "Retry in"; ARCHITECTURE §5.1 moves a job to `Waiting` only on a transient error or network loss, so reporting a host's quiet period needs a new event, or `retryAt` allowed while `Starting`, in the spec | — | Unscheduled |
| A `Retry-After` has no upper limit below the one-year technical cap, and **Retry** does not override a host's quiet period; F-2.3 gives neither a limit nor an override | — | Unscheduled |
| Stop counting retries while the network is down (F-2.3); per-connection and per-attempt retries both count every failure today | Network-down detection | Unscheduled |

## API

| Item | Waiting on | Target |
| --- | --- | --- |
| `job.get` `include`: `log` and `request` | Stored job events; stored request and response headers | Unscheduled |
| `job.add` name and checksum options; per-job connections, speed limit, headers, sign-in, user agent, and referrer | Per-job request options | Phase 3 |
| Edit those same fields with `job.update` | Per-job request options | Phase 3 |
| Capture scope for the browser extension; every connection gets admin access today | Browser extension | Phase 3 |
| `job.forget`: check log files and telemetry for traces | Log files, telemetry | Phase 5 |

Job data the API doesn't report, which the detail pane needs:

- [ ] The `disk_full` alert for a job of unknown size, or on a volume that has room again: FEATURES words it only with {volume} and {n}, so the pause keeps no details and the pane says "The disk is full."
- [ ] Category; categories are not built yet
- [ ] The host's learned connection limit, which `HostProfile` holds but the spec gives no field for
- [ ] The Stalled connection status: FEATURES lists it (Connections tab) without saying when a connection is stalled. The only related rule is slow-connection replacement below 25% of the job median (ARCHITECTURE 7.2), and `bw-adapter-http` has no timeout for a read that gets no data, so a silent connection stays open and shows "Waiting for data" while Downloading at speed 0
- [ ] Sources, and checksum results; jobs have no source records (multi-source) or checksums yet

## Settings

| Item | Waiting on | Target |
| --- | --- | --- |
| `settings.get` saying which layer each value comes from (default, `config.toml`, stored, `BITWIRE_*`, `--set`), for `config show --effective` and the Settings window | — | Unscheduled |
| Telling the user in the app that a `config.toml` is left in the data folder of a Linux or Windows install, which the engine no longer reads (it only says so on stderr) | — | Unscheduled |
| Managed policy that locks keys | — | Unscheduled |
| `bitwire config`, including `config show --effective` | CLI | Phase 4 |
| Keys for features not built yet, such as speed limits and file conflicts | Their features | With each feature |

Running downloads keep the settings they started with. This is by design for now.

## Desktop

### Window and job list

| Item | Waiting on | Target |
| --- | --- | --- |
| Sidebar **Categories** group (FEATURES §5 "Sidebar"); the sidebar lists All, the states, and the queues | Categories in the engine (F-3.3) | Unscheduled |
| Sidebar **Tags** group | Tags in the engine (v1) | v1 |
| Queue management in the sidebar: **+** beside **Queues**, and a queue's context menu with **Edit…** (name, concurrency, speed limit, folder), **Pause**, **Resume**, **Delete…**; queues are listed and shown as views only | Queue edit sheet, queue speed limit | Unscheduled |
| Drag to reorder rows in a queue view; the view lists jobs by queue position but the list has no drag handle | Queue moves (`job.move`) in the list | Unscheduled |
| Empty-state extras: **Add download** to this queue in a queue view, **Set up browser integration** and the paste hint on All, "No downloads" after the history is cleared, and the retention note on Completed | Add dialog queue choice, browser integration, history retention | Unscheduled |
| Sidebar width and collapse: the sidebar is fixed at `sidebar-width`; DESIGN §2 gives no way to resize or hide it | Spec wording | Unscheduled |
| Reorder queues in the sidebar | Sidebar, stored queue order | Unscheduled |
| Context menu entries **Copy URL**, **Edit…**, **Move to queue ▸**, **Move to top**, **Move to bottom**, and plugin actions; the menu lists the rest | Copy URL shortcut, edit sheet, queue moves, plugins | Unscheduled |
| Re-download title for several jobs: FEATURES §5.1 gives only "Download {name} again?"; "Download {n} downloads again?" is assumed from the other rows | Spec wording | Unscheduled |
| Header context menu that shows and hides columns, with the hidden **Connections** column and plugin columns (FEATURES §5 "Job list"); the list shows the seven default columns | Connection counts in the job list, plugins | Unscheduled |
| Reset the column layout to the defaults; the spec names no control for it, and `defaultLayout()` in `columns.ts` is what it would restore | Spec wording | Unscheduled |
| Search and filter | History search | Phase 4 |

### Settings window

| Item | Waiting on | Target |
| --- | --- | --- |
| General: category folders, open at login, clipboard watching, language | Their features | With each feature |
| Downloads: file conflicts, checksum discovery, history retention; only **Clear completed** is there | Their features | With each feature |
| Advanced: **Skip certificate checks for** (`tls.insecure_hosts`) | Engine key | Phase 3 |
| Advanced: idle exit, diagnostics, experimental flags | Their features | With each feature |
| Sections for Notifications, Limits, Proxies, Browser, Categories, Privacy, and Plugins | Their features | With each feature |

### Tray and menu bar

| Item | Waiting on | Target |
| --- | --- | --- |
| **Speed limit** submenu and its **Custom…** window | Bandwidth limiter | Phase 3 |
| Failures count as seen once the main window has focus, not once the Failed view is open | Sidebar | Unscheduled |
| Upload speed while seeding | Torrents | Unscheduled |
| Drop links on the Dock or menu bar icon | F-1.3 | Phase 3 |
| Stop an idle engine after **Quit Bitwire** | Idle exit | With the feature |

### Updates

| Item | Waiting on | Target |
| --- | --- | --- |
| Publish packages and feeds from the release workflow; they are uploaded as workflow artifacts | The real signing key | Phase 5 |
| Staged rollout of stable releases (10%, 50%, 100% over 72 h), with a halt on crashes | Crash reports | Unscheduled |
| `nightly` channel; ARCHITECTURE §15 names it, but nothing defines its feed file, its version numbers (they must be MSI-safe and order against `0.2.0-1` and `0.2.0`), which releases reach it, what switching to or from it does, or its settings label | Those rules in [RELEASING](RELEASING.md) and FEATURES | Unscheduled |
| **Check for updates** in the command palette and on the "older than your data" screen | Those screens | Unscheduled |
| Release notes in the update UI: the feed (ARCHITECTURE §15, RELEASING) has no notes field, and FEATURES does not say where notes show or whether they are plain text or Markdown | A feed field and those rules in [RELEASING](RELEASING.md) and FEATURES | Unscheduled |

### Add dialog

| Item | Waiting on | Target |
| --- | --- | --- |
| Name and checksum fields, and the Advanced section | `job.add` options | Phase 3 |
| Name-clash messages | Conflict handling | Phase 4 |
| Free-space warning when the folder's free space can't be read, such as a folder that doesn't exist yet; the dialog shows nothing, since FEATURES words no message and doesn't say whether to measure the nearest folder that exists | A decision on the wording | Unscheduled |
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

- [ ] The add dialog's free-space warning in the running desktop app and in a browser: it was tested through its model only
- [ ] Free space and the volume name on Windows and Linux: the Windows drive letter and the Linux mount point were not run on those systems, and the volume's label is not read on either; only macOS was run
- [ ] Windows sparse files: CI runs the call, but a failure falls back to a plain resize, so no test shows a part file ends up sparse
- [ ] Moving files to the Trash on Windows and Linux; the only test of the system Trash is ignored in CI, and it was run on macOS
- [ ] Unseen failures after a restart: tests cover the stored set and the first job load, but the real tray and its "{n} failed downloads" entry were not checked after a real quit and start
- [ ] The desktop app on Windows and Linux, including the tray, taskbar progress, and badges; it was run on macOS only
- [ ] In the desktop app: the folder picker, **Open** and **Reveal** on a file that exists, and theme changes reaching the other window
- [ ] **Reveal** for the data folder in the settings window: the file manager showing it on each OS, and the message when it cannot
- [ ] Installing an update on Windows and Linux; it was run on macOS with a throwaway key
- [ ] The signed packages and feed steps of the release workflow
- [ ] Job list scrolling with real frame timing; it was measured from a script
- [ ] Cookies stay off cross-host redirects; the test server can't redirect
- [ ] No-replace finalize on Linux and Windows: only CI ran it, on the runners' temp folders; NFS, CIFS, FUSE, and vfat on Linux, and FAT and SMB on Windows, were not tried
- [ ] Finalize by claim on network and FUSE mounts, and the `link` errors that select it on Linux and Windows volumes without hard links; it was run on exFAT (in CI and by hand) and FAT (by hand) disk images on macOS, and elsewhere only forced

## Needs the maintainer

- [ ] Signing: an Apple Developer ID, the secrets in [RELEASING](RELEASING.md), and a Windows signing route (phase 5, before the beta)
- [ ] The real update signing key: three steps in [RELEASING](RELEASING.md#signing)
