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
| Demote the source of a chunk that fails its `Content-Digest` | Multi-source jobs (F-2.2) | Unscheduled |
| Replace the `trash` crate: 5.4.2 (December 2026) is its last release, and an advisory for that would fail `cargo deny` | A maintained library, or our own code | Unscheduled |
| Torrents on main: the adapter's part store meeting the store contract; until then `job.add` refuses torrent and magnet inputs | Store-contract PR after #188 | v0.3 |
| A torrent's finished files are compared at join and rechecked before serving (A-93 f11) | The seeding PR | v0.3 |
| No release enables torrent downloads until PR-2b (finalize, trash, discard, removal and journal replay relative to the folder handle, A-70) has merged. | PR-2b | Before torrent downloads ship |
| A folder inside a torrent's folder marked at its rows (P-36 per-row marks): each row it applies to reads "Folder refused" with "See Folder", and a row whose own folder it is opens its Advanced section | Follow-up after #200 | v0.3 |
| Private downloads: the finished row in memory, search and counts of it, Re-download; removal as a Forget with Undo from zero (A-106) that writes no removal-journal row (A-104 Q4, A10); until then a finished one leaves the list as it completes, and an unfinished one is removed as any job is | #315's second PR | MVP |
| Private downloads: plugins never see or add a private job (A-104 Q5, A-106) | The plugin `engine` import | v0.2 |
| Private downloads: a private torrent stops at data complete and does not seed (A-106 P-46.2) | `job.add` taking torrent and magnet inputs, or #315's second PR | With #188 |
| Send tracker announces through the configured proxy (HTTP(S) announces as HTTP jobs do; UDP announces through SOCKS5 `UDP ASSOCIATE`, or skipped behind an HTTP proxy); until then they go direct | Proxies (F-2.5), its last slice | MVP |
| Tell a metered connection from the system, so seeding pauses on one (F-2.10); until then `NetEnvPort::is_metered` is false on every system and seeding never pauses for it | Network awareness (F-2.12), which reads metered state on Windows, macOS, and NetworkManager | v1 |
| Set libtorrent's `port_filter` from A-3's blocked-port table (`bw_core::net::BLOCKED_PORTS`) for DHT, PEX, LSD and magnet `x.pe` peers (A-93); only a tracker's peers are held to the table now | The torrent adapter's session, before the torrent gate (A-89) lifts | Before the torrent gate lifts |
| Pass an add's plugin values to plugins: `request-context.answers` from `RequestContext::answers_for` for the resolver a job's probe selects, and `step-input.options` from `step_options_for`; they are stored with the job until then | The engine running resolvers and post-processing steps for jobs (PLUGINS §5.2, §5.3) | v0.2 |
| Check an add's plugin values against each plugin's description (PLUGINS §7.5 "What the engine checks") and judge the add's rules on its facts `mime`, `suggestedName`, and `size` (FEATURES F-3.6); the add takes and bounds them today | Plugin descriptions in the engine, and rules on facts at the add | v0.2 |
| Portable mode (F-7.2): read `portable.flag` beside the program to put every folder in `<binary dir>/data` (ARCHITECTURE §8.2); until then the flag changes nothing, as secrets would still go to the OS keychain | The file vault (`credentials.backend = "vault"`, ARCHITECTURE §12.3) | v1 |
| Proxies (F-2.5): system proxy and PAC through the OS, proxy sign-in, and Settings → Proxies | Proxies | MVP |
| The OS origin marker (F-4.2, NFR-S6): quarantine with `kMDItemWhereFroms` on macOS, `Zone.Identifier` on Windows; private downloads keep the flag without the link | Origin marker | MVP |
| Check F-7.3's private-download Accept clause that the saved file carries no origin link; it holds while no marker is written | The OS origin marker (row above) | MVP |
| Checking on Linux whether a site's certificate was withdrawn (revocation), and showing "Certificate withdrawn" and "Certificate status unknown" there | #707 (held) | Unscheduled |

## API

| Item | Waiting on | Target |
| --- | --- | --- |
| Browser extension host holding the capture scope: the engine's capture token and scope exist (A-102 A3); the host that uses them is not built | Browser extension | Phase 3 |
| `capture.listConnected` (A-102 A5): on read, drop `capture.connected` entries whose browser is not one of the eight names or whose `extensionId` is not an extension id, as only the engine's own writes are checked today | The browser extension series, PR 4 (`capture.connect`, `capture.listConnected`) | Phase 3 |
| `job.forget`: check log files and telemetry for traces | Log files, telemetry | Phase 5 |
| `job.input` error 1105 (A-94) | Its follow-up PR | Unscheduled |
| `job.list {ids}` answers under A-29's listing rule (at most 1,000 views and 4 MiB, the rest as `unlisted`); until then the UI reads full views 250 ids at a time (A-130), after which it goes back to 1,000 and reads the `unlisted` ones | The engine follow-up for A-130 | Unscheduled |
| log `skippedCount` for logAfter gaps: dense entry seq as cursor, exact count, UI words from the PO (A-94) | Its follow-up PR; the UI words from the product owner | Unscheduled |

Job data the API doesn't report, which the detail pane needs:

- [ ] Sources; jobs have no source records (multi-source) yet

## CLI

| Item | Waiting on | Target |
| --- | --- | --- |
| The CLI's commands other than `config`, `ls`, `show`, `pause`, `resume`, `retry`, `rm`, `mv`, `limit`, `queue`, `get`, `add`, `engine`, `integrate`, and `completions` (F-5.2): `watch` | CLI, ROADMAP v0.1 phase 4 | MVP |
| `--private` (F-7.3), with `[private]` in `add` and `ls`, "Private: yes" in `show` and `isPrivate` in JSON; and capture accepting `private` | The CLI's `add` (A-95 slice 3) | MVP |

## Settings

| Item | Waiting on | Target |
| --- | --- | --- |
| Keys for features not built yet, such as upload speed limits | Their features | With each feature |

Running downloads keep the settings they started with, except speed limits, which apply to them at once. This is by design for now.

## Desktop

### Window and job list

| Item | Waiting on | Target |
| --- | --- | --- |
| The add dialog after a lost reply (FEATURES "Add dialog"): send each row's add key, and send the call's rows again with the same keys, so a resend never adds a job twice; until then the alert says the connection closed and Download may add the call's rows again | The dialog's follow-up; the engine takes add keys since #226 (A-37) | v0.1 |
| The add dialog's name lines, "Path too long" and kept-folder notes past the first 500 rows (P-40): rows past one `job.previewNames` show none, and a path too long there is refused at Download on its row | `job.previewNames` asked page by page over a whole Download, with each page numbered after the rows before it | v0.1 |
| Welcome flow steps 4 and 5 (FEATURES F-5.1): not built; until they are, the flow shows without them | MVP build | MVP |
| Welcome flow step 3, Browser integration (FEATURES F-5.1): not built; until it is, the flow shows without it | Browser extension | With the extension |
| Crash reports, the rest (FEATURES F-7.3): the **Keep crash reports** switch in Settings → Privacy and welcome step 5; the next-launch preview with **Save report…**; removing reports; a report for a crash of the app before it reaches the engine, and of every CLI command, not only `config`; QA's crash trigger | Crash reports, later slices | MVP |
| The crash reports' `N more not written` warning (ARCHITECTURE §12.2): not yet reported by `engine.diagnostics` among the warnings of its summary (P-78: `summary.txt` gains `Crash reports not saved: {n}` when n is above 0) | Diagnostics | MVP |
| Private downloads (FEATURES F-7.3) in the desktop app: the lock, the add dialog's **Private download** switch, the Edit sheet's line (P-46.7); until then only the engine's `job.add` asks for one | #315's fourth PR | MVP |
| Private downloads' nameless notifications, never in Recent downloads or the tray's Recent (P-46.4); until then their notifications name them | `job.state` carrying `isPrivate` (#315's third PR) | MVP |
| Sidebar **Tags** group | Tags in the engine (v1) | v1 |
| Empty-state extras: **Set up browser integration** on All, and the retention note on Completed | Browser extension, history retention (F-3.4) | With each feature |
| Plugin host work taken from a call's fuel inside each import (A-78), so a call spends no more than its fuel | Its PR, right after #149 | v0.1 |
| Plugin actions in the job context menu and the command palette (PLUGINS §7) and plugin columns in the job list (FEATURES §5 "Job list") | Plugins | v0.2 |

### Settings window

| Item | Waiting on | Target |
| --- | --- | --- |
| General: open at login, with P-110's macOS and Windows lines and **Open Login Items** (FEATURES F-5.1 *Settings*, texts recorded there), over the shell's `system_view`, `set_launch_at_login` and `open_login_items` | Welcome flow (launch at login), W5 | MVP |
| Launch at login on macOS: the bundled launch agent's plist, the `SMAppService.agent` binding with its two lock entries, and macOS below 13 answering `unavailable` (ARCHITECTURE §10.1) | Its PR, stacked on #406 | MVP |
| Appearance: Language, shown once Bitwire has a second language | Translations | v1 |
| Advanced: diagnostics, experimental flags | Their features | With each feature |
| Sections for Proxies, Browser integration, Privacy, and Plugins | Their features | With each feature |

### Bringing a window forward

| Item | Waiting on | Target |
| --- | --- | --- |
| From inside the app on Linux (FEATURES F-5.1 *Settings*, the Window row): a menu item or shortcut asks for an `xdg-activation` token with its own input's serial, so an open window comes forward where focus is guarded; until it is, it may stay behind without asking for attention | #261 (slice 2 of A-114) | Unscheduled |
| A notification click on Linux takes the notification server's `ActivationToken` and raises the window with it; until it does, it asks for attention, as the tray does | #259 | Unscheduled |
| The `window.raise` line (ARCHITECTURE §10.1) becomes an info line of the log file; until it does, it goes to the shell's stderr, with no switch | #260 (the log file, feat/log-file) | Unscheduled |
| **View log** on the slow-start banner and the Start failed screen, opening the engine's log file | #638 (the log file) | Unscheduled |
| **Save diagnostics…** on the Start failed screen | #502 (diagnostics, parked) | Unscheduled |
| **Restore backup** on the Start failed screen and `bitwired --restore-backup`, with P-83's confirmation and P-138's sentence for a copy older than schema 13 | #319 (held) | Unscheduled |

### Tray and menu bar

| Item | Waiting on | Target |
| --- | --- | --- |
| Upload speed while seeding | Torrents | Unscheduled |

### Updates

| Item | Waiting on | Target |
| --- | --- | --- |
| Publish packages and feeds from the release workflow; they are uploaded as workflow artifacts | The real signing key | Phase 5 |
| `nightly` channel; ARCHITECTURE §15 names it, but nothing defines its feed file, its version numbers (they must be MSI-safe and order against `0.2.0-1` and `0.2.0`), which releases reach it, what switching to or from it does, or its settings label | Those rules in [RELEASING](RELEASING.md) and FEATURES | After v0.3 |
| The update check through Bitwire's proxy (A-110, `proxy.resolveFor`) | Proxies (F-2.5) | MVP |
| Release notes in the update UI (plain text, FEATURES F-5.1): the feed (ARCHITECTURE §15, RELEASING) has no `notes` field yet | A feed field in [RELEASING](RELEASING.md), and the offer | v0.1 |
| Public benchmark suite (SPEC §8, 20 hosts): not in the repository; bench/ holds baselines only | A benchmark suite and its 20 hosts | v0.1 phase 5 |

### Add dialog

| Item | Waiting on | Target |
| --- | --- | --- |
| Drops of `.torrent` and `.metalink` files (the web view cannot pass a file's path), and of links on the macOS menu bar icon | Torrent and metalink adapters; a tray library with drop events | v0.2 |
| The "Same link as an earlier row" line, and asking about checked rows only (FEATURES §5 "Add dialog", the duplicate status) | Add dialog, after #248 | MVP |
| The dialog's retry of a `job.checkDuplicates` the engine refused for one row (it asks again without that row, three times at most; `add/duplicateAsk.ts`), deleted once the engine answers each row for itself (A-129) | The engine's per-row answer to `job.checkDuplicates` | MVP |

### Detail pane

| Item | Waiting on | Target |
| --- | --- | --- |
| Sources tab | Source data in the API | Unscheduled |
| Post-processing rows | Post-processing (F-4.4) | v0.2 |
| **Answer…** and **Turn on {plugin}** | Plugins | v0.2 |
| The plugin page's **Settings** tab, **Update to {version}…**, and **Run now** (FEATURES F-6.2) | Plugins, after #250 | v0.2 |
| The main and add windows on the real plugin gateway, and the old gateway removed: they move in the PR that first adds `plugin.ui` or `job.planSteps` | `plugin.ui` or `job.planSteps` | v0.2 |

## Not verified yet

- [ ] The managed policy on Windows: a read of a real `HKEY_LOCAL_MACHINE\Software\Policies\Bitwire` key. The conversion of its values (types, case, text, subkeys) is tested on every system; the Windows-only lines that open the key, list its values and subkeys, and read each value's type were not built or run on Windows
- [ ] The managed policy on macOS: the property list reader is tested on files in a temporary folder, but no configuration profile wrote `/Library/Managed Preferences/io.github.carlelieser.bitwire.plist` and no run read one
- [ ] The add dialog's free-space warning in the running desktop app: it was rendered in the browser preview only (the free space there is the fake engine's)
- [ ] The OS keychain behind request contexts (`Keychain` in `bw-adapter-os`) on Windows and Linux: it is tested over keyring's in-memory store and the engine over an in-memory keychain; no key was stored in or read from a real Credential Manager or Secret Service (on macOS a throwaway entry was stored, read back, and deleted in the login Keychain with no prompt)
- [ ] Volume labels on Windows and Linux: the label readers are tested on text and an unlabeled runner volume, and no labeled volume was mounted on either system
- [ ] The engine `bitwire` and the desktop app start on Windows: it is started with `CreateProcessW` (every client, the desktop too, with `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB`, and once more without `CREATE_BREAKAWAY_FROM_JOB` if the client's job forbids breakaway, `start/breakaway.rs`) and a handle list (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`) naming only its null stdin and stdout and its stderr pipe. That code was never linked or run on Windows, so no run checked that the engine starts there, works in the system's Windows folder (`GetSystemWindowsDirectoryW`, #519; the reading of the buffer is tested on every system), gets its arguments as quoted, reports its exit status and stderr, or is ended by `TerminateProcess`; that the start out of the client's job succeeds where the job allows breakaway, and that a job which forbids it is refused with `ERROR_ACCESS_DENIED` and the retry without breakaway starts the engine inside the job; that closing the console or its `Ctrl-C` leaves it running; or that a pipe the run holds (`bitwire config show | findstr x`, a fourth pipe from Node) ends when the run does (on Unix tests check the process group, the working folder, and the pipe; the quoting is tested on every system). CI is off: `bw-rpc-client` with its tests and `bitwire` were only type-checked and linted for Windows (`clippy --target x86_64-pc-windows-msvc` on macOS); the desktop crate was not, as `ring`'s build script needs the Windows C headers
- [ ] What a client trusts (A-167) on Windows and Linux: the pipe server's process and its token's user (`GetNamedPipeServerProcessId`, `OpenProcess`), the client's file open with `FILE_FLAG_OPEN_REPARSE_POINT` and its owner-only check, the settings file's check, and on Linux `SO_PEERCRED` and the POSIX access-list reads and removal (`getxattr`, `removexattr`) were type-checked and linted for Windows only, or not run; the parsing of both access-list forms is tested on every system, and the macOS calls and the Unix peer check ran
- [ ] What the engine a client starts inherits on Linux and FreeBSD (ARCHITECTURE §8.2): `close_range` with `CLOSE_RANGE_CLOEXEC`, and its fallbacks, the `/proc/self/fd` listing on Linux and every number below the descriptor limit on FreeBSD; only macOS ran the start, with its `/dev/fd` listing (a test checks a pipe the run holds ends while the engine runs), and the limit loop ran in a unit test. The Linux code was type-checked and linted on macOS (`clippy --target x86_64-unknown-linux-gnu -p bw-rpc-client --all-targets`) and never run; the FreeBSD code was not even type-checked, as no FreeBSD target is installed here
- [ ] `OsNetEnv` with the network really off on macOS, Windows, and Linux: the decision is tested with each system's own "no route" errors, but the real query ran only with the network on
- [ ] The Recycle Bin on a developer's Windows machine: a developer's own Recycle Bin cannot be redirected, so the test runs only on CI runners, where it shows a file leaves its folder, is listed by the Recycle Bin under the handle Bitwire keeps, and comes back to its name through Bitwire's restore folder; no run outside CI
- [ ] Unseen failures after a restart: tests cover the stored set and the first job load, but the real tray and its "{n} failed downloads" entry were not checked after a real quit and start
- [ ] The desktop app on Windows, including the tray, taskbar progress, and badges, and on Linux the taskbar progress and badges, and what the tray does when clicked: it was run on macOS; a QA run on one Linux guest (arm64) ran the app and read its tray menu
- [ ] An open window brought to the front on Linux (ARCHITECTURE §10.1): the activation token's path from a second start, its removal from the arguments, which environment variables a start removes, the hand-over's 2 s limit, and the call for attention without one or after 500 ms without focus are tested on Tauri's mock runtime with a fake activator and a manual clock, and the removal itself by the Linux-only test target `start_environment`, which has not run yet; GTK's `set_startup_id` and `present` and the hand-over on the session bus were built and linted on Linux, and QA B ran the launcher, a shell start, the tray, and a notification click (it asks for attention and does not raise the window) on GNOME Wayland, but not a notification's action buttons, a click in GNOME's notification list after the banner has gone, or any KDE or X11 desktop; the start's `take_activation_token`, its `window.start` line, the `start_environment` test, and the focus check and urgency hint in one main-thread step were not yet built for Linux
- [ ] The tray's **Plugins** submenu on every system: the menu is built and cleaned by code that every system runs in tests, and drawn through the same Tauri menu calls as the rest of the tray, but no system has shown it: not the macOS menu bar, a Windows tray, or a Linux StatusNotifierItem host, so how a disabled plugin-name line, a long label, or `&` in a label looks was not seen, nor was a click on an item brought to the main window
- [ ] The clipboard monitor and OS notifications with their buttons on Windows and Linux: built, with their logic tested, but never run. On macOS the packaged debug app ran once: it started the engine, a localhost download finished while its window was not in front, and the shell asked for notification permission, whose prompt the system log shows was displayed and was left unanswered; so no Bitwire notification or its buttons, no clipboard read (the monitor stayed off), no paste alert, and none of the Settings notices were seen in the real app
- [ ] Windows toasts answered from the Action Center (ARCHITECTURE §13): the per-user registration and its removal by both installers, the COM activator, the run Windows starts for a job's toast after Bitwire quit, the elevated run that registers no activator, and toasts built with the `windows` crate are written, with their XML, activation arguments, registry values, and uninstall steps tested on every OS; no toast was shown, timed out, or activated on Windows, and no installer with the uninstall steps was built or run
- [ ] macOS notifications answered after Bitwire quit (ARCHITECTURE §13): the packaged debug app, run from outside Documents, registered its three button categories and found nothing to remove at start, as the system log shows, though the log does not show whether its delegate was set; a localhost download then finished and its notification was refused, since macOS reports notifications off for its bundle id, so no notification, button, or click was seen, and none was answered in a run macOS started after Bitwire quit
- [ ] In the desktop app: the folder picker, **Open** and **Reveal** on a file that exists, theme changes reaching the other window, the standalone add window (size, place, focus, above other windows) while the main window is hidden, links and text dropped on the main window, and links and files dropped on the Dock icon, which also needs the Info.plist types of a built app, the settings window opening on a section from the palette, and the older-than-your-data screen with a real newer database
- [ ] **Reveal** for the data folder in the settings window: the file manager showing it on each OS, and the message when it cannot
- [ ] The Filter popover's date inputs in the app's webviews (WKWebView, WebView2, WebKitGTK): rendered in the browser preview only. QA ticked a status in the popover in the Linux app, but no run touched a date input in any of the three webviews. WebKitGTK may draw a date input as plain text; the parse and its messages cover typed text
- [ ] Installing an update on Windows and Linux; it was run on macOS with a throwaway key
- [ ] The signed packages and feed steps of the release workflow
- [ ] NFR-P7 (10,000 jobs scrolling while 100 report progress, p99 frame <= 16.7 ms) on an otherwise idle machine at the preview's default window size: the `many-jobs` scenario and `bitwirePreview.measureScroll` are the method and `apps/ui/README.md` "Measuring the job list" is where to record it; the runs so far were on a busy machine and missed it
- [ ] No-replace finalize on Linux and Windows: only CI ran it, on the runners' temp folders; NFS, CIFS, FUSE, and vfat on Linux, and FAT and SMB on Windows, were not tried
- [ ] Overwrite and name clashes on Windows: a read-only file (`FILE_ATTRIBUTE_READONLY`) at the target going to the Recycle Bin, a file another program holds open without `FILE_SHARE_DELETE` refusing the Recycle Bin with a typed storage error and the part kept, a folder at the target refused, and NTFS's case-insensitive names numbered around; on macOS a read-only folder, a locked (`uchg`) file, a folder, and a link at the target were run on APFS, and elsewhere only the fake storage
- [ ] Name folding on Linux volumes that ignore case (ext4 with `casefold`, vfat, CIFS) and on Windows: the case probe and the normalization rule were run on macOS APFS only
- [ ] A `link` + `unlink` finalize interrupted between the two on Windows: the name counts as taken there, since the standard library has no file index to tell it is the part's own; Windows finalizes with `MoveFileExW`, so only a forced link mover reaches it
- [ ] Finalize by claim on network and FUSE mounts, and the `link` errors that select it on Linux and Windows volumes without hard links; it was run on exFAT (in CI and by hand) and FAT (by hand) disk images on macOS, and elsewhere only forced
- [ ] The tray's **Speed limit** submenu and its **Custom…** window in the running desktop app on every OS: the menu's entries, checks, and actions are tested on the shell's types and its handler on Tauri's mock runtime against a real engine, and the window's page was rendered in the browser preview; QA read the real tray menu on one Linux guest (arm64), with its Speed limit entries, but no run clicked an entry, saw a check, saw the check move, or opened the Custom… window; on macOS the debug app started and ran, but its menu bar item could not be opened because screen control was not approved; so the native menu (a check that follows a click, the refresh while the menu is open) and the real window (size, place, focus, in front) were not seen on any system
- [ ] The fs adapter's Windows link cases (junctions, file symlinks) have not run on Windows; QA verifies them on the Windows VM.
- [ ] The fs adapter's Windows link count of a reopened part (`nNumberOfLinks` from `GetFileInformationByHandle`, A-70): written for Windows and never run there; QA verifies a hard-linked part is refused on the Windows VM
- [ ] The `libtorrent` feature's C++ on Windows and Linux: libtorrent and the bridge were compiled, linked, and tested on macOS (arm64, Apple clang) only; the MSVC flags, the Windows definitions and system libraries, and a GCC or Clang build on Linux were written from libtorrent's CMake build and never compiled
- [ ] The libtorrent session against other clients: transfers were tested only between two of its own sessions on 127.0.0.1; no Transmission or qBittorrent peer was run, as neither is installed where it was built
- [ ] The libtorrent session in a real swarm: no public torrent, DHT, LSD, or peer behind NAT was used; every test joins a swarm of local sessions with discovery off
- [ ] The sleep-counting clocks behind the history's trusted time (FEATURES F-3.4) on Linux and Windows: `CLOCK_BOOTTIME` and `QueryInterruptTime` in `bw-runtime` were type-checked and linted (`clippy -p bw-runtime --lib --target x86_64-unknown-linux-gnu` and `--target x86_64-pc-windows-msvc`) on macOS and never run; no run on either system read them or checked that they keep counting while the machine sleeps. On macOS `mach_continuous_time` is read by the runtime tests, which do not put the machine to sleep
- [ ] `integrate browser` on every system: its rules are tested over fakes of the manifest files and the registry on every system, and the macOS and Linux manifest files were written, read, and repaired in a temporary home by the CLI's tests; no run wrote a `HKCU\…\NativeMessagingHosts` value or a manifest under the data folder on Windows, and no Linux session ran the command; the Windows lines were only type-checked and linted (`clippy --target x86_64-pc-windows-msvc`)
- [ ] The login item (ARCHITECTURE §10.1) on every system: its rules are tested over fakes of the autostart folder, the registry (including one that fails), and the macOS service, and the autostart files were written, read, and removed in a temporary folder on macOS; no real item was written or registered, and no system settings were changed. Linux: the shell's Linux lines were not compiled here, no session started Bitwire from `~/.config/autostart/bitwire.desktop`, no start rewrote a moved AppImage's entry, and no AppImage's `$APPIMAGE` or package mark was read. Windows (also on #285's list): `bw-integrate` was only type-checked and linted for Windows (`clippy --target x86_64-pc-windows-msvc -p bw-integrate`) and the shell's Windows lines not at all; no `Run` value was written, read, or started at login; Task Manager's `StartupApproved` mark (an odd first byte means off) is read as third-party descriptions give it, not from Microsoft's documentation, and neither reading it nor clearing it, nor a policy refusing the clear, was seen; and neither the NSIS hook nor the MSI's deferred `reg.exe delete` was built or run. macOS: the launch agent's binding is not built yet, so the app answers `unavailable`; its registration, the "Allow in the Background" listing and its wording, a login start with `--hidden`, and the status after a change in System Settings wait for a macOS guest

## Needs the maintainer

- [ ] Whether a macOS package may ship libtorrent's `aux_/route.h` (APSL-2.0 and 4-clause BSD), which the `libtorrent` feature compiles on Apple targets with no documented way around it ([RELEASING](RELEASING.md#third-party-notices), ADR-0007 "Notices"); before any macOS package ships the feature
- [ ] Signing: an Apple Developer ID, the secrets in [RELEASING](RELEASING.md), and a Windows signing route (phase 5, before the beta)
- [ ] The real update signing key: three steps in [RELEASING](RELEASING.md#signing)
