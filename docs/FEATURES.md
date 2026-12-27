# Bitwire — Features

| Field   | Value       |
| ------- | ----------- |
| Status  | Final draft |
| Version | 1.0         |
| Updated | 2026-12-09  |

The complete catalog of user-facing capabilities. Each feature lists its
requirement IDs from [SPEC.md](SPEC.md), its release tier, and acceptance
criteria that a test can check.

**Tiers:** `MVP` = v0.1 · `v0.2`–`v0.4` = pre-1.0 milestones · `v1` = v1.0 ·
`Later` = after 1.0. A feature ships whole in its tier; milestone contents
are in [ROADMAP.md](ROADMAP.md). SPEC tier **M** corresponds to `MVP`, **1** to
`v0.2`–`v1`, **L** to `Later`.

---

## Feature index

| ID     | Feature                     | Requirements     | Tier  |
| ------ | --------------------------- | ---------------- | ----- |
| F-1.1  | Add from URL                | FR-A1            | MVP   |
| F-1.2  | Clipboard monitor           | FR-A1            | MVP   |
| F-1.3  | Drag and drop               | FR-A1            | MVP   |
| F-1.4  | Browser capture             | FR-A2, FR-A3     | MVP   |
| F-1.5  | Batch and pattern add       | FR-A4            | v0.2  |
| F-1.6  | Link resolvers              | FR-A5            | v0.2  |
| F-1.7  | Feeds and watch folders     | FR-A6            | Later |
| F-2.1  | Segmented HTTP(S)           | FR-T1, FR-T3, FR-T5 | MVP |
| F-2.2  | Resume                      | FR-T2            | MVP   |
| F-2.3  | Retries and backoff         | FR-T5, NFR-R3    | MVP   |
| F-2.4  | Bandwidth limits            | FR-T4            | MVP   |
| F-2.5  | Proxies                     | FR-T11           | MVP   |
| F-2.6  | Custom request options      | FR-T12           | MVP   |
| F-2.7  | HTTP/3                      | FR-T6            | v0.4  |
| F-2.8  | Mirrors and multi-source    | FR-T8            | v0.2  |
| F-2.9  | FTP / FTPS / SFTP           | FR-T7            | v0.3  |
| F-2.10 | BitTorrent                  | FR-T9            | v0.3  |
| F-2.11 | HLS / DASH                  | FR-T10           | v0.3  |
| F-2.12 | Network awareness           | FR-T13           | v1    |
| F-2.13 | TLS client certificates     | FR-T14           | v1    |
| F-3.1  | Queues                      | FR-O2            | MVP   |
| F-3.2  | Job controls                | FR-O1            | MVP   |
| F-3.3  | Categories                  | FR-O3            | MVP   |
| F-3.4  | History and search          | FR-O6            | MVP   |
| F-3.5  | Scheduler                   | FR-O4            | v0.2  |
| F-3.6  | Rules engine                | FR-O5            | v0.2  |
| F-3.7  | Filename templates          | FR-O5            | v0.2  |
| F-3.8  | Completion actions          | FR-O7            | v1    |
| F-3.9  | Tags                        | FR-O8            | v1    |
| F-4.1  | Checksum verification       | FR-I1, FR-I2     | MVP   |
| F-4.2  | Naming and atomic finalize  | FR-I3, NFR-S5, NFR-S6 | MVP |
| F-4.3  | Signature verification      | FR-I6            | v1    |
| F-4.4  | Post-processing pipeline    | FR-I4, FR-I5     | v0.2  |
| F-5.1  | Desktop app                 | FR-U1            | MVP   |
| F-5.2  | CLI                         | FR-U2            | MVP   |
| F-5.3  | RPC API                     | FR-U3            | MVP   |
| F-5.4  | Remote engine and web UI    | FR-U4            | v0.4  |
| F-5.5  | aria2 RPC shim              | FR-U5            | v0.4  |
| F-5.6  | Mobile                      | FR-U6            | Later |
| F-6.1  | Adapter architecture        | FR-X1            | MVP   |
| F-6.2  | Plugins                     | FR-X2, FR-X4, FR-X5 | v0.2  |
| F-6.3  | Plugin registry             | FR-X3            | v0.3  |
| F-7.1  | Import/export               | FR-D2            | v1    |
| F-7.2  | Portable mode               | FR-D3            | v1    |
| F-7.3  | Privacy controls            | FR-D1            | MVP   |

---

## 1. Adding downloads

### F-1.1 Add from URL — `MVP` · FR-A1

Paste or type one or more URLs; Bitwire probes each and shows name, size, and
type before starting (or starts immediately with "quick add").

- Accepts every locator an installed adapter handles: `http(s)://` in the MVP;
  `ftp(s)://`, `sftp://`, `magnet:`, `.torrent`, `.metalink`, and playlists as
  their adapters ship.
- Multi-line paste or a `.txt` file (one URL per line) creates one job per
  line; invalid lines are listed, not dropped silently.
- A URL equal to an existing job's prompts: skip / add again / replace.
- **Accept:** 100 pasted URLs create 100 `Queued` jobs in < 1 s; a duplicate
  returns `duplicate` with the existing job id unless `on_duplicate` is set.

### F-1.2 Clipboard monitor — `MVP` · FR-A1

Optional. Detects copied URLs matching configured extensions
(`clipboard.extensions`) and offers to download them, as specified below.

- Off by default; never reads clipboard while disabled.
- Reads only when the system change count advances.
- Offer:

  | Window | Component | Text | Action |
  | --- | --- | --- | --- |
  | Focused | Toast | "Copied link: {filename} · {host}" | **Download** |
  | Hidden or unfocused | OS notification | Title "Download {filename}?", body "{host}" | **Download**; activating the notification does the same |

  **Download** opens the add dialog prefilled, or with *Skip the add
  dialog* on, adds it and shows the quick add toast. Several URLs copied at
  once give one offer: the toast "Copied {n} links", or the notification
  "Download {n} links?" over their hosts, each once, joined by ", ";
  **Download** opens the add dialog with a row each. A URL is not offered
  again within 10 minutes, nor when it matches an existing job.
- **What counts as a link.** The copied text, at most 64 KiB and 100 lines,
  where every non-empty line is an `http` or `https` link (the protocols
  the engine downloads) whose path ends in one of the extensions (the query
  and fragment are ignored). Anything else is ignored, so copying a
  sentence with a link in it offers nothing. Repeated lines count once.
- **What is never read.** Content the copying app marks as private is
  skipped before any read: the `org.nspasteboard.ConcealedType` and
  `org.nspasteboard.TransientType` types on macOS, KDE's
  `x-kde-passwordManagerHint` on Linux, and on Windows the
  `ExcludeClipboardContentFromMonitorProcessing` format or a
  `CanIncludeInClipboardHistory` of 0. Text longer than 64 KiB is not
  copied out of the system's clipboard; text that is not links goes no
  further than the desktop shell, which runs the monitor.
- **When it looks.** The monitor runs in the desktop shell, so it works
  however long the window has been hidden. It checks the change count every
  250 ms while the setting is on. What was on the clipboard when the setting
  turned on, or at launch, is not offered. A copy whose read fails, or that
  the person refuses, is not read again; the next copy is. On Windows a
  clipboard another program holds is tried again up to 5 times, 20 ms
  apart, before the read fails. On X11 and on Wayland's data-control, the
  copying app has 1 s to hand its text over before the read fails. A
  failure shows the toast "Bitwire can't read the clipboard: {reason}",
  once until a look works again. On Linux a clipboard connection that
  failed is opened again after 1 s, then after twice as long each time it
  fails again, up to 60 s; a look that works, or turning the setting off,
  starts that over. Turning the setting off forgets which links were
  offered.
- **Which switch.** The in-app toast shows whenever the monitor is on.
  *Clipboard link detected* in Settings → Notifications governs the OS
  notification only.
- **Which run.** The OS notification holds the copied links in the run
  that showed it, so on every system it leaves the system's list when
  Bitwire quits, and on Windows and macOS what an earlier run left of it
  leaves at the next start (§5 "Settings", Notifications).
- **Activating the notification** brings the main window forward and then
  does what **Download** does.
- **macOS:** before reading, check the pasteboard with
  `detectPatterns(for:)`, which Apple documents as answering without
  notifying the person, and read only when a URL is detected. The extension
  filter needs the text, and Apple documents that `detectValues(for:)`
  notifies the person as a read does, so only a read gives it. Apple
  documents `accessBehavior` (macOS 15.4) as asking the person on
  programmatic access to the general pasteboard unless they chose
  otherwise, so copying any web URL in another app can show macOS's paste
  alert; when the person denies, nothing is offered and that copy is not
  read again. When `accessBehavior` is
  *always deny*, the Settings switch shows a field message, warning: "macOS
  is blocking Bitwire from reading the clipboard. Allow it in System
  Settings → Privacy & Security."
- **Linux on X11:** the XFixes selection events stand for the change count.
- **Linux on Wayland:** use `ext-data-control-v1`, falling back to
  `wlr-data-control`; their `selection` events stand for the change count.
  Each copy's text is received with its event while the setting is on,
  since the protocol library hands an offer over only with the event, and
  waits in a pipe until the monitor reads it or the next copy replaces it.
  Where the compositor offers neither (GNOME), the monitor runs only while
  Bitwire is focused, never through XWayland, and the Settings switch shows
  a field message, info: "Your desktop only lets Bitwire see the clipboard
  while its window is focused." A copy made while Bitwire was not focused
  is offered once it is.
- When the shell can't ask the system what it allows, the Settings switch
  shows a field message, warning: "Bitwire can't tell whether it may read
  the clipboard: {reason}". The switch asks again each time the Settings
  window comes forward.
- **Accept:** copying `https://x/file.iso` with `.iso` in the watch list shows the toast within 500 ms; with the monitor off, no clipboard read occurs.

### F-1.3 Drag and drop — `MVP` · FR-A1

Drop links, URL-list text files, and any file type an installed adapter
accepts (`.torrent`, `.metalink` from v0.2/v0.3) onto the window, the macOS
menu-bar icon, or the Dock icon. Windows and Linux tray icons accept no drops.

- A drag that can be added dims the window with the label "Drop links to add
  them". A drop is a link, selected text, or a text file (`.txt`, `.text`,
  `.list`, `.urls`, and from v0.2 the import formats of F-1.5, up to 16 MiB) with one entry per line. The import formats and the 16 MiB are not built yet: until they are, only those four kinds are read, up to 1 MiB, and a file of another kind gets the toast below. The dialog opens with
  them, or adds them to the dialog that is open. A file of another kind gets
  a toast, "Bitwire can't add {name}. Drop links, or a text file of links.",
  until its adapter exists; the web view can't pass the engine a file's path.
- On the Dock icon, links and text files act the same, and any other file goes
  in as its path, which the engine accepts or refuses in the row's status. The
  drop opens the add dialog where F-5.1 says: a sheet while the main window is
  open, the standalone window otherwise.
- Opening a link, a text file of links, or a file an installed adapter accepts with Bitwire, from the file manager's **Open with** or a double-click where Bitwire is that type's app, acts as a drop on the Dock icon on every system, whether Bitwire is running or not, except that links and files passed to Bitwire when it starts always open the add dialog, even with **Skip the add dialog** on, since another program chose them; on macOS, one opened with Bitwire from Finder or another app arrives as a drop on the Dock icon and follows **Skip the add dialog** as a drop does. A file Bitwire can tell isn't on one of this computer's own drives (on Windows, a network share, a mapped network drive, or a drive whose kind can't be read; anywhere, a `file:` link that names another computer) isn't opened, and a toast says so, naming the file only when its name decodes cleanly and else as "A file passed to Bitwire" (P-159); on macOS and Linux, a share mounted as a folder opens like any other file. A links list file with no link in it (blank lines and `#` comments are no links) opens no add dialog, on a first or a second start or a drop, and an info toast says "{file name} has no links to add." A links list whose every link names a file that isn't on one of this computer's own drives opens no add dialog either, and an info toast says "None of the links in {file name} can be added: they name files that aren't on one of this computer's own drives." With some links left, the dialog opens with those, and the lines left out are only counted in the log; `#` comment lines (whose first character other than a space is `#`) and blank lines of a list are dropped, never shown as rows. A file whose name, or the name of a folder above it, isn't valid text (on a first or a second start, a drop, or a relative path given from a folder whose name isn't valid text) isn't opened, since any text of it would name another file; one info toast per start or drop counts them, naming none: "A file passed to Bitwire has characters Bitwire can't read in its name, or in a folder above it, so Bitwire didn't open it. Rename it, then open it again." or "{n} files passed to Bitwire have characters Bitwire can't read in their names, or in folders above them, so Bitwire didn't open them. Rename them, then open them again." (P-151). With nothing else to open, no add dialog opens. The add dialog opens where F-5.1 says, and an open window comes to the front. Bitwire is listed under **Open with** for those kinds, and is the default only for an adapter's own type (`.torrent`) when no other app claims it or the person chooses it; it is never made the default for `.txt`. This is not built yet on Linux and Windows (#430): until it is, Bitwire isn't listed under **Open with** there, and only a program or a command that starts Bitwire with a link or file opens the add dialog.
- **Accept:** dropping a link and a 10-line `.txt` opens the add dialog with 11 entries.

### F-1.4 Browser capture — `MVP` · FR-A2, FR-A3

Extension for Chrome, Edge, Brave, Opera, Vivaldi (Chromium MV3) and Firefox
(MV3). Mechanics are in [ARCHITECTURE §10.3](ARCHITECTURE.md#103-browser-extension).

The extension is not built yet (see [TODO](TODO.md)): until it is, Bitwire captures nothing from browsers, and every download stays in the browser.

| Behavior                 | Detail                                                                  |
| ------------------------ | ----------------------------------------------------------------------- |
| Auto-capture             | Takes over downloads above a size threshold (default 1 MiB) or matching types |
| Bypass                   | Hold `Alt`/`Option` while clicking to let the browser download; needs the optional site access permission (a content script detects the key). Without it, turn off **Capture downloads** in the popup |
| Context menu             | "Download with Bitwire", "Download all links", "Download selected links" |
| Context preservation     | Cookies, referrer, user agent, and observable request headers passed to the engine |
| HTTP authentication      | Credentials typed into the browser's dialog are not visible to extensions; the job fails with `auth_required` and the client prompts once |
| Not captured             | `POST` downloads, `blob:`/`data:` URLs; these stay in the browser       |
| Private windows          | Captured only if the user enables the extension there, always as a private download (F-7.3), which the person can't change for that download; but not yet: until private downloads are built, the extension leaves every private-window download to the browser, and its popup there says "Bitwire doesn't take downloads from private windows yet, so they stay in the browser." |
| Site rules               | Per-site Never/Always capture, stored in the engine (`capture.site_rules`) and shared by every browser |
| Fallback                 | If engine unreachable, browser downloads normally and a badge warns     |

- **Accept:** on Chrome, Edge, and Firefox, a plain link, a redirected link,
  a `Content-Disposition` download, and a download behind a cookie login
  (test server) each complete via Bitwire with the correct filename; with the
  engine stopped, the browser completes them itself.

#### Extension UI

Built with the desktop app's component layer (ADR-0012) and tokens; follows
the browser's color scheme.

**Toolbar icon:**

| State | Icon | Badge | Tooltip |
| --- | --- | --- | --- |
| Connected, idle | Normal | None | "Bitwire" |
| Captured downloads active | Normal | Count, accent | "Bitwire · {n} downloading" |
| Capture off | Grey | None | "Bitwire · capture off" |
| Site set to Never | Grey | None | "Bitwire · off for {site}" |
| Engine unreachable | Normal | "!" amber | "Bitwire isn't running. Downloads go to the browser." |
| App or native host missing | Normal | "!" red | "Bitwire app not found." |
| Relay version incompatible | Normal | "!" red | "Update Bitwire to use this extension." |

**Popup**, 360 px wide, at most 560 px tall, top to bottom:

1. Header: logo, status dot and text (Connected, Not running, Not
   installed, Update needed), gear button opening Options.
2. Inline alert, only when applicable:

   | Situation | Severity | Text | Action |
   | --- | --- | --- | --- |
   | Engine unreachable | Warning | "Bitwire isn't running. Downloads go to the browser until it starts." | **Start Bitwire** |
   | App or native host missing | Error | "The Bitwire app isn't installed or needs repair." | **Get Bitwire** (website) |
   | Relay version incompatible | Error | "This extension needs a newer Bitwire app." | **Update Bitwire** |
   | Private window without extension access | Info | "Bitwire isn't enabled in private windows." | **How to enable** (Options) |

3. **Capture downloads** switch, on by default, stored in extension storage.
4. **This site**: the site's registrable domain and a segmented control
   **Default** / **Always** / **Never**, written to `capture.site_rules`.
5. **Recent**: up to 5 captured jobs (`capture.listRecent`) with name,
   progress bar, percentage or state; selecting one opens the app with the
   job selected. Empty: "Downloads you start in this browser appear here."
6. Footer: **Open Bitwire**.

**Context menu:**

| Context | Item | Result |
| --- | --- | --- |
| Link | **Download with Bitwire** | Adds the job via `job.add`, following the captured-downloads dialog setting |
| Page | **Download all links** | Opens the app's add dialog with a row per unique `http(s)` link; links whose extension maps to a category are checked, the rest unchecked |
| Selection | **Download selected links** | Same, limited to links in the selection |

**Capture flow:** the browser's item is cancelled and erased; the app
follows *Show the add dialog for captured downloads* and otherwise posts
the "Added {name}" OS notification; the badge count increments. If
`job.add` fails, the extension restarts the download in the browser, sets
the amber badge, and shows a browser notification: "Bitwire couldn't take
this download. It's downloading in the browser instead."

**Welcome tab**, opened on install; one page, four steps, each marked done
or skipped:

1. **Connect**: "Looking for the Bitwire app…", then "Connected to Bitwire
   {version}", or **Get Bitwire** and **Check again**.
2. **Site access**: "Bitwire needs access to sites to send your sign-in
   cookies with downloads and to let you hold Alt to skip it." **Allow
   access** requests optional host permissions; **Skip** lists the cost:
   downloads behind a sign-in fail and Alt-click bypass is unavailable.
3. **Request headers** (optional): **Allow** requests `webRequest`.
4. **Private windows**: how to enable it, which extensions cannot request;
   a button opens the browser's page for the extension where permitted.

**Done** closes the tab.

**Options page** (full tab):

| Section | Contents |
| --- | --- |
| Connection | Status; app, engine, and relay protocol versions; **Check again** |
| Capture | **Capture downloads** switch; minimum size and add-dialog behavior read-only (`capture.getSettings`) with **Change in Bitwire** (opens Settings → Browser integration) |
| Site rules | Editable list of site and Always or Never; **Add**, **Remove** (`capture.setSiteRule`) |
| Permissions | Site access and request headers, each with status and **Allow** or **Remove** |
| Private windows | Whether allowed, with the welcome step's instructions |
| About | Version, links |

Opening the app (**Start Bitwire**, **Open Bitwire**, a recent job, the add
dialog for links) goes through the native host's `open` message, never a
`bitwire://` navigation, which would prompt in the browser each time.

- **Accept:** with the engine stopped, the icon shows the amber badge
  within 5 s and a captured link completes in the browser; setting **Never**
  for a site in the popup appears in desktop Settings → Browser integration
  within 1 s; **Download all links** on a page with 3 `.zip` links and 20
  page links opens the add dialog with 23 rows, 3 checked.

### F-1.5 Batch and pattern add — `v0.2` · FR-A4

- **Patterns.** A link holding unencoded `[` `]` (outside an IPv6 host) or `{` `}` is a pattern, wherever links are typed, pasted, or dropped, and in `bitwire add`: `[1-10]`, `[001-250]` (the first number's width kept), `[0-100:5]` (a step), `[10-1]` (down), `[a-z]` (letters), `{a,b,c}` (a list); several combine, the rightmost changing fastest. The add dialog shows a pattern as one row, "{pattern} · {n} links", whose disclosure lists its links; a wrong pattern says "Enter a range such as [1-10] or [001-250:5]." or "Each item between { and } needs some text.", and one making more than 100,000 links says "This pattern makes {n} links; Bitwire adds at most 100,000 at once. Narrow the range."; neither can be checked. A literal bracket is written encoded (`%5B`).
- **Import.** The add dialog's **Import file…**, the palette's **Import links…**, macOS **File → Import Links…** (`⇧⌘O`), a drop, or `bitwire add -i <file>` reads, by content and up to 16 MiB: text (a link or pattern per line; blank and `#` lines skipped), CSV (comma, semicolon, or tab; an optional header naming `url`, `filename`, `dir`, `checksum` in any order, else that order; other columns ignored and named; a relative `dir` inside the dialog's folder, an absolute one the row's own), Metalink 4 (one download per `<file>`, its URLs as sources and its hashes as checksum; Metalink 3 is refused), and aria2 input files (one download per line, tab-separated links as sources; `out`, `dir`, `checksum`, `header`, `referer`, `user-agent` applied, others named as ignored). The rows open in the add dialog's list, "Add {n} downloads from {file}", each editable before **Download**; a line that can't be added shows unchecked as "Line {n}: {reason}" and the rest still add. Rows are probed as they come into view, 8 at a time, and the dialog holds at most 100,000.
- Patterns and import are not built yet: until they are, every line is one link, the add dialog has no **Import file…**, the palette no **Import links…**, the File menu no **Import Links…**, and `bitwire add` has no `-i`.
- **Batch.** The jobs one `job.add` call adds are one batch: a pasted list,
  an import, and a pattern's expansion are each one call while they fit in
  one, and several calls, so several batches, when they don't. A `batch`-scope
  post-processing step (PLUGINS §5.3) runs once for the jobs of a batch
  whose pipeline holds it, with the options the call carries for it once
  (`options.stepOptions`), never per job. The add dialog makes one call per
  way of treating a duplicate, so a Download whose rows skip, replace, and
  add again existing downloads makes three batches while each treatment's
  rows fit in one call. One call takes at most 10,000 inputs and 16 MiB
  (ARCHITECTURE §9.2), so a treatment over that makes several batches: the
  dialog sends its rows in order, at most 10,000 and 12 MiB of them a call,
  and a batch step then runs once for each of those batches, each with the
  same options. The step's section says so before Download (PLUGINS §7.5
  "Sections").
- **Accept:** a 1,000-entry CSV imports with per-row filename and checksum applied; `f[01-03].bin` expands to exactly three jobs.

### F-1.6 Link resolvers — `v0.2` · FR-A5

Page URLs are passed to resolver adapters (built-in or plugins) that return one
or more resources, e.g. a release page → its assets, a file host page → direct link.

- User chooses which resolved resources to keep in a selection dialog, which
  also lists the post-processing steps the resolver suggests and asks each
  one's `stepOptions` fields, as the add dialog cannot show them (PLUGINS
  §5.2 "Suggested steps").
- Resolvers also receive local files (e.g. `.nzb`) and magnet links, and URLs
  whose probed content type they declare; resources keep their relative
  folder layout; expiring links are refreshed by re-resolving
  ([PLUGINS §5.2](PLUGINS.md#52-resolution-and-sources)).
- A resolver may ask the user for input (a quality choice, a password); the
  job pauses with reason `input_required` until answered.
- **Accept:** a test resolver plugin returning 3 resources produces one job with 3 resources; a resource with `relative-path` `a/b.jpg` lands in `a/`; a resource past `expires-at` is re-resolved before it is opened; a `needs-input` answer resumes the job and reaches the resolver in `answers`.

### F-1.7 Feeds and watch folders — `Later` · FR-A6

RSS/Atom feeds with include/exclude filters; watch folder picks up `.torrent`,
`.metalink`, `.txt` files. Until this lands in core, the first-party
`bitwire.feeds` plugin (a scheduled task, v0.2) covers RSS/Atom.

- **Accept:** a new feed item matching a filter becomes a job within one poll interval; a non-matching item does not.

---

## 2. Transfer

### F-2.1 Segmented HTTP(S) — `MVP` · FR-T1, FR-T3, FR-T5

- HTTP/1.1 and HTTP/2 (multiplexed ranges on one connection when the server prefers it).
- Default up to 8 connections per job, 16 per host, 64 global; all configurable.
  The per-host and global limits count every request the engine sends
  through a protocol adapter for a job or for `job.probe`: probes, range
  requests and their retries, and sidecar checksum lookups
  ([ARCHITECTURE §7.2](ARCHITECTURE.md#72-segmentation)). A request counts
  against the host of the link it was sent for, redirects included.
  BitTorrent's tracker announces and peers, and plugins' own requests, have
  bounds of their own and do not count.
  `job.probe` waits for a connection at most 5 seconds on the engine's
  clock, and not at all while the host is quiet after a `Retry-After`; then
  it sends nothing and answers that the connections are in use, or that
  the host is quiet.
  A job that wants a connection on a host and holds none there, with or
  without a speed limit, gets the next one to come free: until it does, no
  other job takes more there, so it waits at most until a range of another
  job on the host ends.
  A limit changed while the engine runs applies at once: a raised one lets
  waiting requests through, and a lowered one holds back every request not
  yet sent, one that already has its place under the other limit
  included, while requests already open go on until they end.
- Dynamic re-segmentation and slow-connection replacement ([ARCHITECTURE §7.2](ARCHITECTURE.md#72-segmentation)).
- Adaptive connection count with per-host learning.
- **Accept:** NFR-P1 on the benchmark harness; a server limiting 1 MB/s per
  connection yields ≥ 0.9 × N MB/s with N connections (N ≤ 8); the per-host
  cap is never exceeded in the server's connection log.

### F-2.2 Resume — `MVP` · FR-T2

- Resumes across pause, app restart, crash, sleep/wake, network change.
- Validator check (ETag/Last-Modified/size); configurable behavior on remote change.
- **Expired links**: when a resumed URL returns 403/410 the job fails with
  `link_expired`. The user pastes a fresh URL, or re-clicks the link in the
  browser (a captured URL with the same host and path is offered as the
  refresh); progress is kept if size and validator match.
- **Accept:** a changed ETag restarts the resource; refreshing an expired link
  re-fetches zero completed blocks.

### F-2.3 Retries and backoff — `MVP` · FR-T5, NFR-R3

- Exponential backoff with full jitter, base 1 s, cap 5 min. A download tries a failing source again up to `retry.max_attempts` times after its first try (default 10, a range of 0 to 50), so 0 tries it once; a try may use several connections at once (F-2.1), and those failing together are one failed try.
- Honors `Retry-After`. A request already under way goes on, but no connection sends a new one while the job or its host is quiet: one asking for a file piece by piece (F-4.1) ends before its next piece instead, and the rest of its range waits in line, holding no connection, until the period is over; the job's own period lasts at least the 250 ms retry gap (NFR-R3), even after `Retry-After: 0`. 429/503 reduce the host's connection budget. A job held back by a host's quiet period before its probe shows as `Waiting` with `retryAt` set to when the period ends ("Waiting · retry in 30 s"); a longer reply from another job moves that time.
- A quiet period lives as long as the engine runs: the engine keeps it in memory, and a restart starts with every host and job free to send, as it queues each interrupted job again with no `retryAt` (ARCHITECTURE §8.1). A host that still wants quiet says so again in reply to the next request.
- A `Retry-After` is honored up to `retry.max_after` (default 1 h, a range of 1 s to 24 h). A longer one is cut to that limit: the job and the host wait the limit, then the job tries again, and a new `Retry-After` starts a new wait that counts as an attempt.
- The retries above are automatic and come before a job fails. A job that has failed stays `Failed` until a person's action retries it: **Retry**, or another action that queues it again, such as **Update link…** or a sign-in begun from its alert (§5 "Plugins"); the engine never retries a failed job on its own.
- **Retry** on a failed job starts it at once, ignoring its host's quiet period for that attempt only; the period still holds back other jobs. A new `Retry-After` in reply to the retried attempt quiets the host as usual.
- A server that sends nothing for `connections.read_timeout` (default 30 s, a range of 5 s to 10 min), for a response or mid-body, fails that connection with a transient error, and its range is retried from the last byte received. A body that keeps sending, however slowly, never times out. A changed value applies from the next attempt.
- Network-down detection pauses retry counting until connectivity returns. The engine asks `NetEnvPort` whether the machine is online after a network failure; the OS adapter says offline when the system has no route to the internet over IPv4 or IPv6, checked without sending a packet. Only an answer that names a missing route (network unreachable, host unreachable, address not available) counts; any other error leaves the machine online, so a failure that is not about routing never waives a retry. Offline, the failure uses no attempt of the job or of a connection, and the job shows as `Waiting` with no retry time until the network is back. A failure while online counts as before, so a reachable network with an unreachable host still fails the job.
- **Accept:** NFR-R3 verification; a `Retry-After: 30` reply produces no request to that host for 30 s; a 60 s network outage consumes zero attempts.

### F-2.4 Bandwidth limits — `MVP` · FR-T4

- Global, per-queue, per-job limits for download (and upload for torrents).
- A limit is per second, 1 KB/s to 100 GB/s. A queue's limit holds for all
  its jobs together and the global one for all jobs; the tightest above a
  job wins, and what one job leaves unused goes to the others.
- Jobs under one limit share it evenly, whatever their connection count,
  and so do a job's connections.
- Live change from the status-bar speed control, tray menu, or `bitwire limit 5M`.
- A rate typed anywhere (the palette, the tray's **Custom…**, a preset) is a
  number, a decimal point allowed, with an optional unit: `k`, `m`, `g`
  (also `KB`, `MB`, `GB`, with or without `/s`, in any case; `KiB`, `MiB`,
  `GiB` are binary), and a bare number is MB/s. Units are decimal, so 1 KB/s
  is 1,000 bytes per second. `off` or `unlimited` is no limit. The result
  rounds to a whole byte. A rate is shown in the largest of GB/s, MB/s, KB/s
  that holds it, to one decimal, none shown for a whole number: "5 MB/s",
  "1.5 MB/s"; no limit reads "Unlimited".
- **Accept:** with a 10 MB/s global cap, measured rate over 30 s is within ±3%; a changed limit takes effect within 1 s.

### F-2.5 Proxies — `MVP` · FR-T11

Proxies are decided as this section says, but built only in part (see [TODO](TODO.md)): for now a manual HTTP, HTTPS, or SOCKS5 proxy works when set in Settings → Proxies or with `bitwire config set` (`proxy.mode manual`, `proxy.manual.host`, `proxy.manual.port`), with the bypass list (`proxy.bypass`), without a sign-in; the update check doesn't use the proxy yet and connects directly; the proxy sign-in in Settings, **Test proxy**, and the system proxy are not built yet, so with `proxy.mode` left at its default every connection goes direct.

- System proxy by default, including PAC/WPAD through the OS resolver
  (WinHTTP, CFNetwork, the XDG desktop portal; `*_PROXY` environment
  variables where no portal exists). Bitwire embeds no script engine.
- Manual HTTP/HTTPS/SOCKS5 with remote DNS; Basic and Digest proxy authentication.
- Per-host bypass list (per-profile proxy arrives with rules, F-3.6).
- A manual proxy is never skipped: while it lacks a host or a port, whichever setting turned it on, every download that would use it fails as "proxy not set" and Bitwire doesn't connect directly in its place; this machine and hosts on the bypass list still connect directly.
- `localhost` and the names under it are this machine: they always go direct, and are never looked up. A link or redirect to an unspecified address (`0.0.0.0`, `::`), which names no host, is refused: at the add as a link Bitwire can't download, and after a redirect as a failed download.
- A changed proxy setting applies from each download's next request; a request already sent, with its redirects and sign-in answers, finishes under the setting it started with.
- Credentials in OS keychain.
- **Accept:** downloads complete through HTTP CONNECT, SOCKS5, and a PAC-selected proxy; with SOCKS5 remote DNS the client host issues no DNS query for the target.

### F-2.6 Custom request options — `MVP` · FR-T12

Per job: headers, cookies, user agent, referrer, HTTP auth (Basic, Digest,
Bearer), TLS insecure opt-out (explicit, per host).

- **Sign-in.** A job's credentials are a user name and password, or a
  bearer token, sealed with its other request options
  ([ARCHITECTURE §5](ARCHITECTURE.md#5-domain-model)). They are sent only
  once the server answers `401` with a challenge, never before, and only
  to the origin of the job's own link: never after a redirect to another
  origin, which an `https` page sending the job to `http` always is. A
  password answers the strongest scheme offered: Digest (RFC 7616,
  `qop=auth` or a server without `qop`, SHA-256 before MD5, `-sess`
  forms with `qop` only, their key made once from the first answer's
  `cnonce`), else Basic; a token answers only Bearer. A Digest challenge
  whose realm, nonce, or opaque holds more than 1 KiB is not answered. A
  source remembers how its origin asked until its attempt ends, so its
  later requests answer at once, a Digest nonce counting its uses (`nc`),
  and an answer the server calls stale is given once more with the new
  nonce.
- **Unencrypted links.** Credentials for an `http` link are refused
  unless `allowUnencrypted` says the person accepts that anyone on the
  way can read them (Basic and Bearer send them as they are; Digest
  hashes the password, but only weakly with MD5, and over `http` it gives
  no protection against an active attacker, who can offer Basic in its
  place, read the answer, or change the file, since `qop=auth` covers no
  byte of it). A link that holds its
  own user name and password (`https://user:pass@host/`) gives them as
  credentials, which may go over `http` only when the link itself is
  `http`; they leave the link the job stores and reports. A
  `job.refreshSource` link that holds them is refused, and while a job
  has credentials, so is one on another origin. A job added before
  this keeps its link's login only until the engine next opens or tries
  it, which moves the login into its credentials and then clears the old
  copy from the engine's files and its pre-upgrade backups (ARCHITECTURE
  §7.3).
- **Upgrades.** Credentials of an `http` link also go where a redirect
  only upgrades it: `https` on the same host, both on their scheme's
  default port (`http://host/` to `https://host/`). No other origin gets
  them, nor a port that is not the scheme's default.
- **Failure.** A `401` the job has no credentials for, or none of a
  scheme offered, fails it with `auth_required` and `detail:
  sign_in_needed`; one its credentials may not go to (another origin than
  their link's, or `http` without `allowUnencrypted`), with
  `sign_in_not_sent`, so a client never asks for a password that could
  not be sent either; one that refuses the credentials sent, with
  `sign_in_rejected`. Each carries `challenge { origin, schemes, realm?
  }`: the origin that asked, the schemes offered that Bitwire answers,
  and the server's realm, its own text cleaned by the rule for invisible
  characters (ARCHITECTURE §12.3), cut to 128 characters, cleaned again so
  the cut parts no joiner from what it joins, and trimmed; shown and never
  acted on. A `407` comes
  from a proxy, which the job's credentials never go to:
  `proxy_sign_in_needed`, for the proxy settings (F-2.5). After
  `job.update` gives new credentials, `job.retry` resumes from the part.
- Cookies, headers, and every other secret (a sign-in, a plugin's
  answers) go only to the site (scheme, host, and port) they were given
  for, whatever link the job has later. **Update link…** with a link on
  another site, while the job has any saved secret, is refused and
  changes nothing. For `invalid_input` with `data.field` `cookies` or
  `headers`, the sheet's field says "Saved cookies and headers only go
  to the site they were given for. Remove them with Edit… to use a link
  on another site."; for `credentials` or `answers` it says "Saved
  sign-in details only go to the site they were given for." The user
  agent and the referrer's origin move with the link (ARCHITECTURE §9.2).
- **Accept:** each option is observable in the test server's request log; credentials are absent in plain text from the database and logs, which hold them only sealed under a key that only the OS keychain holds; one key opens every job's secrets, and the keychain gives no access control per credential (NFR-S2).

### F-2.7 HTTP/3 — `v0.4` · FR-T6

Used when `Alt-Svc` or an HTTPS DNS record advertises `h3`; falls back to
HTTP/2 on QUIC failure. Can be disabled globally.

- **Accept:** an `h3`-advertising server is fetched over QUIC; with UDP blocked the download continues over HTTP/2 within 3 s.

### F-2.8 Mirrors and multi-source — `v0.2` · FR-T8

- Sources from Metalink files, Metalink/HTTP `Link: rel=duplicate` headers (RFC 6249), user-added mirrors, or resolver plugins.
- Segments are assigned across sources by measured speed; failing sources are demoted.
- All sources must agree on size; digests are verified per chunk where available.
- The person adds a mirror with **Add mirror…** on the Sources tab, the add dialog's **Mirrors** field (Advanced, one link per line), or `--mirror`; one the engine finds serving another size is refused: "{host} serves a file of {size}, not {size}, so it isn't a copy of this file."
- A source that sends a piece failing its digest is Unhealthy · Sent damaged data until the download is resumed, and the piece comes from another; one failing 3 times in a row is Unhealthy · Too many errors and is tried again after 5 minutes; one whose size differs from the download's is Not used · Serves a different file, and one whose own file changes between requests is Not used · This source's file changed. Without per-piece digests a final checksum failure is handled as for one source, and the Sources tab says "Bitwire couldn't tell which source sent damaged data."
- Cookies, sign-ins, and headers given for a host go only to that host; a mirror elsewhere that asks for a sign-in is Not used · Needs a sign-in. A plain HTTP mirror is used only when a checksum or per-piece digests can check it.
- **Use mirrors the server suggests** (Settings → Connections, `mirrors.from_server`, on) decides whether a server's `Link: rel=duplicate` and Metalink/HTTP headers add sources; Metalink files and the person's own mirrors are always used.
- Adding a mirror, the source statuses above, and the setting are not built yet: until they are, the Sources tab has no **Add mirror…** or **Disable**, the add dialog has no **Mirrors** field, Settings → Connections has no **Use mirrors the server suggests**, and `bitwire add` has no `--mirror`.
- **Accept:** 3 mirrors where one serves corrupted bytes: file completes correct, bad mirror is marked unhealthy.

### F-2.9 FTP / FTPS / SFTP — `v0.3` · FR-T7

Passive/active FTP, explicit/implicit FTPS, SFTP with password or key auth
(agent support) and `known_hosts` verification, `REST`-based resume,
segmented FTP where the server allows parallel sessions.

- `ftp://` tries explicit TLS first; a password is never sent unencrypted unless the person allows it for that host (**Allow for {host}…**, "Send your password to {host} unencrypted?" / "Anyone on the network between you and {host} could read it." / **Cancel** / **Send unencrypted**; Settings → Connections **Allow unencrypted FTP sign-in for**). Passive mode is the default (**FTP connection mode**).
- SFTP signs in with the SSH agent's keys (**Use the SSH agent**), then **SSH key files** (a passphrase asked in "Unlock {key file}"; Bitwire asks each time and never stores it, and the sheet says "Bitwire asks each time. Your SSH agent can keep it unlocked for you."), then a password through the sign-in sheet.
- A host key Bitwire hasn't seen waits with "Bitwire hasn't connected to {host} before. Check its key before trusting it." and **Check key…** ("Trust {host}?" showing `{algorithm} {fingerprint}`, **Don't trust** / **Trust {host}**); a changed one fails with "{host}'s key has changed since Bitwire last connected. Someone may be intercepting the connection, or the server was set up again." and **Review key…** (old and new fingerprints, **Keep old key** / **Replace key**). `~/.ssh/known_hosts` is read, never written; trusted keys are listed in Settings → Connections **Trusted SSH hosts**.
- A folder link lists its files in the selection dialog (F-1.6), not its subfolders; a server that can't resume starts a paused download over and says so.
- Active FTP through a proxy fails with "Active FTP can't go through a proxy. Choose Passive in Settings → Connections." and **Open Settings**; a server that can't list a folder says "{host} can't list this folder, so add its files' links one by one."
- This is not built yet: until it is, Bitwire downloads no `ftp://`, `ftps://`, or `sftp://` link, and Settings → Connections has no **FTP connection mode**, **Allow unencrypted FTP sign-in for**, **Use the SSH agent**, **SSH key files**, or **Trusted SSH hosts**.
- **Accept:** `ProtocolPort` contract suite passes against vsftpd, ProFTPD, and OpenSSH; an unknown SFTP host key fails with `host_key_unknown`.

### F-2.10 BitTorrent — `v0.3` · FR-T9

| Capability               | Detail                                                       |
| ------------------------ | ------------------------------------------------------------ |
| Formats                  | `.torrent` v1, v2, hybrid; magnet links                      |
| Discovery                | Trackers (HTTP, UDP), DHT, PEX, LSD                          |
| Transport                | TCP, uTP, encryption preferred (obfuscation, see below)      |
| File selection           | Pick files and per-file priority before/after start          |
| Seeding                  | Ratio and time limits (default ratio 1.0); pauses on metered networks |
| Sequential mode          | Optional, for preview                                        |
| Shared budget            | Uses the same queues and bandwidth hierarchy as HTTP         |
| Binding                  | Optional bind to a network interface (e.g. VPN) with kill switch |

Torrents are decided as this section says, but not yet: until the part store's contract is met (see [TODO](TODO.md)), Bitwire refuses a torrent or magnet link ("Torrents aren't available in this build yet.") and shows no torrent controls.

- No DHT, tracker, or peer traffic occurs unless a torrent job is active or seeding.
- No port mapping: Bitwire asks no router to forward a port (no UPnP, no
  NAT-PMP); a person who wants incoming connections through a router
  forwards the listen port there.

Details the table leaves open.

- **Encryption is obfuscation.** "Encryption preferred" is BitTorrent's
  message stream encryption (MSE/PE): it hides the protocol from simple
  traffic shaping, not what is sent from anyone on the path. It
  authenticates no peer, and the swarm library draws its keys from a
  generator that is not cryptographically secure (ADR-0007, "No
  OpenSSL"). The UI never calls a torrent's traffic private or secure.

- **Untrusted metadata.** A `.torrent` file, and the info dictionary peers
  send for a magnet link, is at most 10,000,000 bytes; a larger one, or a
  peer announcing one, is refused before it is read. Bencode is read
  strictly: nesting of at most 100, at most 3,000,000 values (libtorrent's
  own defaults), and no form with a second spelling (a leading zero, `-0`,
  a key twice in one dictionary).
  A torrent has at most 500,000 files, 64 folders above any file,
  3,000,000 path components and 32 MiB of path names over all its files
  (each file's path counted whole, though a v2 file tree names a folder
  once), and 2,097,152 pieces of a power-of-two size from 16 KiB to 512 MiB; a hybrid
  whose v1 and v2 file lists disagree, and a v2 piece layer that does not
  hash to its file's root, are refused. Each refusal names its reason, and
  the file it is about.
  A torrent's names (its own, its files' and folders', and a magnet
  link's `dn`) are cleaned as a server's file name is (NFR-S5, F-4.2).
  Other text from a torrent, a tracker, or a peer that a client may show
  goes through one rule (`bw_core::text`, ARCHITECTURE §12.3 "Invisible
  characters", the same as for text a plugin chose): every character of
  general category Cc, Cf, Zl, or Zp is left out (controls, bidi marks,
  embeddings, overrides, and isolates, zero-width characters, the byte
  order mark, tag characters, and line and paragraph separators), except
  where it joins: a zero-width non-joiner where RFC 5892 Appendix A.1
  allows it (after a virama, or between letters that join), a zero-width
  joiner after a virama or where it joins an emoji sequence (UAX #29 rule
  GB11), and the tag characters of an emoji flag tag sequence (UTS #51
  ED-14a on U+1F3F4, alone or followed by U+FE0F, its tags shaped as a
  subdivision id: two letters or three digits, then one to four letters
  or digits) are kept; the ends are trimmed, and text cut to a length
  ends in `…` within that length.
- **Where files go.** A torrent's files go in a folder named after it
  inside the job's folder; a single-file torrent is that one file. Each
  path component is cleaned as a server's file name is (NFR-S5); `/`, `\`,
  `<`, `>`, `:`, `"`, `|`, `?`, and `*` become `_` on every platform, so a
  layout is the same everywhere and never names an NTFS stream; `.`, `..`,
  and empty components are left out, and a path left with none is refused.
  Names are compared as a volume that ignores case and Unicode form would:
  a later file whose name an earlier file or folder has, or a folder whose
  name a file has, is numbered as **Rename** numbers (`name (1).ext`), and
  folders whose names differ only so are one folder. Padding files are
  never written, and neither are symlinks (BEP 47), which could lead out
  of the job's folder.
- **Magnet links.** A magnet link of at most 64 KiB names one torrent by
  one v1 hash (`urn:btih:`, hex or base32), one v2 hash (`urn:btmh:`), or
  both; two different hashes of one version are refused. `dn` is cleaned
  as a file name is; `tr` keeps `http`, `https`, and `udp` trackers and
  `ws` `http` and `https` URLs, each at most 2,048 bytes, without repeats,
  256 trackers and 64 web seeds at most; `x.pe` keeps at most 64 peers
  given as an IP address and port, since a host name would be looked up
  before the job runs, and the swarm is given only those on a public
  address at port 1024 or above, and off the blocked ports once the
  swarm's port filter is built (TODO), as a tracker's peers already are;
  `so` (BEP 53)
  selects files by index and range: only a link's first `so` is read, it
  keeps at most 256 indices and ranges, kept as ranges however many files
  they cover, and one that is not indices and ranges within 500,000 files
  selects nothing, so every file downloads.
- **One input per torrent.** A torrent job's input is its magnet link with
  only its hashes (`magnet:?xt=urn:btih:…&xt=urn:btmh:…`), whether it was
  added from a file or from a link, so one torrent added twice is a
  duplicate (F-1.1), and so is a link of either hash of a hybrid
  already added with both, or the other way round: both hashes are of one
  info dictionary, so two links that share one name one torrent. The
  trackers and peers it was given with are kept with the job. The job is
  named after the torrent, else the link's `dn`, else its hash in hex,
  and numbered like any job's name; its files go below that name. A duplicate is settled as F-1.1 settles any, with the treatments in **Added again** below. A hash the new input adds (a hybrid `.torrent` added after a v1 link of it) and the peers it names are never merged into the existing job. Its trackers and web seeds, and a waiting magnet link's metadata, are merged under **Skip**, but not yet: until that merge is built, **Skip** leaves the existing job as it is. A link that takes one hash from each of two
  torrents other jobs have is refused whatever the add does with
  duplicates, so no add skips for, or replaces, both.
- **Priorities.** Each file is **Skip**, **Low**, **Normal** (the default),
  or **High**; at least one file must download. A magnet link's `so`
  selects its files at Normal and skips the rest.
  A skipped file's bytes in a piece it shares with a downloading file are
  kept in the job's part store, not written into the skipped file, so the
  piece can be seeded; selecting the file later moves them into it.
- **Share ratio.** Uploaded bytes over downloaded bytes, or over the size
  of the selected files for a job that downloaded nothing (its files were
  already on disk). A job seeds until its ratio reaches the limit
  (`torrent.seed_ratio`, 1.0) or it has seeded for the time limit
  (`torrent.seed_time`, none), whichever comes first; time held on a
  metered network does not count. A ratio limit is at most 100; a job's
  own larger one is kept as 100.
- **A job's files.** Under **Skip**, a torrent job whose folder (or
  single file) or any selected file already has its place fails with
  `file_exists` before it fetches a byte. The part store stays as long as
  the job does, finished or not, since the pieces it completes are seeded
  from it; removing the job removes it.
- **Its folder and other downloads.** A torrent job's folder (or single file) and its part store belong to it as long as the job exists, finished or not, and while Undo can bring it back: another download's name is numbered around them, and a download whose folder lies inside a torrent's folder is refused at its Folder field, naming the torrent, since every name there may be the torrent's. Its conflict policy applies to its folder as to a file's name: **Rename** numbers the folder (`album (1)`), **Skip** skips the job, **Fail** fails it, and **Overwrite** writes into the existing folder, replacing only the files the torrent places and leaving everything else in it; a file or a link where the folder should be is refused under every policy. An existing folder is never refused at add: **Skip** and **Fail** act on it at the first start, after its files are checked (**Existing files**), and only when none of them is the torrent's; the add dialog says such a folder exists and will be checked. These apply to the folder only when it holds no file the torrent can prove is its own; one that does is the torrent's folder, and its other files are settled one by one (**Existing files** below).
- **Existing files.** When a torrent job first starts (a magnet link once its metadata arrives), before anything is fetched, each selected file already at its path at its exact size is checked against the torrent's pieces, while the job shows `Verifying`; one check runs at a time, and a job waiting for one says so, but not yet: until that check is built, the job's conflict policy applies to an existing folder at its first start without it. A file a verified piece covers is the torrent's own: it is kept with its verified pieces, and what fails in it is fetched again in place. Any other file at one of its paths is another's, and the job's conflict policy applies to it as to any file. So a torrent whose files are all on disk downloads nothing again, and no file the torrent cannot prove is its own is rewritten. The log says how much was found on disk.
- **Removing it with its data** trashes every file still its own and leaves alone a file another download replaced, as for any download (F-4.2); until seeding is built, a torrent job one of whose files was replaced leaves all of its files, and the confirmation says so.
- **Moving and renaming.** A torrent job's folder and name change as any
  job's do (F-3.2 **Edit**): saving pauses it, moves every file it placed,
  its parts, and its part store, keeps its verified pieces, and resumes
  it; its name is the first part of every file's path, so a rename renames
  a multi-file torrent's folder or a single-file torrent's file. Files
  already finished or seeding move too, and seeding goes on from the new
  place. This is not built yet: until it is, saving a new folder or name
  for a torrent job is refused, and the job stays where it is.
- **No peers.** A torrent job never fails for lack of peers and never uses
  an attempt for it, a magnet link waiting for its metadata included.
  After `torrent.stalled_after` (30 minutes by default, 1 minute to 24
  hours) with no data from any peer, it leaves its queue's running count
  and shows as `Waiting` for peers with no retry time, so the jobs behind
  it can start, but not yet: until that is built, a torrent with no peers
  stays `Downloading` and keeps its place in its queue. It keeps
  announcing, using the DHT, and holding its peers, but asks for no
  pieces. When a peer can send it a piece it lacks, it is queued again
  and starts in its place in the queue's order.
- **Trackers and web seeds.** The engine announces to trackers itself
  and hands the peers they return to the swarm; the swarm library makes
  no request of its own (ADR-0007): libtorrent is built with its own
  hashing and peer encryption and without OpenSSL, so it could not make
  an HTTPS request if it tried. Trackers have a stricter reach rule
  than HTTP jobs (below: public addresses only) and ignore
  `tls.insecure_hosts`, so their certificates are always checked; they
  will go through the proxy as HTTP jobs do once torrents use the proxy
  settings (F-2.10's **Proxies**). Web seeds are
  kept with the job but not used yet: they are to be fetched by the
  engine's HTTP adapter under the same rules, and no part of the engine
  fetches them until that is built. A tracker or web seed URL that holds a user
  name or password is left out, since no sign-in goes with it. A private
  torrent (BEP 27), whether read from a file or fetched from peers, gets
  peers from its trackers only, never from DHT, PEX, or LSD. The next
  announce follows the tracker's `interval`, held between 300 s
  (libtorrent's `min_announce_interval`) and 86,400 s, so a tracker can
  neither make the engine announce in a loop nor stop it announcing; its
  `min interval`, held the same way and counted from its last successful
  reply, is the soonest the engine announces to it of its own accord; a
  retry after a failure follows the backoff. Once both are held, an
  `interval` shorter than the `min interval` is raised to it; a UDP
  interval of 0 is held to 300 s like any other. At most 200 peers are
  asked for, over HTTP or UDP; a UDP reply longer than 200 IPv6 peers
  is refused, the same on every system. A UDP announce carries its
  tracker URL's path and query as URL data (BEP 41), so a passkey there
  reaches the tracker as it would over HTTP.
- **Metadata from peers.** The info dictionary peers send for a magnet
  link is hashed as sent and compared with every hash the link names
  before it is decoded; one that lacks a hash the link names (a v1-only
  dictionary for a hybrid link) is refused.
- **Announces.** HTTP(S) announces (BEP 3, BEP 23) add their parameters
  after the tracker's own query, so a passkey stays where the torrent put
  it, and ask for compact peers; certificates are always checked, whatever
  `tls.insecure_hosts` lists. A reply is read only up to 256 KiB within
  30 s, at most 3 redirects are followed, and a redirect from HTTPS to
  HTTP is refused, since it would send the info hash, the peer id, and any
  passkey in the clear. UDP announces (BEP 15) send a datagram again when
  15 s pass without an answer, and reuse a tracker's connection id for
  its 60 s across announces. Each announce, over HTTP or UDP, has one 30 s
  deadline (libtorrent's `tracker_completion_timeout`) that its name
  lookup, redirects, and resent datagrams count against, so a few dead
  trackers cannot hold the engine's announces for minutes. A tracker URL
  whose port is on the Fetch standard's blocked-port list is refused
  before its name is looked up ("Where a torrent may reach", below). At most 4 tracker name
  lookups run at once, so slow DNS for many trackers cannot take the
  threads file I/O runs on. A v2 torrent
  announces its v2 hash cut to 20 bytes, and a hybrid announces both
  hashes. A magnet link whose metadata has not arrived announces 16 KiB
  left, so trackers count it as downloading.
- **When the engine announces.** A torrent announces only while its job's
  session is joined: `started` as it joins, then again at the tracker's
  interval, never sooner than its minimum interval, and within the
  bounds above (5 minutes to an hour); `completed` once
  every selected file is complete; and `stopped` as the session leaves
  (pause, removal, failure, or the engine stopping), sent only to trackers
  that answered during the session and given at most 5 s on the engine's
  clock in all, so a dead tracker never holds a pause or a shutdown.
  Trackers follow their BEP 12 tiers in the order the torrent lists them
  (they are not shuffled, so announces are reproducible): the first tier's
  trackers are asked in turn, the next tier only once each failed, and a
  tracker that answers moves to the front of its tier. Each round
  announces every hash the torrent has. A tracker that fails waits 30 s
  before it is asked again, twice as long after each further failure in a
  row, up to 1 hour; a failure never fails the job, and a torrent whose
  trackers all fail keeps its swarm and its queue slot. One announce of a
  torrent is in flight at a time, at most 8 over the engine, each given at
  most 4 minutes. The port announced is the one the swarm listens on;
  while it listens on none nothing is announced (never port 0), looked at
  again every minute. Announces ask for 50 peers (`stopped` for none) and
  report the bytes sent and received since the session joined. The peer
  id is `-BW0000-` and 12 random characters, new each time the engine
  starts; the key is random for each torrent, the same across its
  announces in one run of the engine. Neither comes from the computer or
  the person. A client sees each tracker by its origin, its tier, and
  what it last said while the job runs: its peer, seeder, and leecher
  counts and warning, or its failure's kind and reason, cleaned as below.
- **Where a torrent may reach.** Trackers must be on the public internet:
  an address in a block the one table refuses ("Peer addresses", below:
  this computer, a private, shared (CGNAT), or link-local network, a
  documentation, benchmarking, reserved, or multicast block) is refused,
  checked on every name lookup, redirect, and connection, so a
  torrent cannot make the engine reach a router, a printer, or the
  engine's own RPC. LAN trackers (a home lab's, or one on a CGNAT or
  Tailscale address) are not supported. Peers named by a tracker or a
  magnet link's `x.pe` must be on a public address too, at port 1024 or
  above and off the blocked ports, so a tracker cannot aim the engine at
  the person's own network or a service's port; a tracker's own port is
  never one of the blocked ports either (ARCHITECTURE §12.3); peers on the local network are found by LSD
  instead. At most 200 are kept from one reply.
- **Logs.** A tracker's URL is logged as its origin alone, since a private
  tracker's path or query holds the user's passkey; peer addresses are
  never logged. A tracker's failure reason or warning is shown by the one
  rule for text from someone else ("Untrusted metadata", above), cut to
  200 characters, and an error about a tracker never holds its URL.
- **Peer identity.** Peers see which client and release they talk to, as
  with every BitTorrent client: the peer id starts `-BV` followed by the
  major, minor, and patch versions (one character each, `0`–`9` then
  `A`–`Z`) and `0` for a release or `Z` for any other build (from main, a
  branch, or a local checkout; `-BV010Z-` for 0.1.0-dev), and ends in 12
  random characters, drawn again for each connection. The client name in
  the extension handshake is `Bitwire` and the full version, as
  `Bitwire 0.1.0-dev`. Trackers see the same client and release, so
  trackers that admit only known clients admit Bitwire: a torrent's
  trackers see one peer id in every announce until the engine starts
  again, which draws a new one, and HTTP announces send
  `User-Agent: Bitwire/` and the full version (`Bitwire/0.1.0-dev`) and
  ask for compact replies (BEP 23). It does not hide the swarm library: the
  extension handshake lists libtorrent's own extensions (`lt_donthave`,
  `upload_only`, `ut_holepunch`), and every DHT message carries
  libtorrent's version field (`LT` and its release), which libtorrent
  sets with no setting to change it. UPnP and NAT-PMP are off: no port is
  opened on the user's router.

- **Listening.** While a torrent job is active the swarm listens for
  peers on one TCP and uTP port (`torrent.listen_port`, default 0: the
  system picks a free one each time the swarm starts, and trackers are
  told the port it got) on every interface, IPv4 and IPv6. Once Binding
  is built, a job bound to an interface listens and connects on that
  interface alone, and with its kill switch on sends nothing while the
  interface is down; until then the setting has no effect on torrents.
- **DHT.** The DHT starts empty with each swarm, so nothing of an earlier
  session's routing is kept, and bootstraps from
  `router.bittorrent.com:6881`, `dht.transmissionbt.com:6881`,
  `router.utorrent.com:6881`, and `dht.libtorrent.org:25401`, whose names
  the swarm library looks up through the system resolver (not the
  proxy). It stores peers for other nodes' torrents, as every DHT node
  does, but at most one BEP 44 item of each kind (immutable, mutable)
  for strangers, so the user's machine is no store for others' data.
- **Peer addresses.** A peer is dialled, or accepted, only at a public
  address: never one in a block that IANA's IPv4 and IPv6 Special-Purpose
  Address Registries mark not Globally Reachable (loopback, link-local,
  private-network, shared, documentation, benchmarking, local-use NAT64,
  unspecified, broadcast, and the rest), nor 6to4 (`2002::/16`),
  IPv4-compatible (`::/96`), site-local (`fec0::/10`), or multicast, and
  never on a port below 1024, wherever the address came from (tracker,
  DHT, PEX, LSD, a magnet link's `x.pe`). An IPv4 address carried in IPv6,
  IPv4-mapped (`::ffff:a.b.c.d`) or NAT64 (`64:ff9b::a.b.c.d`), is judged
  as that IPv4 address. The blocks are one table, rechecked against the
  registries at each release (ARCHITECTURE §12.3).
  Two cases allow local addresses for one torrent, from any source: its
  tracker is itself at a local address (a tracker on the user's network
  hands out the user's network), or the user turned on
  `torrent.allow_local_peers` (off). Privileged ports stay refused in
  both. LSD is off unless local peers are allowed, since it finds only
  them. The tracker case is not built yet: it waits for the list of
  allowed local trackers (A-6), and until then every tracker at a local
  address is refused, so only `torrent.allow_local_peers` allows local
  peers.
- **Proxies.** Torrents don't use the proxy settings yet (F-2.5); until
  they do, all swarm traffic goes direct. Once built: trackers go through
  the proxy as HTTP jobs do. Peer and DHT traffic goes through a manual
  SOCKS5 proxy (`proxy.manual`), with host names resolved by it; through
  it no peer can connect in, so the swarm then neither listens nor runs
  LSD, and uTP and the DHT go through its UDP relay. A manual HTTP or
  HTTPS proxy carries peer connections by `CONNECT`, over TCP alone; the
  DHT and uTP are then off, since such a proxy carries no UDP. With the
  system proxy (including PAC), whose choice the swarm library cannot
  follow, peer traffic goes direct, and the job's detail says "Peers
  connect directly, not through the proxy". Proxy credentials go to the
  proxy only, as for HTTP jobs.
- **Accept:** v1, v2, and hybrid test torrents complete and verify against
  libtorrent, Transmission, and qBittorrent peers; under a global cap the
  combined HTTP + torrent rate stays within ±5%; with the bound interface
  down, zero packets leave on other interfaces.

### F-2.11 HLS / DASH — `v0.3` · FR-T10

- Downloads on-demand playlists/manifests, lets the user pick variant/quality,
  fetches segments in parallel, and merges them into a single file.
- Without FFmpeg: MPEG-TS segments are concatenated to `.ts`, fMP4 segments
  to fragmented `.mp4`; separate audio and video tracks are kept as separate
  files. The `bitwire.ffmpeg-remux` plugin remuxes to MP4/MKV.
- Supports unencrypted streams and HLS `AES-128` whose key URI is served to
  the job's own request context. `SAMPLE-AES`, Widevine, FairPlay, PlayReady,
  and live streams are out of scope.
- The add dialog shows a stream as "Video stream · {duration}" with **Quality** ("{height}p · {bitrate} · {codec}", highest first; the default from Settings → Downloads **Preferred video quality**: Best, 1080p, 720p, 480p, or Smallest), **Audio** ("{language} · {codec}", the system's language first) when audio is separate, **Subtitles** (off; saved as `{name}.{language code}.vtt`), and "About {size}".
- Separate audio is saved as `{name} (video)` and `{name} (audio, {language})`, each in its source's format; Overview shows "{done} of {n} parts"; a part that fails after its retries fails the download with "Part {n} of {total} couldn't be downloaded: {reason}.", and **Retry** resumes from it.
- DASH periods that share an encoding combine into one file; periods encoded differently give one file per period, `{name} (part {k})`, and the Overview says "This video has {n} parts encoded differently, so Bitwire saved each as its own file."
- A live stream ("This is a live stream; Bitwire downloads only recorded videos."), a protected one ("This video is protected against copying, so Bitwire can't download it."), and one whose key is out of reach ("The video's key is on another site, so Bitwire can't fetch it.") can't be added.
- The reference corpus is the project's own generated streams, served locally: HLS (TS, 3 variants, fMP4, separate audio and subtitles, AES-128, byte ranges, a discontinuity), DASH (`$Number$`, `$Time$` with a timeline, `SegmentList`, `SegmentBase`, two periods, separate audio), and four that must be refused (live HLS, dynamic DASH, `SAMPLE-AES`, Widevine).
- This is not built yet: until it is, Bitwire reads no playlist or manifest, so a stream's link is added as the one file it is, the add dialog has no **Quality**, **Audio**, or **Subtitles**, Settings → Downloads has no **Preferred video quality**, and the reference corpus is not in the repository.
- **Accept:** every stream in the reference corpus merges into a file that `ffprobe` reads without error and whose duration is within 1 s of the manifest's.

### F-2.12 Network awareness — `v1` · FR-T13

- Pause or limit on metered connections (Windows/macOS/NetworkManager).
- Pause on battery below a threshold.
- Per-network profiles (e.g. "home Wi-Fi: unlimited", "tethered: 500 KB/s").
- Auto limit: yields to interactive traffic when latency rises ([ARCHITECTURE §7.4](ARCHITECTURE.md#74-bandwidth-control)).
- **Accept:** switching the simulated network to metered pauses jobs within 5 s; with auto limit on, a concurrent latency probe stays within 60 ms of its idle baseline at p95.

### F-2.13 TLS client certificates — `v1` · FR-T14

Per-host client certificate from a PEM or PKCS#12 file; the private key
passphrase is kept in the OS keychain.

- **Accept:** a server requiring mutual TLS serves the download only when the host has a configured certificate.

---

## 3. Organization

### F-3.1 Queues — `MVP` · FR-O2

- Named queues with max concurrent jobs, bandwidth cap, default directory.
- Drag to reorder within/between queues; "move to top/bottom".
- Default queue plus user queues; a job is in exactly one queue. Removing a
  queue moves its jobs to the default queue.
- A download with no folder of its own takes its queue's folder, and follows it, when the queue's folder changes or the download moves to another queue, until its file is first named; then it stays where it is. A folder the person chose is never replaced (F-3.3). This is not built yet: until it is, a download takes its queue's folder when it is added and keeps it.
- Lowering a queue's downloads at once below the number running sends the most recently started back to waiting, with their progress; raising it starts waiting ones in list order. The lowering is not built yet: until it is, downloads already running keep running, and the lower number applies to the ones that start next.
- Pausing a queue pauses its running and waiting downloads and starts none, new ones included, until it is resumed; resuming it resumes those its pause paused and leaves the ones the person paused on their own. A queue deleted while paused hands its downloads to the Default queue, those its pause paused as waiting. The last sentence, and a person's own pause of a download its queue's pause already paused, are not built yet: until they are, a download its queue's pause paused stays paused in the Default queue, and a person's pause of it leaves it paused for the queue's reason.
- **Accept:** a queue with concurrency 2 and 5 jobs never has more than 2 `Active`; jobs start in list order.

### F-3.2 Job controls — `MVP` · FR-O1

| Action            | Effect                                                              |
| ----------------- | ------------------------------------------------------------------- |
| Pause / resume    | Any non-terminal job; resume re-queues it                           |
| Retry             | Re-queues a `Failed` job, keeping verified progress                 |
| Re-download       | Retry with restart: discards progress and fetches again             |
| Cancel            | Removes an incomplete job; partial data kept or deleted (asked)     |
| Remove            | Removes a history entry; file kept or deleted (asked)               |
| Reorder / move    | Position within a queue, or to another queue                        |
| Edit              | Name, directory (moves the partial file), limits, checksum          |
| Open / reveal / copy URL | Client-side conveniences                                     |

All actions work on a multi-selection.

- **Accept:** each action succeeds on a 1,000-job selection in < 1 s and every invalid transition returns `invalid_state`.

### F-3.3 Categories — `MVP` · FR-O3

Built-in categories (Documents, Archives, Audio, Video, Images, Programs,
Disk images, Other) mapped by extension and MIME; each has a target directory.
User-editable.

- **Ids.** Built-in categories have fixed ids: `documents`, `archives`,
  `audio`, `video`, `images`, `programs`, `disk_images`, `other`. A
  person's category has an id of 1 to 64 lowercase letters, digits, and
  `-` that the client picks, so its jobs keep it when it is renamed.
- **Settings.** `categories.builtin` lists every built-in category once;
  its name, extensions, and folder can change, and none can be removed.
  `categories.user` holds at most 64 of the person's own, each with a
  name, extensions, and an optional folder. A name is 1 to 64 characters
  that are a folder's name as they are (no `/` or `\`, control
  characters, trailing dots or spaces, device names such as `CON`, or
  names shaped like a Windows short name such as `REPORT~1`).
  Within a list ids are each used once, and across both lists names are,
  compared as the folders' names a volume that ignores case and
  normalization would hold as one (`NameFolding::STRICTEST`, ARCHITECTURE
  §6.4), so no two categories share a default folder; a person's name that repeats a built-in one is refused at the
  person's entry. Each is replaced whole, like other
  list settings; **Restore built-in categories** is `settings.reset` of
  `categories.builtin`, which keeps the person's.
- **Assignment.** A job's category is the first that lists its name's
  extension (any case; `.tar.gz` is `gz`), the person's categories before
  the built-in ones, each list in its order. A name without such an
  extension goes by the media type its source reports, without parameters
  and in any case: built-in categories match the fixed types below, where
  `*` stands for any rest; a person's categories match extensions only.
  Anything else is Other. `text/plain` and `application/octet-stream`
  sort nothing, as servers send them for files of every kind.

  | Id | Name | Extensions | Media types |
  | --- | --- | --- | --- |
  | `documents` | Documents | pdf, doc, docx, docm, odt, rtf, txt, md, xls, xlsx, xlsm, ods, csv, ppt, pptx, pptm, odp, epub, mobi, pages, numbers | `application/pdf`, `application/msword`, `application/vnd.ms-word.document.macroenabled.12`, `application/rtf`, `application/epub+zip`, `application/vnd.ms-excel`, `application/vnd.ms-excel.sheet.macroenabled.12`, `application/vnd.ms-powerpoint`, `application/vnd.ms-powerpoint.presentation.macroenabled.12`, `application/vnd.openxmlformats-officedocument.*`, `application/vnd.oasis.opendocument.*`, `text/csv`, `text/markdown` |
  | `archives` | Archives | zip, rar, 7z, tar, gz, tgz, bz2, tbz2, xz, txz, zst, lz, lzma, cab | `application/zip`, `application/x-zip-compressed`, `application/vnd.rar`, `application/x-rar-compressed`, `application/x-7z-compressed`, `application/x-tar`, `application/gzip`, `application/x-gzip`, `application/x-bzip2`, `application/x-xz`, `application/zstd`, `application/x-lzip`, `application/vnd.ms-cab-compressed` |
  | `audio` | Audio | mp3, m4a, aac, flac, wav, ogg, oga, opus, wma, aiff, aif, mid, midi | `audio/*`, `application/ogg` |
  | `video` | Video | mp4, m4v, mkv, webm, avi, mov, wmv, flv, mpg, mpeg, m2ts, 3gp, ogv | `video/*` |
  | `images` | Images | jpg, jpeg, png, gif, webp, bmp, tif, tiff, svg, heic, heif, avif, ico, psd | `image/*` |
  | `programs` | Programs | exe, msi, msix, appx, apk, deb, rpm, pkg, appimage, flatpak, snap, jar | `application/x-msdownload`, `application/x-msi`, `application/vnd.microsoft.portable-executable`, `application/vnd.android.package-archive`, `application/vnd.debian.binary-package`, `application/x-debian-package`, `application/x-rpm`, `application/x-redhat-package-manager`, `application/vnd.apple.installer+xml` |
  | `disk_images` | Disk images | iso, img, dmg, vhd, vhdx, vmdk, qcow2 | `application/x-iso9660-image`, `application/x-apple-diskimage` |
  | `other` | Other | — | — |

  `api/builtin-categories.json` holds the same table for clients.
- **When.** The category is assigned at `job.add` from the name the job
  then has, again when the first probe names the file and reports its
  media type (a later probe, as when a paused job resumes, leaves it), and
  again on a rename. A change to the categories leaves jobs in
  the category they have; a job whose category is removed takes the one
  the rules give it then.
- **By hand.** `job.add` (`options.category`, or an entry's `category`)
  and `job.update` set the category; then neither the name, the probe,
  nor a rename changes it, until `job.update` sets `category: null`. A
  finished job takes a new category, and no other change.
- **Folder.** A category's folder is its own, else a folder of its name
  inside `storage.default_dir`. A folder of its own must exist and be
  writable when the setting is changed, as `storage.default_dir` must;
  otherwise the change is refused at its place
  (`categories.user[2].folder`). With `storage.sort_by_category` on, a job
  added with no folder of its own and none from its queue goes to its
  category's folder; until the file is first named after the probe, the
  folder follows the category, so a file the probe shows to be a PDF goes
  to Documents. A folder the person chose, at add or in `job.update`, is
  never replaced. When the category's folder would make the job's path
  longer than a folder may be, the job stays in the folder it has, and the
  job says so: its details show, at its folder, that it stayed there
  because the category's folder path would be too long, and the add
  dialog's folder source says the same when it can know it before the add.
- **Earlier jobs.** Jobs stored before categories existed get theirs from
  the built-in rules, by name and stored media type, when the engine opens
  the database.

- **Accept:** `a.mkv` lands in the Video directory; a response with `Content-Type: application/pdf` and no extension lands in Documents.

### F-3.4 History and search — `MVP` · FR-O6

- Full-text search over name, URL, host; filters by state, queue, category, date, size.
- Search reads a job's name and its input as a person reads it: a URL with
  its path and query decoded and its host in Unicode (`xn--bcher-kva.example`
  is `bücher.example`), a magnet link decoded, a local file's path.
- The job's text and the query become search words by one rule.
  Compatibility forms are their plain letters (`ﬁ` is `fi`, `Ⓐ` is `a`,
  full-width letters are ASCII). Case is ignored: dotted and dotless `i` are
  `i`, final sigma is sigma, and `ß` is `ss`. Accents are ignored: the
  combining diacritics shared by every script, the optional vowel marks of
  Hebrew and Arabic, and the strokes of `ł ø đ ħ ŧ`; the marks a script
  spells with, such as Devanagari vowel signs, Thai tone marks, and Japanese
  voicing marks, stay with their letter. A word is a run of letters, digits,
  and marks; anything else separates words and has no other meaning, so
  search has no operators.
- Scripts written without spaces (Chinese, Japanese, Thai, Lao, Khmer,
  Myanmar) have no words to start, so each run of them is cut into
  overlapping two-letter grams and its last letter: `動画` finds
  `東京タワー動画`, and `東京動画` does not.
- Every word of the query must start a word of the job; a query without
  words matches nothing. A query holds at most 1 KiB of text and 16 search
  words, a gram counting as one, once repeated words and words that start
  another of its words are dropped; a longer one is refused, so one search
  cannot hold the store for long.
- Filters combine with the query and with each other: state is any of the
  states given, date is the time added, size is the total size, and a job
  of unknown size is outside any size bound. Category is one category's
  jobs, by its id (F-3.3); an id that names no category is refused.
- Retention (`history.retention`): `forever`, `<N>d` (1 to 36500 days), or
  `<N> items` (1 to 1000000; `1 item` too), in any case; it reads back in
  that form, `1 item` for one. A refused value carries `data.field`
  `history.retention` and the rule it broke in `data.rule`, for a client
  to word: `notARetention` (none of the forms), `notACount` (the count is
  not a whole number), or `tooLarge` / `tooSmall` with the `range` it may
  keep (`unit` `days` or `items`, `min`, `max`). `history.countExpired
  { retention }` answers `{ count, pending? }`, removing none, by the same
  selection the pass acts on now, after writing the ageing starts a hold
  owes as the pass does first: `count`, how many finished downloads
  that value would remove now (for days while a wall clock reading is
  watched, by the lower bound below); and while one is watched, for days,
  `pending { count, remainingSeconds }`: `count`, how many it would remove
  in all were the watched wall clock's current reading the time, and
  `remainingSeconds`, the engine's running time still to watch it. The
  count is an estimate of what goes when the watch ends: the engine then
  believes the reading it first watched plus the running time watched
  (below), which is the current reading plus `remainingSeconds` less the
  time the engine was off since it first watched, so more or fewer may go
  then. Items never carry `pending`. Settings asks before a value that
  removes downloads now or once the clock is confirmed (Confirmation
  dialogs). Only `Complete` jobs age: a failed job stays
  until the person retries or removes it, and a job that is not finished is
  never touched. Days count from when the job started to age (`ages_from`),
  which is set only by a hold (below) or, while the engine trusts the time
  through a hold, as the job completes. A hold owes every complete job not
  yet ageing whose place in the completion order was handed out before
  the hold's reading was first watched or followed an ageing start: the
  time the hold believes, `history.highest` (the highest trusted time the
  engine ever believed), or the job's own completion time, whichever is
  latest. A job that completes later, as while a watch is under way, waits
  for the next hold: a watch resumed across a long shutdown believes its
  first reading plus the running time watched, which can be far before a
  download that finished late in it. What a hold owes is kept in
  `history.ageing` (the time and the last place it covers) until it is
  written, so a stop or a crash in between leaves it to the next start's
  pass. A hold that believes a time more than 2 minutes behind
  `history.highest`, as one of a clock that restored a stale time at boot
  does, owes nothing: a job it would owe may have completed long after
  `history.highest`, in a run that ended while a reading was watched, so
  it waits for a hold not behind it. A job that completes while a hold
  not behind `history.highest` by more than 2 minutes, whose wall clock
  reading was within 2 minutes of the time it believes, and not of a watch
  a start went on with from `history.pending` (that believes a time behind
  the real one by the time the engine was off, which a clock that stood
  still meanwhile reads in step with), was reached in this run, no reading
  is watched, and the wall clock is in step with the
  trusted time starts to age at once: at the wall clock, never later than
  the trusted time nor earlier than `history.highest` or its own
  completion time; at a time more than 2 minutes behind
  `history.highest` it waits for a hold. So a clock that read 2020 for a
  while and was then set right never makes the downloads of that while
  look old, and after a genuine backward correction the jobs that complete
  until the trusted time is back at `history.highest` wait for the first
  hold not behind it, in that run or, if it ends first, a later one, and
  start to age at `history.highest`: a delay of the correction's size and
  up to the hour of running time that hold comes within, never a
  deletion. A job is out when it started to age more than N days
  ago. Items keep the N most recently completed by the order jobs
  completed in, which only moves forward whatever the clock reads: a
  job's place is handed out as it completes, in the same write, and never
  again, even once the newest job is removed, unless the store cannot
  read `history.completions`: the order then goes on after the highest
  place a job holds or the clock marks name, which the engine log
  reports, so a removed newest job's place above those can be handed out
  again. The completion time shown
  stays the wall clock's. History from before the upgrade that keeps
  this order takes its place in it in the order its jobs were stored,
  never by the completion time a wall clock wrote then, and starts ageing
  at the first hold, which stamps each job with the time it owes, so it
  is removed no sooner than its completion time would have it. The pass
  stamps them under any policy, `forever` included, 10,000 to a write
  under the jobs lock, and a stop ends it between writes; the next
  start's pass stamps the rest. A first start on a date in the past that
  is held (an hour offline on a flat clock battery) so never makes that
  history look old once the clock is right. One on a date in the future
  that is held removes nothing: the history from before the upgrade ages
  from that date, the clock set right reads behind `history.highest`, and
  the downloads that complete then wait, and start to age at
  `history.highest`, so the cost is a delay of the error's size.
  The engine applies the policy as it starts, every 15 minutes, and when the
  setting changes, and removes the jobs it has run out for the way a
  person's removal from history does: `job.removed` is sent for each, the
  sealed request context, search words, and log go, and the file on disk is
  never touched. Such a removal cannot be undone. Jobs go 100 at a time with
  a second between batches, so a long history does not hold the engine; a
  change of the setting ends the pass under way before its next job and
  starts another. Jobs go in the order they started to age, and one that
  is gone by the time the pass reaches it is skipped. A job the store
  fails to remove is skipped too and tried again at each pass, so it never
  holds back the rest; the engine's log reports it with its id once as it
  starts failing, and again only after it was removed or left the jobs
  past the policy in between.
  The pass is not work for idle exit (ARCHITECTURE §2): it never keeps the
  engine running, and a stop, idle exit's included, waits for the job it
  is removing and ends the pass there; the jobs left go at the next
  start's pass. A person's removal and the pass never both remove a job: whichever
  reaches it first removes it, and the other finds it gone, so a person's
  removal of a job the pass removed fails as an unknown job and offers no
  Undo. Undo of a person's removal brings a complete job back as if it had
  just completed: last in the completion order, and ageing as a job that
  completes then does, at once or from a later hold, so the next pass does
  not take it straight out again,
  and a pass under way does not either: the pass removes a job only while it
  still holds the place in the order and the ageing start the pass listed it
  with, checked under the jobs lock through the removal.
- The history ages by the time the engine trusts, never by the wall clock
  alone. While the engine runs, the trusted time moves with the time that
  passes on a clock that keeps counting while the machine sleeps
  (`CLOCK_BOOTTIME` on Linux, `mach_continuous_time` on macOS, the
  interrupt time on Windows). At each pass, a wall clock within 2 minutes
  of the trusted time plus the time that passed is in step: the history
  ages by it, or by the trusted time plus the time that passed where that
  is earlier, and the trusted time moves only at a hold (below), so a
  clock that gains a little at each pass never carries it ahead.
  A wall clock behind that is followed down at once, since ageing by an
  earlier time removes less, and is aged by as in step again as soon as
  it is back in step; one that keeps step with itself behind it for an hour was put
  right, and becomes the trusted time. A wall clock ahead of it by more
  than 2 minutes is watched before it is believed, as one that jumped
  while the engine ran is. The first reading of each run is watched
  whatever it reads, since the time the engine was off is not known: a
  clock that stood still while it was off, as one that restores at boot
  the time it last saved does, reads in step with the time last believed. The engine
  keeps the watched reading in `history.pending` (the reading first
  watched, the wall time it is next expected at, the running time
  watched so far, and the last place in the completion order handed out
  as it was first read), so the next start goes on watching it. While the engine
  runs, each pass adds the running time since the last while the wall
  clock stays within 2 minutes of the reading plus the time that passed;
  across a shutdown only "not behind it" can be checked, so at a start the
  wall clock must not read more than 2 minutes behind the time the reading
  is next expected at, nor behind the last run's floor (below). Until a run has added running time to the watch, a
  wall clock off the reading it resumed from, as when the network steps a
  clock that a dual-boot machine kept in local time, is checked again the
  same way and goes on from its new reading with the time watched before;
  once the run has added time, it must keep step, except that a wall
  clock stepped back from it while still more than 2 minutes ahead of the
  lower bound (below), as the network steps a clock that read ahead at the
  start, is watched from its new reading from nothing, keeping the place
  in the completion order the watch began at: no running time before the
  step was watched on the reading stepped to. A clock ahead at every start
  and set right early in each run so is held only in a run that keeps step
  for an hour after it was set right; until then the history ages by the
  lower bound, which falls behind the real time by the time the engine was
  off since the last hold, and the downloads of those runs start to age at
  that hold: late by up to all of that time, never early. A wall clock that reads behind the reading
  beyond that drops it, as one that starts before it syncs or on a
  firmware date does, and the next reading ahead is watched from nothing. The
  last run's floor is the latest of the watched reading's next expected
  time, the trusted time as that run ended, and the last wall clock
  reading the engine acted on, kept in `history.read`: every reading the
  engine takes and acts on, at a pass, a mark, a stop, a completion, an
  Undo, or a count, is written there in the same write as what it stamps,
  the count's before it acts, so a crash never leaves a reading acted on
  unstored. A run's first reading more than 2 minutes behind that floor
  drops any watch stored and is watched, but no running time is added to
  it while the wall clock keeps step with it in that run, and a stop
  stores none of it: a clock whose error began at such a start, as a
  firmware date at every start, is never believed in that run and removes
  nothing by its reading. Once the wall clock leaves it, as when the
  network sets it, the new reading is taken as any other. The next start,
  if not behind the floor that run left, watches its own first reading
  from nothing, so a download of the run behind waits for the hold an
  hour into it: the cost is lateness of up to the rest of that run, the
  time off after it, and that hour, never a deletion. A clock stuck N
  days ahead across restarts is so believed an hour into the first run
  that does not start behind the last, and removes by its reading from
  then: a download that aged on a right clock goes up to N days early,
  as a clock wrong at every start that keeps step can. Once a reading
  has kept step for an hour of running time in all, over as many runs as
  that takes, the engine believes the reading it first watched plus the
  running time watched since, or what the reading it goes on from expects
  where that is earlier, never what the wall clock reads at the time:
  a start can be checked only for not being behind the last run, so a start
  that reads a year ahead must not inherit the time watched before it. A
  wall clock still more than 2 minutes ahead of that belief is watched
  anew, from its reading then. Each of these is a hold: a watched reading
  kept for an hour, a wall clock followed down for an hour, and a wall
  clock in step with the trusted time followed from one reading of a run
  for an hour, which believes that reading plus the running time since,
  or the wall clock where that is earlier, and is then followed anew from
  the wall clock: each such hold gains the trusted time at most the 2
  minutes the reading may lead it by, so a clock that gains r seconds an
  hour carries it ahead by at most the lesser of r and 2 minutes an hour
  while it stays in step. A reading followed down or
  in step is not stored, so its hour passes within one run. While a
  reading is watched, days age by the lower bound, the time last believed
  plus the running time since, which is never later than the real time,
  so the history ages by less, never more; items go by the completion
  order and are never held. A first start with no `history.seen` watches
  its first reading the same way and stores it, as does one whose
  `history.seen` or `history.pending` cannot be read, which the engine log
  reports; neither is read as the wall clock. A start whose `history.read`
  cannot be read, which the log reports too, is taken as one behind the
  last reading, since reading none would lower its floor: it resumes no
  stored watch, its run never believes the clock it starts with, and the
  next start watches its own first reading for an hour. `history.seen` keeps the
  trusted time after each pass. Every stop, idle exit's included, takes in
  the wall clock as passes do, after the pass under way, so a run's running
  time counts to its end; and while a reading is watched the engine stores
  the belief every minute between passes (a write of these marks, not a
  pass), so a crash loses at most the minute since. A mark that has the
  reading believed runs a pass at once.
- "Clear completed" action.
- The 100 ms bound holds up to 100,000 jobs, the history size search
  supports. A filter that keeps 2,000 jobs or fewer reads its own index
  and sorts what it keeps. One that keeps more walks the order's index,
  testing each job, in rounds of 4,000 jobs and then four times the last,
  and sorts its matches once they are no more than the next round would
  read. A round reads its first jobs twice, to find its boundary and
  then its rows, and before each next round the page counts its matches
  up to that round's length; a page that sorts reads its matches twice
  more, to count and to sort, from its cursor where the order lets its
  filters' index seek there, otherwise from the index's start. A page
  that sorts after the first round so reads at most the probe's rows,
  8,000, and twice its matches; each further round adds three times its
  length and one (ARCHITECTURE §8.1). Where the filters' jobs come often
  along the order, as for a common state, queue, or category in each
  order, or two states newest first, a page costs under 2 ms over 1M
  jobs; the newest 2,500 jobs by id cost about 1 ms. A search reads
  every match from the index and sorts them after one round, so a page
  of a word nearly every job has costs about 13 ms over 100k jobs and
  138 ms over 1M, and its total about 4 ms and 39 ms. A date and size
  bound beside a state whose jobs start half way along the order cost
  about 23 ms over 100k and 185 ms over 1M; a total with any filter
  reads every job the filter keeps: 6 to 11 ms over 100k, 65 to 123 ms
  over 1M. A first page of ids alone (`fields: "ids"`) with its total,
  by id, name, or state, costs 0.6 to 0.7 ms over 100k jobs and 8.5 to
  8.9 ms over 1M, and a later page under 0.05 ms; with a word nearly every
  job has, 16 ms and 177 ms. An `ids` filter of 101 jobs beside
  that word reads only those jobs and tests the word on each, about
  0.6 ms over 100k jobs and over 1M, and a list of ids carries no total
  (store benchmark, release build, macOS, one run on 2026-12-22).
- **Accept:** search over 100k history rows returns in < 100 ms; no download is removed before it is due by the real time unless a wrong wall clock whose error did not begin at a start more than 2 minutes behind the last reading the engine acted on kept step for a full hour of running time: a clock wrong at every start that then keeps step for that hour cannot be told from a right one, so it is believed and retention removes by its reading: one ahead early by at most its error while it is in force, and once the wall clock is followed down from it nothing it lets go is early; one behind only a download that started to age at a time that clock read while the download was listed, never before `history.highest`, early by at most how far that time is before the download completed; once the wall clock reads right again in a run and stays right for the rest of it, every download listed starts to age, while that run lasts, within 3 hours 15 minutes the machine is awake after the later of its completion and the moment the clock was right again plus the largest error ahead of any wrong wall clock that kept step for an hour before, and goes at the first pass after its days and 2 minutes from then; that moment is the run's first reading or the reading that set the clock right, never a first reading more than 2 minutes behind the last reading the engine acted on nor a later reading of that run that keeps its error: such a run never believes the clock it starts with, even a right one, so for a clock right from such a start the bound counts from the first reading of the next run that does not start behind, a delay of up to the rest of that run and the time off after it, never a deletion; while the engine runs, in a run that does not start more than 2 minutes behind the last reading the engine acted on, and the wall clock keeps step with the trusted time, a download that completes once the run has held a reading in step with the clock (an hour into a run that starts with no watch stored, at most two into one that goes on with a stored watch) ages at once and is gone at the first pass after it is due, within 15 minutes, and one that completed earlier in the run starts to age at the hold of the clock followed in step after that, at most three hours into the run, and goes at the first pass after it is due by that start: on a machine left running from a start with no watch stored, a download at the first pass, 15 minutes in, goes 2 hours after it was due, and one 75 minutes in 15 minutes after; after a forward jump, a first start, or a start after a shutdown, rows past the policy by the lower bound are gone at the next pass and the rest once the reading has kept step for an hour of running time in all, across restarts none of which starts behind the last reading the engine acted on; for a person who runs Bitwire a little each day, a watch cycle is the real time the sessions take to run the hour a reading is watched for, and a download goes less than three watch cycles after it was due by the real time (the cycle it completed in, the next, whose hold starts it ageing, and the one whose hold finds it due), a job already ageing less than two: at 20 minutes a day under `7d` a reading is held every third session, and a download that completes as the first session starts goes in the fifteenth, 7 days and 20 minutes after it was due; at 13 minutes a day holds come in the fifth, tenth, fourteenth, and nineteenth sessions, and such a download goes in the nineteenth, 11 days and 6 minutes after it was due; `<N> items` goes by the completion order at every pass, the first after a restart included; a wall clock wrong at a start and set right in that run before it kept step for an hour, or reset at every start to a firmware date behind the last reading the engine acted on, is never believed and removes nothing by its reading.

### F-3.5 Scheduler — `v0.2` · FR-O4

- **Queue hours.** A queue runs **Any time** or **At set hours**: up to 14 periods of days and a from–to time in this computer's local time, a "to" before "from" running into the next day. Outside them it starts nothing; within 1 s of a period ending its running downloads return to waiting with their progress; when one begins it starts waiting downloads in list order. A held download reads "Waiting for {queue}'s hours · starts {day} {time}"; the queue shows a clock icon with its next start or its end. A person's pause stays; **Start now** runs a held download at once, outside the hours and the queue's count.
- **Limit by time of day.** Settings → Limits lists up to 14 periods, each with a speed or no limit; outside them **Limit download speed** applies. A limit changed from the tray, status bar, or palette during a period holds until that period ends; the status bar then reads "{speed} until {time}". Queue and download limits still apply, the tightest winning (F-2.4).
- **Start at.** A download may start **At…** a date and time (the add dialog's **Download** menu, **Start at…**, and the job editor's **Start** field); until then it reads "Waiting · Starts {day} {time}", and then joins its queue. **Now** or **Start now** clears it.
- Hours follow the wall clock: a start in a skipped hour begins at the next minute that exists, a period over a repeated hour stays open through both, a changed time zone applies at once, and an engine started inside a period starts the queue. Bitwire doesn't wake the computer for them.
- The scheduler is not built yet: until it is, a queue runs at any time, Settings → Limits has one speed limit with no times of day, and a download starts when it is added, with no start time.
- **Accept:** under a fake clock, a queue starts no job outside its window and pauses its active jobs within 1 s of the window closing.

### F-3.6 Rules engine — `v0.2` · FR-O5

```toml
[[rules]]
name = "Linux ISOs to NAS"

[rules.match]
host = "*.ubuntu.com"
ext  = ["iso"]

[rules.apply]
dir         = "/Volumes/nas/iso"
queue       = "night"
connections = 4
post        = ["scan", "notify"]
```

- Match on host (glob), scheme, path regex, extension, MIME, size range, source (`browser`, `cli`, `app`, `feed`), category, queue, and tags (v1). Category and queue are the job's as it is added (chosen, else the name's category and the default queue), read before the rule's own `apply`, which does not match again. The source is the connection's, never a parameter: `browser` for a connection with the `capture` scope, `cli` for a client that names itself `bitwire-cli` in `api.hello`, `app` for any other client, and `feed` for a job a plugin adds (`add-job`). Tags are no match key before they ship (v1): no add carries any, so a rule on tags matches no add; once they ship they join the facts below in `job.add`, `job.planSteps`, and `rule.test` alike.
- **Facts at the add.** Rules are judged at add on the link, the name (typed, else suggested), the chosen category and queue, the source, and the entry's probed facts (`mime`, `size`, `suggestedName`), which the client sends as it saw them. These facts are advice: a client may already choose queue, directory, category, and steps directly, so letting it state the facts its rules are matched on grants nothing new. `job.planSteps` takes exactly the same facts, and so does `rule.test` (ARCHITECTURE §9.2): for the same inputs and the same rules, the add plans the same steps the plan answered, and applies the rule `rule.test` names.
- **Facts from the job.** When the job's own first response gives a type, size, or name that differs from the advice (or that the advice left out), the engine judges the rules again with the true facts (the typed name still wins over the response's), once, before any post-processing starts; the pipeline is final from then. Only the step pipeline is planned again: the directory, filename template, queue, limits, headers, and proxy a rule applied at add stay as added, since the job already sits in its queue and folder, its name is settled through that template, and its first request went out with those limits, headers, and proxy.
- A step in `post` may carry options (`{ step = "plugin:<id>/<name>", options = { … } }`); options an add sends for the step replace them key by key (PLUGINS §7.5 "The add dialog"). The add's `stepOptions` are stored with the job keyed by step and laid over whichever steps are in the final pipeline; values for a step not in it are dropped at that point, not at add, and the job's detail shows nothing for dropped values.
- Apply: directory, filename template, queue, limits, headers, proxy, post-processing steps.
- First match wins; rules are ordered; rules are listed, ordered, built, and tested in Settings → Rules (F-5.1): **Test rules** takes a link and the facts an add would have (name, type, size, where it was added from, category, queue) and answers, as the person types, "Matches {rule}: {actions}." or "No rule matches; your settings apply." (`rule.test`, `job.planSteps`), adding nothing; the rule sheet's **Test this rule** tests the rule as edited against the saved list. A row in the add dialog, and a job's Overview, show "Rule: {name}" for the rule that matched. This is not built yet: until it is, Settings has no Rules section, no rule can be tested there, and neither the add dialog nor a job's Overview names a rule.
- **Accept:** `rule.test` names the same rule that is applied to the job, for every fixture; `job.planSteps` answers the steps the add plans for the same inputs, and a job whose first response differs from its advice runs the pipeline the true facts give, with the options sent for the steps that remain (`planFacts` in `api/plugin-ui-cases.json`).

### F-3.7 Filename templates — `v0.2` · FR-O5

A template turns a download's name (F-4.2) into a path inside its folder; `/` makes subfolders on every system, and a template never picks the folder itself (F-3.3). It is set in Settings → Downloads (**Name files**, `storage.name_template`, empty for the plain name), per category (**File names**), or by a rule (F-3.6); a typed name takes none, then the add's own template, a rule's, the category's, and Settings' apply in that order.

Placeholders: `{name}` (without its last extension), `{ext}` (without the dot; when empty the dot before it goes too), `{host}` (the added link's, lowercase, no port or leading `www.`), `{date}` or `{date:FORMAT}` (when added, local time; `%Y %m %d %H %M %S`), `{category}`, `{queue}`, `{counter}` or `{counter:N}` (from 1 per template, never reused, padded to N digits); `{{` and `}}` write a brace.

A template is applied when the file is first named: every part passes the sanitizer, a value's `/` never makes a folder, an empty part is dropped with its `/`, an empty result falls back to `{name}.{ext}`, the conflict policy applies to the final path, and missing folders are made. A changed template never renames a named file. For a download of many files it names the top folder or single file.

Each template field shows "Example: {path}" and an **Insert ▾** menu of placeholders, and refuses, under the field and from the engine alike: an unknown placeholder ("Bitwire doesn't know {placeholder}. Use {name}, {ext}, {host}, {date}, {category}, {queue}, or {counter}."), another date code ("Use only %Y, %m, %d, %H, %M, and %S in {date:…}."), a `.` or `..` folder or a leading `/` or drive ("A template names files inside the download folder, so it can't contain . or .. as a folder or start with /."), an unclosed brace ("Close the brace after {start}."), and more than 512 characters ("Use at most 512 characters.").

This is not built yet: until it is, a download is named as F-4.2 says, Settings → Downloads has no **Name files** row, and the category sheet has no **File names** field.

- **Accept:** `{host}/{date:%Y}/{name}.{ext}` produces the expected relative path; a template producing `..` is rejected.

### F-3.8 Completion actions — `v1` · FR-O7

On job or queue completion: notification, sound, run command (with
placeholders), sleep, hibernate, shut down (with 60 s cancelable countdown).

- **Accept:** the power action fires only after the queue's last job reaches a terminal state, and not when the countdown is cancelled.

### F-3.9 Tags — `v1` · FR-O8

Free-form tags on jobs; filter and rules can match on tags.

- **Accept:** filtering by a tag returns exactly the tagged jobs.

---

## 4. Integrity and post-processing

### F-4.1 Checksum verification — `MVP` · FR-I1, FR-I2

- Algorithms: SHA-256, SHA-512, BLAKE3, SHA-1, MD5 (MD5/SHA-1 flagged as weak);
  verifier plugins add others (e.g. xxHash), and a checksum with an algorithm
  nothing provides is shown as "Unsupported algorithm" and not enforced.
- Sources: user input, `Repr-Digest`/`Content-Digest` (RFC 9530), the
  obsolete but still common `Digest` and `Content-MD5` headers, Metalink
  (v0.2), sidecar files (`.sha256`, `SHA256SUMS`) discovered next to the URL
  (opt-in).
- Status shown in list: "Unverified", "Verified", or "Mismatch", in the job list's
  Checksum column ([Job list](#job-list)). A job with no checksum the
  engine can compute shows none.
- **Server digests.** `Repr-Digest` and `Digest` describe the whole file;
  `Content-Digest` and `Content-MD5` describe one response, so on a range
  they check only that range. The obsolete field counts only without its
  replacement ([ARCHITECTURE §7.6](ARCHITECTURE.md#76-verification)).
- **Per-chunk check.** A range whose response fails its `Content-Digest`
  is checked when the response ends and its bytes are fetched again
  alone, once; its blocks show as failed in the segment map until written
  again. The budget follows the bytes: if any response covering some of
  them fails again, other than the same range hashing as before, the job
  fails with `checksum_mismatch` at once, without retrying, however the
  range was cut since. If the same range fails the same way and the
  job has a whole-file checksum Bitwire can compute, the server's digest
  is taken to be wrong: the job keeps them, stops checking the server's
  per-response digests, and still verifies the whole file against that
  checksum. Without one, nothing would catch a bad copy a cache served
  twice, so the job fails with `checksum_mismatch`. The Checksum column
  shows "Mismatch" for a job that failed a piece (a plain retry fetches
  and checks those bytes again); for a job that went on it follows the
  whole-file checksum the ignore relies on: "Unverified" until the file
  verifies, then "Verified" or "Mismatch". The Integrity tab shows the
  failed digest with its byte range, as "Mismatch", or as "Ignored: the
  server's digest of bytes {start}–{end} failed the same bytes twice, so
  it is no longer checked" for a job that went on. Re-download checks
  them again. A server whose digest covers more bytes than were asked
  for (it ignores the range's end, or answers `200` from byte 0) cannot
  be checked: after the second such reply to the same request the job
  stops checking its per-response digests and goes on as without them,
  whole-file checks still applying, and the Integrity tab shows the
  digest with the bytes it covers as "Ignored". No byte of a checked
  response counts as downloaded until its check passes: one cut short by
  a pause, a stop, a crash, a dropped connection, or a racer leaves its
  bytes to be fetched again. So once a server sends these digests, the
  job asks for 16 MiB pieces, and an interruption costs at most the piece
  under way. A piece under check is kept whole by its connection, so a
  connection that finishes takes over only what lies past the pieces
  under way: in a file under 16 MiB each connection's range is one
  piece, and none is split, so only the endgame race speeds up the
  last ranges. While a piece is under check its bytes show in the speed as
  they arrive, but the progress bar, the segment map and the time left
  move when it passes, one piece at a time. A server that cannot be asked
  for pieces (no ranges, or no size) sends one body. From the first byte,
  its digest is checked as the whole file's when the download verifies;
  a body resumed from a later byte, as a server that takes ranges but
  gives no size sends after an interruption, covers only the rest, so
  its digest is not checked, but the first body's digest still holds for
  the file, whose validator a resume needs to match, and the finished
  file is verified against it. Either way its bytes count as they
  arrive.
- **Sidecar files.** While `checksum.sidecar_discovery` is on, probing a
  link looks for `{url}.sha256`, then `SHA256SUMS` in the URL's folder,
  without the URL's query, through the same adapter and settings as the
  download. The lookup runs alongside the probe and ends within 2
  seconds on the engine's clock; past that nothing is published, so
  `job.probe` replies at most 2 seconds after its probe would have. Each
  sidecar request counts against the host's and the global connection
  limits, waiting in line for a free connection within those 2 seconds,
  and none is sent while the host is quiet after a `Retry-After`; a
  `Retry-After` reply quiets the host for every job. A `.sha256` file is
  read up to 64 KiB and a `SHA256SUMS` up to 1 MiB; a longer one, a
  failed request, or no entry for the file means nothing is published. Lines are read as `sha256sum` writes them
  (`<hex>  <name>`, `<hex> *<name>`) or BSD-style (`SHA256 (<name>) =
  <hex>`, and only with the `SHA256` tag), with `\n` or `\r\n` line
  ends, skipping `#` comments and a leading `./`. A `.sha256` file may
  also hold the bare digest. Otherwise only entries for the URL's last
  path segment, percent-decoded, count, in either file: a `.sha256` whose
  one entry names another file publishes nothing, and entries for the
  file that give different digests are ambiguous and publish nothing. The sidecar is labelled with the URL that answered,
  after redirects. A published checksum that verifies shows the file
  matches the checksum the same server publishes: transfer integrity,
  not authenticity. The add dialog offers what it finds with **Use
  published checksum**; the filled field reads "SHA-256 from
  {sidecar file}", and the job keeps the sidecar file as the checksum's
  origin. Edited, it is the user's own checksum.
- **Accept:** a server sending a wrong `Repr-Digest` yields a job `Failed`
  with `checksum_mismatch` after one automatic restart, the part file is kept
  for inspection, and nothing appears at the final path.

### F-4.2 Naming and atomic finalize — `MVP` · FR-I3, NFR-S5, NFR-S6

- Name precedence: user-supplied → `Content-Disposition` (RFC 6266,
  `filename*` first) → last URL path segment, percent-decoded → `download`.
  The URL is the one that answered, after redirects.
  Every candidate passes the sanitizer.
- Every name Bitwire chooses for a file or folder, from a server, a link, a
  torrent, a magnet link, a template, or a plugin, leaves out the characters
  the rule for untrusted text leaves out (ARCHITECTURE §12.3 "Invisible
  characters", PLUGINS §7.5), with the same
  exceptions where they join, so no file Bitwire writes carries a bidi
  override or an invisible character. Files placed before this keep their
  names; clients show every name through that rule, isolated from the text
  around it.
- Files appear at their final name only when complete and verified.
- Conflict policy when the name exists: rename (`name (1).ext`, default),
  overwrite, skip, fail. The add dialog warns when the target already exists.
  Overwrite from the add dialog needs the row's own name: the dialog shows
  the name it will replace, which a server's suggestion would change; the
  `storage.conflict` setting also applies to suggested names.
  A job's policy is fixed when it is added (its own, else the setting as
  it is then), so changing the setting never changes what a queued or
  running download does to an existing file.
  Results: rename saves under the first free numbered name, up to `(9999)`; with every number taken, the job fails (`names_exhausted`); overwrite
  replaces the file once the download is complete and verified, by moving
  the old file to the Trash and then saving the download under its name;
  it never replaces a folder ("Failed · a folder has this name") and
  never follows a link to replace what it points to. A finished download
  whose file is replaced this way no longer owns it: removing it with its
  file, **Open**, and **Reveal** leave the new file alone. Skip with
  a name the row gives adds no job when a file has it, and `job.add`
  lists the row in `notAdded` with reason `file_exists`; when the file is
  found later, the job fails with `file_exists`, before fetching when it
  is found after the probe, or as soon as it is seen while fetching, which
  then stops. Fail adds the job, which fails with `file_exists` before
  fetching when the file is there before it fetches; a file that appears
  while it fetches fails it at the end, keeping the download so **Retry**
  places it once the name is free. Every **Retry** checks the name again.
  A job stopped this way reads "Failed · skipped, a file has this name"
  under skip and "Failed · stopped, a file has this name" under fail
  (detail `conflict_skip`, `conflict_fail`). A name
  another job holds is numbered under every policy, and a numbered name
  never lands on an existing file. A file that appears
  during the download meets the same policy at finalize
  ([ARCHITECTURE §7.5](ARCHITECTURE.md#75-disk-io)).
- Two downloads never write paths that any volume would hold as one: their paths are compared folder by folder, ignoring letter case and Unicode form, so a download to `Album` while another owns `album` is numbered or refused as any clash is, also on a volume that tells them apart. A file already on disk is compared by its own volume's rule.
- OS origin marker applied with the origin URL (NFR-S6); private jobs record no URL. This is not built yet (see [TODO](TODO.md)): until it is, Bitwire sets no origin marker.
- **Accept:** no file exists at the final path at any point before
  verification; each conflict policy yields its documented result; the
  sanitizer fuzzer invariant holds (NFR-S5).

### F-4.3 Signature verification — `v1` · FR-I6

OpenPGP (against a user-managed keyring), minisign, and Sigstore signature
check when a signature URL is supplied or discovered; result shown alongside
checksum status.

- **Accept:** a valid signature shows `verified` with the signer; a tampered file fails the job with `signature_invalid`.

### F-4.4 Post-processing pipeline — `v0.2` · FR-I4, FR-I5

Ordered steps per job/rule, run after finalize; each step sees the previous
step's output path. A failing step fails the job and keeps the file.

| Built-in step  | Function                                                           |
| -------------- | ------------------------------------------------------------------ |
| `move`         | Move/rename using a template                                       |
| `extract`      | zip, tar (`.gz`, `.bz2`, `.xz`, `.zst`), 7z, RAR (1.5–5.x, multi-volume, password-protected); with size/ratio limits |
| `exec`         | Run a command with placeholders (argv, no shell); timeout; captured output |
| `notify`       | OS notification with actions (open, reveal)                        |
| `scan`         | OS scanner hand-off (FR-I5): Windows Attachment Manager (`IAttachmentExecute`), which invokes the registered antivirus; macOS relies on the quarantine attribute (Gatekeeper/XProtect on first open); elsewhere a user-configured command such as `clamdscan` |
| `merge`        | Joins stream segments (F-2.11, v0.3)                               |
| `plugin:<id>[/<name>]` | A plugin post-processor; runs per resource, per job, or once per batch as the plugin declares, with options from its `stepOptions` form |

**RAR.** Extraction uses RARLAB's UnRAR library, shipped as a separately
licensed component (see [ARCHITECTURE §15](ARCHITECTURE.md#15-build-and-release)).

- **Formats:** RAR 1.5 through RAR5, including solid archives and recovery
  records (damaged volumes are repaired from the recovery record when present).
- **Multi-volume:** `.partN.rar` and `.rar`/`.r00`… sets. The step starts on
  the first volume once every volume in the same job, or in the same batch
  (F-1.5), is `Complete`; a missing volume fails with `archive_incomplete` and
  names it.
- **Passwords:** taken in order from the job's `archive_passwords` option,
  then the matching rule's, then the global password list. All are stored
  through `CredentialPort`, never in the database. If none works the job fails
  with `archive_password`; after `job.update` adds a password, `job.retry`
  re-runs post-processing from the failed step without re-downloading.
- **After extraction:** volumes are kept, deleted, or moved to the trash per
  the step's `on_success` option (default: keep).

- **Accept:** a 3-step pipeline passes each output to the next; a zip bomb
  (ratio > 100:1 or > the configured size) fails with `post_process`; an EICAR
  test file fails with `scan_rejected` on Windows; a 5-volume encrypted RAR5
  set from one batch extracts with a password from the global list, and the
  same set with volume 3 removed fails with `archive_incomplete` naming
  `part3`.

---

## 5. Interfaces

### F-5.1 Desktop app — `MVP` · FR-U1

| View / element     | Contents                                                                      |
| ------------------ | ----------------------------------------------------------------------------- |
| Sidebar            | All, states, queues, categories, tags (v1); see [Sidebar](#sidebar)           |
| Job list           | Virtualized, sortable, configurable columns; see [Job list](#job-list)        |
| Status bar         | Total speed, active-job count, speed limit control, engine status             |
| Detail pane        | Overview, sources, connections, integrity, log, request; see [Detail pane](#detail-pane) |
| Add dialog         | URL(s), folder, name, queue, checksum, advanced; see [Add dialog](#add-dialog) |
| Tray / menu bar    | Speed, active jobs, pause all, speed limit, recent downloads; see [Tray and menu bar](#tray-and-menu-bar) |
| Settings           | General, appearance, notifications, downloads, connections, limits, proxies, browser integration, categories, privacy, plugins (v0.2+), advanced; see [Settings](#settings) |

- Light/dark/system themes; compact and comfortable densities. Defaults:
  system theme, comfortable density.
- First window is 1200 × 780 pt, centered on the primary display; minimum
  880 × 560 pt. Size, position, pane widths, and column layout persist
  across launches.
- Keyboard: `⌘/Ctrl+N` add, `Space` pause/resume, `Delete` remove, `⌘/Ctrl+F` search, `⌘/Ctrl+K` command palette.
- Accessibility per NFR-C3. On Linux the tray requires a StatusNotifierItem host.
- **Accept:** NFR-P6; every action in F-3.2 is reachable by keyboard alone;
  automated axe checks report zero violations; a 10,000-job list scrolls
  with no frame over 50 ms.

#### Welcome flow

The flow is built only in part: steps 3 (Browser integration), 4 (Startup) and 5 (Privacy) are not built yet, and until they are it shows without them.

Shown on first launch, before the main window's content. Every step has a
default and a **Skip**. A step's choices apply when **Continue** (or **Done**, on the last step) is pressed; **Skip** leaves its settings as they were when the step opened, **Back** returns without applying them, and **Skip setup** skips every remaining step, so on a first run each keeps its default. Re-runnable from Settings → General. Restoring every setting to its default leaves the flow finished; only a new data folder shows it again on its own.
It shows on the first launch with a new data folder; a data folder in which a download was ever added, or that holds a setting the person changed, a queue they created, or an installed plugin, or that the browser extension has connected to, when this version first opens it, counts as set up. Run again, it starts from the current values and changes only what is changed in it. Run setup again opens the flow in the main window; Settings stays open behind it and shows what the flow saved. However a re-run ends, the main window returns to the view, selection, and search it had. Pressed before the main window knows whether a first run is due, Run setup again waits; if a first run is due, it runs instead. While the main window is at Start failed, Run setup again opens nothing and shows "Restart the engine first, then run setup again." under it. If the flow can't be opened, "Bitwire couldn't open setup: {reason}." shows under it. A step with nothing to offer is left out, as the browser step is when no browser's extension can be installed yet.

| Step | Contents                                                                 | Default                      |
| ---- | ------------------------------------------------------------------------ | ---------------------------- |
| 1. Welcome | Product name, one-line description, **Get started**                | —                            |
| 2. Download folder | Folder picker; option to sort into category subfolders (F-3.3) | OS Downloads folder; sorting off |
| 3. Browser integration | Detected browsers, each with an install link to its extension store page and a status (installed, not installed, needs repair); a browser is listed only when its extension can be installed (in its store, or from Bitwire) | Nothing installed |
| 4. Startup | **Launch at login** toggle; explains that the engine keeps scheduled and active downloads running while the window is closed | Off |
| 5. Privacy | **Keep crash reports** switch, with a plain description of what a report holds and that nothing is sent (F-7.3) | Off |

Finishing the first run lands on the **All** view with its first-run empty state; finishing a re-run returns to the view the person was on. Every way the first run ends lands on **All**: **Done**, **Skip**, **Skip setup**, **Open Bitwire anyway**, and the flow closing because another window set it up. The one exception is a request made while the flow was open for a view or a download to show, which is carried out after the flow and so decides where the window lands; the add dialog opens over **All**.

While the engine has not said whether the data folder is set up, the window shows its skeleton, with the connection banner and status text as the window has them. When the answer cannot be read, or the engine stops first, the main window shows and the flow shows again at the next start. Once the main window shows it stays, even if the mark is cleared meanwhile. A mark that a variable, a flag or the policy fixes is final and the flow never writes it: fixed at the current version or above, there is no flow; fixed below it, the flow shows and **Done**, **Skip** and **Skip setup** close it for this run without writing the mark (a step's held choices are still written, in one write, without it). A settings answer without the mark counts as set up. If the mark is set from another window while the flow is open, the flow closes to the main window, nothing from the flow is saved, and a toast says "Bitwire was set up from another window, so setup closed."

If the engine refuses the last write (from **Continue**, **Done** or **Skip setup**) and the refusal is not about a field, the step stays and an alert shows "Bitwire couldn't save your setup: {reason}." with **Try again**, which sends what the step holds then, **Open Bitwire anyway**, which opens the main window and keeps nothing from the flow, and the line "Setup will show again the next time Bitwire starts." The alert stays, with **Try again** busy and keeping focus, until the retry has an answer; a second refusal is a new alert, which is announced. On a re-run the alert reads "Bitwire couldn't save your setup: {reason}." then "Your settings haven't changed.", with **Try again** and **Keep current settings**. Only a refusal about the download folder shows under the folder field, never in the alert, and focus moves to the field: that is an `invalid_input` with a folder `data.rule` (`notFound`, `notADirectory`, or `notWritable` reads "Choose a folder that exists and that Bitwire can save to."; `notAbsolute` reads "Enter a full folder path."). The window makes no check of its own for a full path: the engine decides, by the system it runs on, and an empty field reads "Enter a full folder path." Every other refusal, whatever its kind, raises the alert with the engine's own reason, with no setting key in it, even when the write holds the folder. (Settings → General words any other refusal of the folder as "Bitwire couldn't use that folder: {reason}.".) **Continue** and **Done** wait while a field holds text that fails its check, or the folder the engine refused, with the field's message showing, until the field is edited or another folder is chosen; clearing the folder field returns it to the folder in effect.

The selection and search survive a reconnect to the engine and a restart from Start failed; downloads that no longer exist drop out of the selection once the list loads. Each step shows "Step {n} of {m}" under its title. {m} counts the steps that are built. Focus moves to the step's title when it opens, and finishing moves focus to the main window. A request from the tray, a notification, or a shortcut made while the flow is open brings the flow forward and is carried out when it ends. This holds for the add dialog, a view or a download to show, the Settings shortcut (`⌘,` / `Ctrl+,`), the tray's **Settings…**, the macOS app menu's **Settings…**, and **Add download…** while the main window is hidden or minimized, which then opens as the main window's sheet, not in a window of its own. Requests that only choose a view (Settings…, a view, a download to show) collapse to the latest: when a new one arrives, any earlier one still held is dropped, and when the flow ends the window goes straight to where the person last asked, without flashing through each view in between. Requests that carry something, such as an add with its text or links, are never dropped and keep their place relative to each other. When the flow ends, the held requests run in the order they were made, with the superseded view requests removed.

Step texts: 1: "Welcome to Bitwire", "Downloads that resume, run on schedule, and keep going when the window is closed.", **Get started**, **Skip setup**. 2: "Where should downloads go?", with Settings → General's folder row and sorting switch. 4: "Start with your computer", with Settings' **Launch at login** switch and "Bitwire keeps scheduled and active downloads running while its window is closed."; a refused change shows "Bitwire couldn't change the login item: {reason}." under the switch, which goes back. Buttons **Back**, **Skip**, **Skip setup**, **Continue**, and **Done** on the last step.

- **Accept:** each step is completable by keyboard alone; choosing **Skip
  setup** on step 1 leaves every setting at the defaults above; the flow does
  not appear on the second launch.

#### Sidebar

Order and contents, top to bottom:

1. **All** — every job, including history.
2. **States** — each job appears in exactly one, mapped from the engine
   state ([ARCHITECTURE §5](ARCHITECTURE.md#5-domain-model)):

   | Sidebar state | Engine states                                                  |
   | ------------- | -------------------------------------------------------------- |
   | Downloading   | `Starting`, `Resolving`, `Active`, `Verifying`, `PostProcessing` |
   | Queued        | `Queued`                                                       |
   | Waiting       | `Waiting`                                                      |
   | Paused        | `Paused`                                                       |
   | Completed     | `Complete`                                                     |
   | Failed        | `Failed`                                                       |

3. **Queues** — Default queue, then user queues in user order. Managed
   here, not in Settings: **+** beside the heading creates a queue; a
   queue's context menu has **Edit…** (sheet: name, concurrency, speed
   limit, folder), **Pause**, **Resume**, **Delete…** (confirmation; jobs
   move to the Default queue, F-3.1). The Default queue cannot be deleted.

   | Detail | Behavior |
   | --- | --- |
   | Menu | Right-click, `Shift+F10`, or the Menu key on a queue. **Pause** or **Resume**, whichever applies; **Delete…** is hidden for the Default queue. Nothing opens while the engine is disconnected. A paused queue shows the paused icon, with "Paused" as its count's tooltip. This is not built yet: until it is, a paused queue looks like any other, and only its menu says **Resume** |
   | Sheet | Titled "New queue" or "Edit queue". Fields: **Name** (spaces at either end trimmed; 1–64 characters, unlike any other queue's name ignoring case: "Enter a name." (also for only spaces), "Use at most 64 characters.", "A queue named {name} already exists.", {name} being the existing queue's name as the sidebar shows it); **Downloads at once** (stepper 1–32, "Enter a whole number from 1 to 32."; 3 for a new queue, as the Default queue starts with); **Folder** (path and **Choose…**, the system's folder picker at the current folder or the default folder; blank uses the default folder, "Enter a full folder path." otherwise; the engine refuses a folder that is not a full path with `data.field` `directory` and `data.rule` `notAbsolute`, which reads the same under the field, and the words of any folder refusal come from its rule as in Settings → General (the engine checks a queue's folder for being a full path alone: a folder that doesn't exist or can't be written to is not refused for a queue yet, and the picker opens where the system chooses); **Speed limit** (switch, number, and KB/s or MB/s; off for a new queue, which reads "No limit", and "Shared by every download in this queue." while on; a number that is not a speed: "Enter a speed from 1 KB/s to 100 GB/s." or "Enter a speed such as 5 or 500k." (see Settings → Limits); turning the switch on starts the number at 1; a limit of 1 MB/s or more that is whole KB/s reads in MB/s, any other in KB/s; sent in bytes per second, and `null` when switched off). A field's message shows once its value is changed. **Save** is disabled while a field is invalid; `Enter` in a field saves, `Esc` cancels. An engine refusal shows as an inline alert at the top of the sheet, "Bitwire couldn't save the queue: {reason}.", and the sheet stays open; when the engine refuses the queue's `downloadLimit`, the window's wording for that refusal shows under the **Speed limit** field instead, until the limit changes |
   | Order | User queues drag to a new place among themselves, or move one place with `Alt+↑` / `Alt+↓` on the focused queue; a line marks where a dragged queue lands. The Default queue stays first and does not move. The order is kept by the engine (`queue.move`) |
   | Failures | Pause, resume, delete, or move refused by the engine: toast "Bitwire couldn't {pause, resume, delete, move} the queue {name}: {reason}" |
   | Focus | After the sheet or the delete question closes, focus returns to the queue (to **+** after a new queue; to the Default queue after a delete) |
4. **Categories** — built-in and user categories (F-3.3).

   | Detail | Behavior |
   | --- | --- |
   | Items | Every category, empty or not, each with its count: the built-in ones in the order `categories.builtin` holds them (F-3.3's table until the person changes it: Documents, Archives, Audio, Video, Images, Programs, Disk images, Other), then the person's in their order in `categories.user`. Until the settings have been read the built-in ones show as the table words them |
   | Names | The name each category's setting holds, a built-in one's too: the folder is named after it (F-3.3). One list, read from the settings, gives the sidebar, the Filter popover's Category control, the palette's **Go to** rows, and the list's title their names, so a rename shows in all four at once. Rows are told apart by id, so a person's category may take the name a built-in one had |
   | Icons | One icon for each built-in category (DESIGN "Iconography"), and a folder for each of the person's |
   | Counts | The engine counts the jobs by their `category` (**Counts**, below); a job whose category was removed counts in no item until the engine hands it the category the rules give |
   | Selection | A category's view is `category:{id}` and holds the jobs of that category; the query and the filters narrow it as they narrow a state or queue view, except that the view is the category, so choosing it clears a category filter and the Filter popover has no Category control there. The group has no menu, no **+**, and no drag, as the person's categories are managed in Settings; it does not collapse, as no group does |
   | Keys | As the other groups: `↑`/`↓`, `Home` and `End` move focus through every item, and the arrow after the last queue goes to the first category; `Enter` or `Space` chooses |
   | Live | The categories are read from `settings.get` (`categories.builtin` and `categories.user`), follow `settings.changed`, are read again on `events.resync`, and after a failed read in 1 s, then 2 s, doubling up to 30 s, as the Log tab does, so an added, renamed, reordered, or removed category shows at once. A read that began before a change never replaces it, and a change no newer than the last one seen is ignored. A selected category that is removed falls back to All, as a removed queue's view does; a built-in category cannot be removed |
5. **Tags** — from v1.

Each item shows a live count, and its name as a tooltip, as a long name is cut
short with an ellipsis.

**Counts:** the numbers are the engine's, from one `job.counts` read
(ARCHITECTURE §9.2) that gives every count at once: **All** is every job,
history included; a state's is the jobs in the engine states of its group
(the table above), so each job counts once in a state; a queue's and a
category's are the jobs in it, a queue or category with none showing 0. They
count every job whatever the search or the filters say, so a search changes
the count beside the view's name ("12 of 1,284") and no sidebar number. They
are read when the window opens, and again after the events that change
one (ARCHITECTURE §9.4): `job.added` and `job.removed`; `job.updated` only
when its `hasMoved` is true, as it is not for a reorder or a rename that
keeps the category, and is when the first probe's media type or suggested
name sorts the job into another category; `job.state` only when the sidebar group of its
`previous` is not the group of the job's state now, as a job going from
Starting to Active stays in Downloading; and `events.resync` and the
engine's return. The read waits until those events pause for 150 ms, and
at the latest 1 s after the first of them; until
the first read comes an item shows no number, and a read that fails shows
the last numbers and is tried again after 1 s, then 2 s, doubling up to
30 s; while reads fail, the window shows "Bitwire couldn't load your download
counts: {reason}." above the list, and it goes as soon as a read answers. Every
banner about a failed load in the main window goes in the same way when a read
of what it names answers. When several loads fail, the banner shows one at a
time, in this order: downloads, queues, categories, history, counts. Each of
those loads, after a failed read, is read again after 1 s, then 2 s, doubling
up to 30 s, and when the engine connection returns, until it answers. A
count the engine gives for a queue or category the window does not
list counts in no item. The selection at launch is the last view
used; on first launch it is **All**. With nothing selected in the job list,
the detail pane is hidden.

#### Empty states

Every view has an empty state: an icon, one line saying why it is empty,
and at most two actions.

| View                    | Message                                    | Actions                                       |
| ----------------------- | ------------------------------------------ | --------------------------------------------- |
| All (no jobs ever)      | No downloads yet                           | **Add download** (`⌘/Ctrl+N`); **Set up browser integration**; hint: paste a URL anywhere with `⌘/Ctrl+V` |
| All (history cleared)   | No downloads                               | **Add download**                              |
| Downloading             | Nothing downloading                        | **Resume all** when paused jobs exist         |
| Queued                  | Queue is empty                             | —                                             |
| Waiting                 | No downloads waiting to retry              | —                                             |
| Paused                  | No paused downloads                        | —                                             |
| Completed               | No completed downloads                     | Retention note when a policy is set (F-3.4)   |
| Failed                  | No failed downloads                        | —                                             |
| A queue                 | No downloads in this queue                 | **Add download** to this queue                |
| A category              | No downloads in this category              | —                                             |
| Search / filter         | No results for "…"; "No results with these filters" | **Clear search**, **Clear filters**  |

The **Add download** button shows its shortcut, `⌘N` or `Ctrl+N`. The paste
hint reads "Or paste a URL anywhere with ⌘V." (`Ctrl+V` off macOS). "No jobs
ever" comes from the engine (`engine.status` `hasHadJobs`): any job added,
even if since removed, makes All read "No downloads". All shows no empty state
until the engine has answered; if it cannot, the list's banner says
"Bitwire couldn't load your download history: {reason}", and the read is tried
again after 1 s, then 2 s, doubling up to 30 s.

The list reads every job a page at a time, following each page's cursor,
on opening and again when the engine asks for a fresh read
(`events.resync`). If a read fails, the list keeps what it shows and its
banner says "Bitwire couldn't load your downloads: {reason}"; the read is
tried again after 1 s, then 2 s, doubling up to 30 s, and at once when the
engine connection returns, and the banner goes with the read that answers.
Changes the engine reports meanwhile are applied on top of that read.

#### Engine connection

The window never waits on the engine to draw. States, shown in the status
bar and, when blocking, as a banner above the job list:

| Situation                       | What the user sees                                                                  | Behavior |
| ------------------------------- | ----------------------------------------------------------------------------------- | -------- |
| Connecting, < 300 ms            | Nothing beyond the window with an empty job list skeleton                           | Start the engine if absent |
| Connecting, ≥ 300 ms            | Banner: "Starting engine…" with a progress indicator                                | Keep waiting |
| Connecting, ≥ 10 s              | Banner: "The engine is taking longer than usual." **Restart engine**, **View log**  | Keep waiting |
| Start failed                    | Full-window error: cause in one sentence (database locked by another process, migration failed, data directory not writable, …), **Restart engine**, **View log**, **Save diagnostics…** (the Export diagnostics sheet), and the cause's action below | No automatic retry |
| Engine stopped mid-session      | Banner: "Engine stopped. Reconnecting…" with **Restart engine**; job list keeps its last data, dimmed; job actions disabled | Restart after 1 s, 2 s, 4 s; after 3 failures in a row, a start that fails or a session that ends within 60 s of connecting, show **Start failed**. A session that stays connected for 60 s starts the count again, as does the person's own **Restart engine** or **Start with default settings**; Start failed itself does not. **Restart engine** pressed during the shell's automatic restart resets the count to 0 and joins that restart, starting no second one; pressed during the person's own restart, from any window, it does nothing. |
| Reconnected                     | Banner clears; status bar shows connected                                           | Jobs resume per F-2.2 |

**View log** and **Save diagnostics…** are not built yet (#638 for the log, #502 for diagnostics): until they are, the slow-start banner shows only **Restart engine**, and the Start failed screen shows the cause, **Restart engine**, and the cause's own action.

A reconnect to the engine, or a restart from Start failed, keeps everything the person was doing: what they typed or chose in a dialog, window or Settings, the list's scroll, sort, filter, search and selection, and an open detail pane; what the engine said is asked again. After a restart from Start failed, an open confirmation closes, since its question may no longer hold, and one held while the engine was asked first shows the text for an action whose outcome is unknown (F-5.1, feedback rules). A menu, select or popover that was open stays closed, and focus returns to the control that opened it (P-145). The unknown-outcome toast of a job removal that was showing, or waiting for room, when Start failed appeared shows again once, for its full five seconds, when the main view returns; one whose five seconds had run out is not repeated.

**Restart engine** runs, in order: `engine.shutdown`; after 5 s, SIGTERM
(Windows: `TerminateProcess`) to the process holding `engine.lock`; after 5
more seconds, SIGKILL; then a fresh start and reconnect. Downloads resume
from their last checkpoint. Progress shows in the banner as "Restarting
engine…". A clean stop removes `rpc.token`, `rpc.capture.token` and
`rpc.endpoint`. When `rpc.token` or `rpc.endpoint` is refused (a link, not a
regular file, or open to others) and no process holds `engine.lock`, the
fresh start goes ahead and the engine's start replaces both. While an engine holds the lock, the refusal stands as Start
failed. Bitwire itself never removes either file. Each press makes one try.

| Place | Control | When |
| --- | --- | --- |
| Start failed screen | **Restart engine** | Always |
| Main window banner | **Restart engine** | At "taking longer than usual", and after a mid-session crash |
| Settings window alert | **Restart engine** | While disconnected |
| Tray menu | **Restart engine**, under the status line | While the icon is Disconnected |
| Settings → Advanced | **Restart engine** | Always |
| CLI | `bitwire engine restart` | Always |

The Start failed screen adds one action for the cause the engine reports:

| Cause | Action |
| --- | --- |
| Invalid configuration | **Start with default settings**: renames `config.toml` to `config.toml.broken-{date}` and starts; then a toast "Started with default settings. Your previous settings were saved as {file}." with **Reveal**. A press of **Start with default settings** that arrives after another window has started the engine does nothing to `config.toml`. The window joins the running engine, as a reconnect does, the Start failed screen goes, and a toast says "Bitwire's engine was started from another window, so your settings were kept." with no action (P-148). Pressed after a newer refusal came, it does nothing, and the screen shows the newer refusal ([ARCHITECTURE §12.4](ARCHITECTURE.md#124-configuration)) |
| Settings file, or its folder, others can change (exit status 83, marked `target: config`) | "Bitwire didn't start because other people on this computer can change its settings file, {path}. Have its permissions set so only your account can change it, or start with default settings.", or for the folder "… can change the folder of its settings file, {path}. …" (P-136), with **Start with default settings** as for an invalid configuration ([ARCHITECTURE §12.4](ARCHITECTURE.md#124-configuration)) |
| The program at the engine's endpoint is another user's | "Bitwire didn't connect to its engine because the program answering at {address} belongs to another user of this computer, so Bitwire sent it nothing. If another user is running Bitwire, ask them to quit it; otherwise, ask whoever manages this computer." (P-136); nothing is sent to it, and the screen keeps its usual actions |
| Migration failed or database corrupt | **Restore backup** (`bitwired --restore-backup`); shown only when a `bitwire.db.pre-<schema>` backup exists. This is not built yet (#319): until it is, the screen shows the cause and **Restart engine** only, and Bitwire can't restore a backup. |
| Database newer than this engine | Message "This version is older than your data. Update Bitwire." with **Check for updates**; no restart offered |
| Managed policy cannot be applied (exit status 79) | Message "Your organization's policy for Bitwire can't be applied: {reason}. Contact your administrator.", the reason naming the policy file or registry key and the setting at fault (for a file, its line and column), never what the setting holds; **Restart engine** reads the policy again once an administrator has fixed it |
| Data folder another user's, not private, or one others can change (exit status 80 to 83), as the engine finds it or as the app's own check before it reads the folder does | The sentence for the cause from F-7.3's list, naming the data folder ([ARCHITECTURE §9.1](ARCHITECTURE.md#91-transport)) |
| The engine keeps stopping: the third failure in a row is a session that ended within 60 s of connecting | "Bitwire's engine stopped soon after it started, three times in a row, so Bitwire has stopped restarting it.", and with a crash report saved for its last run, "A crash report was saved on this computer."; under it a detail line, "Last stop: exit code {code}" or "Last stop: signal {name}" ({name} as the system names it, for example SIGSEGV), left out when the shell did not start that engine (P-152); the screen keeps its usual actions |
| Data folder not writable | **Reveal data folder** |
| Engine binary missing or corrupt | **Reinstall Bitwire** (opens the download page) |

On the older-than-your-data screen the message is the heading and there is
no restart, since only an update helps. **Check for updates** shows its
result under the message as **Check now** does, and a found update replaces
the button with **Restart to update**.

After 3 failed restarts in a row the screen adds **Report a problem**. It opens the project's new-issue page, with nothing about the person in its link, for them to attach the file **Save diagnostics…** makes. This is not built yet: until it is, the Start failed screen has no **Report a problem**.

- **Accept:** with the engine binary made to exit at startup, the
  Start failed screen appears within 5 s of three failures; killing the
  engine mid-download shows the banner within 1 s and the download resumes
  after reconnecting with no user action.

#### Status bar

Left to right: total download speed (and upload when seeding), active-job
count, speed limit control, engine status. Clicking the speed limit control
opens a popover with **Unlimited**, the presets from Settings → Limits, and a
custom value; the change applies within 1 s (F-2.4).

Details the paragraph leaves open. The control reads "Speed limit: 5 MB/s" or
"Speed limit: Unlimited" and is disabled while the engine is away. The popover
lists **Unlimited** and the presets as one choice among several, the one in
effect checked, with the arrow keys moving between them; below them a
**Custom** field takes a number and KB/s or MB/s, as the tray's **Custom…**
window does, and **Set limit** (or Enter) applies it. A choice closes the
popover. When the engine refuses a preset, a toast says why; when it refuses
the custom value, the popover stays open and the reason shows under the field,
or as a message when the refusal is not about the value; a refusal is worded as
under "Refused speed limits". The control follows `engine.limits`.
Of the status bar's other parts only the speed limit control is built yet.

#### Feedback components

Every message in the app uses one of these. Screens name the component,
position, text, and action for each message.

| Component | Placement | Lifetime | Accessibility | Use for |
| --- | --- | --- | --- | --- |
| Field message | Directly under one input, 12 pt, severity color | While the condition holds | `aria-describedby` on the field; errors set `aria-invalid` and are `role="alert"` | One field's value |
| Row status | Status column of a list row and a second line under the row's name | While the condition holds | Part of the row's accessible name | One item in a list |
| Inline alert | Full-width box inside the surface it concerns: icon, text, at most one action; never overlays content | While the condition holds; not dismissible | `role="alert"` for errors, `role="status"` for warnings and info | The whole dialog or view |
| Toast | Bottom-center of the main window; at most 3 stacked. A toast with no action never pushes out one with an action: it waits for room, at most 3 waiting, and when a fourth would wait the oldest waiting one is dropped. | 5 s, paused while hovered or focused; at most one action | `role="status"` | Confirming an action whose result is not on screen |
| OS notification | System notification center | System-managed | System | Events while the window is hidden or unfocused |

- A surface's own content never reports through a toast or OS notification.
- Modal alert dialogs are reserved for destructive confirmations (Cancel,
  Remove with the delete-file question, F-3.2).
- An action whose outcome is unknown, because the connection to the engine
  closed before the engine answered (the shell marks its rejection
  `outcome: "unknown"`, [ARCHITECTURE §10.1](ARCHITECTURE.md#101-desktop-tauri-2)),
  shows where that action's failure would show (toast or inline), in the
  warning style, never as a failure, and with no retry button: a retry could
  repeat an action that happened. By kind:
  - Add: "Bitwire lost its connection to the engine before hearing back, so
    {n} downloads may or may not have been added. Check the list once it
    reconnects, before adding them again." For one: "…so {name} may or may
    not have been added. …"; for one whose name is not known, "1 download".
  - Job action: "Bitwire lost its connection to the engine before hearing
    back, so {name} may or may not have been {paused / resumed / removed /
    moved / retried / re-downloaded}. Check it once Bitwire
    reconnects." For several: "{n} downloads may or may not have been
    {verb}." A move or removal sent in runs counts in {n} only the run that
    was lost; the runs never sent are told in the same toast, "{m} more
    weren't {verb}." ("1 more wasn't {verb}." for one), and the runs already
    done are not counted.
  - Settings change: "Bitwire lost its connection to the engine before
    hearing back, so {setting} may or may not have been saved. Check it once
    Bitwire reconnects." {setting} is the row's label; the row then shows what
    the engine reports after it reconnects.
  - A welcome step's write: "Bitwire lost its connection to the engine before
    hearing back, so the choices on the {step} step may or may not have been
    saved. Check them once Bitwire reconnects." {step} is the step's title as
    this document names the steps ("Download folder", "Browser integration",
    "Startup", "Privacy"); the alert keeps
    **Try again** and never says the settings haven't changed.
  - Queue Delete, in the question, as a warning: "Bitwire lost its
    connection to the engine before hearing back, so the queue {name} may or
    may not have been deleted. Check it once Bitwire reconnects."
  - Restore defaults, in the question, as a warning: "Bitwire lost its
    connection to the engine before hearing back, so the defaults for
    {section} may or may not have been restored. Check them once Bitwire
    reconnects."
  - Anything else, Reset all settings among them:
    "Bitwire lost its connection to the engine before hearing back, so it
    can't tell whether that worked. Check once it reconnects."
- A call the shell never sent, because the connection had already closed or
  the write failed, is a failure the window states as one: it was not done.
- Restart engine whose stop fails leaves the engine running and the window as
  it was, with a toast where Restart was pressed: "Bitwire couldn't restart
  the engine: {reason}. It's still running."

**Engine errors.** A refused call reaches the window as the engine's code,
message, and data ([ARCHITECTURE §9.3](ARCHITECTURE.md#93-errors)), never as
one line of text. The message is the reason alone; the kind of refusal is in
the code and data.

- Where a screen gives the wording for a case, the window builds that
  sentence from the code and data alone, never from the message: the add
  dialog's failed probe (an HTTP status, a host that did not resolve, an
  untrusted certificate), an add or a failed job the credential store
  refused (`credentials_unavailable`, `credentials_unreadable`), a refused
  request option (from `data.field` and `data.path`: which option, and for
  headers which row and whether its name or its value), the edit sheet's
  taken name and unwritable folder, and the job list's refused search (from
  `data.queryLimit`). The engine never sends a request option's
  value, nor the rule it broke, so the sentence says where, and what the
  option may hold. A kind the window has no words for shows the engine's
  message.
- Refused speed limits are worded the same way (Settings → Limits, "Refused
  speed limits").
- Everywhere else, `{reason}` and "the engine's reason" are the engine's
  message exactly as sent: no letter changes case and nothing is cut from it.
  A template that ends in "{reason}." adds no second period to a reason that
  already ends in one.
- A call that never got the engine's answer is worded by the window:
  "Bitwire isn't connected to the engine." when no session is open, "The
  engine connection closed: {cause}." when it closed during the call, and
  "The engine's reply made no sense: {cause}." for a reply that is not valid,
  and "This is too much to send to the engine at once: {size}, more than the
  {limit} it takes." for a call larger than one message (16 MiB), which the
  shell refuses before sending it, the connection kept; sizes are MiB to one
  decimal.
  An empty message reads "The engine gave no reason."

#### Job list

**Header**, above the list:

| Element | Placement | Behavior |
| --- | --- | --- |
| View title | Left | Sidebar item name and job count in secondary text: "All · 1,284" |
| Search field | Right, 240 pt | `⌘/Ctrl+F` focuses; matches name, URL, host (F-3.4) 150 ms after the last keystroke; `Esc` clears the text, then leaves for the list; `↓` and `Enter` leave for the list |
| **Filter** button | Right of search | Popover with the F-3.4 filters: state, queue, category, date added, size; label shows the active count ("Filter · 2"). The category filter is not shown in a category view |
| **Add** button (`+`) | Far right | Opens the add dialog |

**Search** (the field and what it shows):

- The field's placeholder is "Search". While empty it shows its shortcut
  (`⌘F` or `Ctrl+F`) at its right end; once it holds text that is a **×**
  button, "Clear search field", which empties the field and keeps the focus
  in it. `⌘/Ctrl+F` focuses the field and selects its text, from anywhere in
  the window and not while a sheet or dialog is open; a popover, the Filter
  popover and the status bar's, is not one, so the shortcut works with one
  open (and so does `⌘/Ctrl+K`). The key is found by its place on the
  keyboard, so a layout of another script has it too.
- `Esc` in a field that holds text clears it and keeps the focus. `Esc` in an
  empty field, `↓`, and `Enter` go on to the list, selecting its first row
  when nothing is selected, so the list's keys (selection and keyboard,
  context menu, detail pane) work on the results as on the whole list. While
  an input method composes, those keys are its own and the field leaves them
  alone. When the first rows of the search have not come yet, the field
  waits for them and then goes on; the wait ends if the text changes or the
  focus leaves the field.
- The text is trimmed and sent as the `job.list` `query`, which the engine
  alone interprets (F-3.4); a text that is empty after trimming, or holds
  only characters that draw nothing (a zero-width space), is no query and
  shows the whole list at once.
- The list shows only the jobs of the sidebar view that the query found, in
  the list's order, and the rows only ever belong to the field's text: from
  the keystroke that changes it until the first page of its answer comes
  (also when the window has just reconnected), the list is empty and says
  "Searching…". Selection, select-all, **Delete**, the context menu, and the
  bulk actions therefore act on matches alone. The field's text stays across
  views and across the engine's restarts.
- Reading: the query is read once the typing has paused for 150 ms, and at
  the latest 1 s after the first keystroke or event of a run, so steady
  events cannot starve it. The answer is read a page at a time and each page
  shows as it arrives: the first rows show after one read of a page once the
  pause is over (the UI's latency target), and until the last page is in the
  count says "still reading", the field's icon pulses, and the grid is marked
  busy. A query that is superseded, or a read the engine's going away cuts
  off, stops at its next page boundary. The field's text, when it changes,
  starts a new answer and drops what the old one read.
- Events keep the answer current without reading all of it (ARCHITECTURE
  §9.2). A removed job leaves the matches with no read. A job's state change
  reads nothing: the query matches name, URL, and host only. An update (or a
  state change that carries one) that changes a job's name or input reads
  the second the job was added in, to see whether it matches now. An added
  job reads the jobs added since it, which join the matches. Lost events
  (`events.resync`), the engine's return, and more than eight renamed jobs
  at once read the whole answer again; while that is read the rows already
  shown stay until the last page replaces them. Progress reads nothing.
  Rows shown stay current from events as always.
- A read that fails shows "Bitwire couldn't search your downloads: {reason}"
  in a banner. If the query had results they stay, and the banner says "The
  list shows the results from before."; if not, the list says "Nothing is
  listed because the search did not finish. It is tried again on its own.",
  never "No results". It is tried again after 1 s, then 2 s, doubling up to
  30 s, and events during that wait do not shorten it. While the engine is
  away nothing is read and the list keeps its last rows, dimmed; the search
  is read in full when it returns.
- The count beside the view's name reads "12 of 1,284": the matches in the
  view, against all of its jobs; a selected job kept on screen after it
  stopped matching is not counted. While the answer is not in, the count is
  the view's jobs alone.
- A polite live region says "{n} results", "1 result", or "No results" once
  the answer is read; a refusal keeps its alert.
- A new query starts with nothing selected. Clearing the search keeps the
  selection. Rows cannot be dragged or moved by key while the list is
  searched.
- A query the engine refuses for its length (16 words or 1 KiB, F-3.4) shows
  where the list was, with **Clear search**, "That search has too many
  words. A search uses at most 16 words." or "That search is too long. A
  search holds at most 1,024 bytes of text.", built from `data.queryLimit`.
  The field is marked invalid until the text changes, and the query is not
  sent again for an event or the engine's return, only when its text
  changes. The count then reads the view's jobs alone.
- A search that finds nothing shows "No results for "{query}"" with
  **Clear search**, which empties the field and puts the focus in it
  (Empty states).

**Filter** (the button and its popover):

- The button reads "Filter", and "Filter · {n}" with `n` filters in force:
  state, queue, category, date added, and size count one each, however many of their
  values are set; a filter whose text is wrong (below) does not count, and
  the button takes the accent tint while any is in force. Its popover is the
  app's popover, opening below the button from its right edge, by click,
  `Enter`, or `Space`: focus moves into it, `Tab` goes through its fields,
  and `Esc` closes it and returns focus to the button. Filters apply as they
  are set, with no Apply button and no wait: the list changes with the edit.
- Fields, in order. **State**: a checkbox for each state the sidebar lists,
  where Downloading stands for every state of a running job; none ticked is
  no filter. **Queue**: a select of "Any queue" and each queue, shown only
  while queues are listed; a queue that goes away leaves the filter.
  **Category**: a select of "Any category", the built-in categories, and the
  person's, by the names the sidebar shows; one category's jobs, by its id
  (F-3.3); a category of the person's that is removed leaves the filter. **Date
  added**: **From** and **To**, date fields, whole days in the person's time
  zone, both included; one alone is open on the other side. **Size**: **At
  least** and **At most**, each an amount (digits with a point or a comma
  for the decimals, ".5" and "5." too, and spaces around it), with one unit, KB, MB, or GB, in
  the base of the Size column; both included, and a job of unknown size is
  outside any size bound (ARCHITECTURE §9.2).
- Text that is wrong shows a message under its field and applies nothing of
  that field until it is right: "Enter dates as year, month, and day.",
  "Enter a year with four digits, from 1000 to 9999." (a month that is not
  1 to 12, and a day the month does not have, are the first of these),
  "The first date is after the last.", "Enter a number, such as 5 or 1.5.",
  or "The smallest size is larger than the largest.". The message is a live
  region, so it is announced as it appears, and the input that is wrong is
  marked invalid and described by it; of a range that runs backwards both
  inputs are wrong. The engine is never sent a value it would refuse.
- **Clear** empties every field and is disabled while they are empty; it puts
  the focus in the first field, as it cannot keep it. The
  fields stay across views (but see the State and Category groups below) and across the engine's restarts, as the search
  text does, and are not kept when the app closes.
- The State group is not shown in a sidebar view that is itself one state
  (Downloading, Queued, Waiting, Paused, Completed, or Failed): its jobs are
  of that state alone, so a state filter could only keep them all or none. The
  Category group is not shown in a category view for the same reason. Choosing
  such a view clears the filter it has no control for, so no filter applies
  unseen: a state filter leaves when a state view is chosen, and a category
  filter when a category view is chosen. Every other filter stays, and both
  come back to be set again in All or a queue view.
- The list shows the jobs of the sidebar view that the query and the filters
  all let through, so a filter narrows a view and never widens it: a queue
  filter inside another queue's view lists nothing. The client applies the
  filters itself, to each job it knows, and never asks the engine for them
  (ARCHITECTURE §9.2): a filter edit reads nothing and the list changes with
  it, with no "Searching…" and no "still reading" until a query reads. With a
  query the engine is asked for the query alone, and a job is listed when the
  view, the query's matches, and the filters all hold. The count reads "12 of
  1,284" as for a search.
- The filters copy the engine's `job.list` conditions. A job passes the
  state filter when its state is one the ticked groups stand for, and the
  queue filter when its queue is the one chosen. Its time added is in the
  first day from the start of **From**, up to but not including the day
  after **To** (the engine's `addedSince` is inclusive, `addedBefore`
  exclusive). A job whose total
  size is not known is outside a size bound, whichever bound is set and
  whatever its value, 0 included (ARCHITECTURE §9.2). The days are read in
  the time zone of the moment the list is checked, which is each event and
  each edit, so a change of zone while the app is open shows at the next one.
- Events keep the list current from what they carry, with no read: a job
  whose state, queue, or total size changes, from an update or from
  progress, enters or leaves the list at once. Reads belong to the query
  alone, as in **Search**. A date filter never changes for an event: a job's
  time added does not change.
- Nothing listed with filters on says "No results with these filters", or
  "No results for "{query}" with these filters" beside a query, with **Clear
  filters** and, beside a query, **Clear search**. **Clear filters** empties
  the fields and puts the focus in the search field.

**Columns:**

| Column | Default | Format | Unknown or idle |
| --- | --- | --- | --- |
| Name | Shown; cannot be hidden | File-type icon, file name truncated in the middle to keep the extension; lock icon for private jobs | — |
| Size | Shown | Total size in the OS convention (decimal on macOS, binary on Windows and Linux) | "—" |
| Progress | Shown | 4 pt bar and percentage; during `Verifying` and `PostProcessing` the bar tracks that step and the label names it ("Verifying 63%") | Size unknown: indeterminate bar and bytes so far ("312 MB") |
| Speed | Shown | "12.4 MB/s" | Blank when not downloading |
| ETA | Shown | "<1 min", "3 min", "1 h 12 min", "2 d 4 h" | "—" |
| State | Shown | Icon, sidebar state label, and detail when present: "Waiting · retry in 30 s", "Paused · disk full", "Failed · 404 Not Found", "Extracting"; a failure the credential store caused reads "Failed · keychain unavailable" or "Failed · saved cookies unreadable"; a sign-in "Failed · sign-in needed" (`sign_in_needed`), "Failed · sign-in not sent" (`sign_in_not_sent`), "Failed · sign-in refused" (`sign_in_rejected`), or "Failed · proxy sign-in needed" (`proxy_sign_in_needed`); "Failed · problem in Bitwire" (`internal`); "Failed · no free name" (`names_exhausted`); "Failed · certificate withdrawn" (`revoked_certificate`), "Failed · certificate status unknown" (`revocation_unknown`) | — |
| Added | Shown | Relative within 24 h ("12 min ago"), otherwise localized date; absolute time in a tooltip | — |
| Connections | Hidden | Active connection count | Blank when not downloading |
| Checksum | Hidden | "Mismatch" in the error color, "Unverified" muted, or "Verified" (F-4.1); sorts mismatches first | Blank without a checksum the engine computes |
| Plugin columns | Hidden | Per the plugin's ui-schema document | — |

- Header context menu (right-click, `Shift+F10`, or the Menu key on a
  header) lists every column as a switch in default order, then **Reset
  columns**. Name is on and cannot be switched off. **Reset columns** restores
  the default order, widths, and shown columns of the current view only.
  Headers drag to reorder and resize. Layout, including which columns are
  hidden, persists per sidebar view; a column hidden and shown again returns
  to its place and width. The switches keep the menu open so several columns
  can change at once; `Esc` or **Reset columns** closes it.
- When the list is too narrow for every shown column, Added goes first, then
  ETA, Size, Speed, Checksum, and Connections; Name, Progress, and State
  always stay: as the list narrows further, Name is cut first, then Progress
  shows its bar alone, then State's detail is cut; the state's icon and
  label are always shown in full.
- Connections counts the connections open now, from `job.progress`, so it
  follows the 4 Hz refresh; those waiting out a retry backoff are not open.
- Row height: 36 pt comfortable, 28 pt compact.

**Sorting and order:**

- Default order: queue position in queue views (the only order that allows
  drag to reorder); Added, newest first, in every other view.
- Queue position is one sequence across every job, finished and failed ones
  included: a job keeps its number when it finishes or fails, and a new job
  takes the next one. A queue view is that sequence filtered to the queue,
  so it keeps the jobs' relative order, and sorting by position in All, or
  across several queues, interleaves the queues and does not group finished
  jobs after queued ones. A reorder renumbers every job below the move
  point.
- Clicking a header sorts ascending, again descending, a third time returns
  to the default. While a column sort is active, drag to reorder is off and
  rows show no drag handle.
- Rows move by the grip at the start of the Name cell, shown on hover and on
  selected rows. Dragging a selected row moves every selected row, kept in
  their order and gathered at the drop point; dragging an unselected row
  moves it alone. A line marks where they land; the list scrolls when the
  pointer nears its top or bottom edge; `Esc` cancels. `Alt+↑` / `Alt+↓`
  moves the selected rows one place. Neither works while the engine is
  disconnected. A refused move shows the toast "Bitwire couldn't move
  {the download | n downloads}: {reason}".
- Sorting by Speed, ETA, or Progress orders rows once, when the header is
  clicked; live values do not move rows. Clicking the header again re-sorts.
- The engine sorts by Added, Name, Size, State, and Checksum, the values
  it stores, and by queue position, a queue view's default order
  (`job.list` `sort`, ARCHITECTURE §9.2). Progress, Speed, ETA, and Connections change live and only the
  window holds them, so it orders those itself, and that order covers only
  the rows it has loaded. Name ignores case and accents, folded as search
  words are (F-3.4), then compares by code point. State goes by where the
  state comes in a job's life: Queued, Starting, Resolving, Active,
  Waiting, Paused, Verifying, Post-processing, Failed, Complete. Checksum
  puts a mismatch first, then unverified, then verified, then jobs without
  a checksum; a piece checksum of a job that stopped checking
  `Content-Digest` is left out, as the column leaves it out, and a checksum
  in an algorithm no verifier computes counts as unverified, as the store
  cannot know the verifiers. An unknown size comes before every known one.
  Rows that tie go by id, and descending is the exact reverse of
  ascending, ties included.
- A list read a page at a time goes on from the last row's sort key, not
  its position: a job whose key changes between two pages (renamed, a new
  state or size, or a reorder, which gives every job below the move point
  a new queue position) shows where its new key falls on a later page, or
  not at all if that place was already read, and can show twice when its
  key moves past the cursor; the window keys rows by id, so it shows a job
  once.
- A row whose job leaves the current view (finishes while viewing
  Downloading) is removed, unless selected; a selected row stays, dimmed,
  until deselected.

**Selection and keyboard:**

| Input | Effect |
| --- | --- |
| Click | Select one row |
| `⌘/Ctrl`+click, `Shift`+click, `⌘/Ctrl+A` | Toggle, range, select all |
| `↑` / `↓`, `Shift+↑/↓` | Move selection, extend selection |
| Double-click or `Enter` | Completed: open the file; otherwise focus the detail pane |
| `Space` | Pause or resume |
| `Delete` | Cancel or remove, after the confirmation dialog (F-3.2) |
| `⌘/Ctrl+R` | Reveal in Finder / Show in Explorer |
| `⌘/Ctrl+C` | Copy URL(s) |
| `⌘/Ctrl+E` | Edit |

With two or more rows selected, the detail pane shows "{n} selected" ({n} in the
system's number format), combined size and progress, and buttons for every
applicable action, in the context menu's order and groups, with **Cancel…** and
**Remove…** last; those that don't fit its width go into a **More** menu button
at the end, and none is left out.

**Row action button:** one icon button at the end of the State column,
visible while the row is hovered, focused, or selected:

| State | Button |
| --- | --- |
| Downloading, Queued, Waiting | Pause |
| Paused | Resume |
| Failed | Retry |
| Completed | Reveal |

When the State column is too narrow for the button beside the state's icon
and label, the button isn't shown; its action stays in the context menu, on
`Space`, and in the detail pane.

**Context menu** (right-click, `Shift+F10`, Menu key), in groups:

1. Pause, Resume, Retry, Re-download
2. Open, Reveal, Copy URL
3. Move to queue ▸, Move to top, Move to bottom
4. Edit…
5. Plugin context actions (PLUGINS §7)
6. Cancel…, Remove…

An action is listed when it applies to at least one selected job and acts
on those jobs only. Inapplicable actions are hidden, not disabled; the one
exception is the limit on large selections below, where an action that applies
is shown disabled because of how many downloads are selected.

- **Copy URL** (`⌘/Ctrl+C`) applies to every selected job, up to 1,000: it puts
  each job's input on the clipboard, one per line in list order, and a toast
  says "Copied URL" or "Copied {n} URLs". It needs no engine, so it stays while
  disconnected, copying the selected downloads the window holds.
- **Copy URL**, **Open**, **Reveal**, **Edit…**, and **Re-download** act on up
  to 1,000 selected downloads. With more selected they are disabled, together,
  followed by one line that can't be chosen, "Select at most 1,000 downloads
  for these.", which each describes to a screen reader and which the keyboard
  reaches; the multi-selection pane shows the same line under its actions, and
  their shortcuts show the toast "Select at most 1,000 downloads for this.".
  Every other action works at any size. When every selected download is gone
  by the time the action reads them, the toast "The selected downloads were
  removed, so there's nothing to {edit | download again | copy | open |
  reveal}." shows; when some are, it acts on the rest. While the engine is
  disconnected, **Copy URL**, **Open**, and **Reveal** act on the selected
  downloads the window holds.
- **Move to queue ▸**, **Move to top**, and **Move to bottom** apply to
  unfinished jobs. The submenu lists the queues in the engine's order, leaving
  out one that holds every selected job, and moves only the jobs not already
  in the queue to its end. Top and bottom keep each job in its queue and its
  order among the selection.
- **Edit…** (`⌘/Ctrl+E`) applies to unfinished jobs (the Job editor lists
  them) and opens the sheet for those; with no unfinished job selected, it
  applies to one finished job and opens the sheet for its category alone.
- Every action except Open, Reveal, and Copy URL is left out while the engine
  is disconnected.

**Messages:**

| Situation | Component | Text | Action |
| --- | --- | --- | --- |
| Action failed for some of the selection | Toast | "Couldn't pause 3 of 12 downloads." | **Details** (sheet listing each job and its reason) |
| Remove with files kept | Toast | "Removed {n} downloads."; one: "Removed 1 download." | **Undo** |
| Remove with files moved to the Trash | Toast | "Moved {n} files to the Trash."; one: "Moved 1 file to the Trash." | **Undo** |
| Engine disconnected | Engine connection banner | — | — |
| Job completes while the window is hidden or unfocused | OS notification | "{name} finished" | **Open**, **Reveal** |
| Job fails while the window is hidden or unfocused | OS notification | "{name} failed", body the State column text | **Show** |

**Live updates:** visible rows refresh at 4 Hz; rows outside the viewport
are not updated until scrolled into view.

- **Accept:** sorting by Speed then letting speeds change for 10 s moves no
  row; dragging a row is impossible while any column sort is active; with
  1,000 rows selected, the context menu lists only actions that apply to at
  least one of them.

#### Detail pane

| Property | Value |
| --- | --- |
| Position | Right of the job list; hidden with nothing selected |
| Width | 360 pt default, resizable 300–560 pt; persists |
| Focus | `Enter` in the list moves focus into the pane; `Esc` returns it to the selected row |
| Header | 32 pt file-type icon, name, state line as in the State column, the row action button, and **⋯** opening the job's context menu |
| Tabs | **Overview**, **Sources**, **Connections**, **Integrity**, **Log**, **Request**; ARIA tabs pattern; the last tab used stays selected across jobs |
| Refresh | 4 Hz while visible; Connections 2 Hz |

**Overview**, top to bottom:

1. **Problem alert**: inline alert, error, shown for `Failed` jobs and
   `Paused` jobs with a reason, and for a `Waiting` job whose retry follows
   a failure for want of the manual proxy's host or port (`lastError` with
   `detail: proxy_not_set`), which shows the same alert and **Open proxy
   settings** as a failed one; a job waiting after any other
   failure shows only its "Waiting · retry in {time}" state:

   | Error | Text | Action |
   | --- | --- | --- |
   | `auth_required`, `detail: sign_in_needed` or none, with a `challenge` from an origin the link's credentials are sent to | "The server needs a sign-in." | **Sign in…** (the sign-in sheet below); for a plugin with `signInAction`, **Sign in to {plugin}** runs it, then retries every download that plugin failed for want of it (§5 "Plugin surfaces in the main window") |
   | `auth_required` without a `challenge`, or with one that offers no scheme Bitwire answers (`schemes` empty) | "The server asked for a sign-in that Bitwire can't answer." | — |
   | `auth_required` with a `challenge` from an origin the link's credentials are never sent to (another site, as after a redirect) | "Another site asked for a sign-in. This download's credentials only go to its own site." | — |
   | `input_required` | "{plugin} needs more information." | **Answer…** (the plugin's form sheet; `job.answer`) |
   | 404, 410, expired link | "The link no longer works." | **Update link…** (sheet: URL field; `job.refreshSource`) |
   | `403` on an `http` link while `proxy.mode` is `manual` | "The link no longer works. Your proxy may be the one refusing." Bitwire can't yet tell a proxy's refusal from the site's: until it can, every 403 on an `http` link through a manual proxy shows this sentence, whoever refused. | **Update link…** |
   | `checksum_mismatch` | "The file doesn't match its checksum." | **Re-download** |
   | `disk_full` | "{volume} is full. Needs {n} more." | **Resume** |
   | `disk_full`, size unknown or room freed since | "{volume} ran out of space." | **Resume** |
   | `disk_full`, volume unreadable | "The disk ran out of space." | **Resume** |
   | `disk_full` for the disk under Bitwire's data (`diskFull.dataFolder`); no "Needs {n} more" | "{volume}, where Bitwire keeps its data, is full. Free some space on it." | **Resume** |
   | `disk_full` for the disk under Bitwire's data, volume unreadable | "The disk where Bitwire keeps its data is full. Free some space on it." | **Resume** |
   | Credential store unavailable (`detail: credentials_unavailable`) | "Bitwire couldn't reach the system keychain. Unlock it, then retry." | **Retry** |
   | Certificate withdrawn (`detail: revoked_certificate`), {host} the link's host | "The certificate of {host} was withdrawn by the authority that issued it, so Bitwire won't connect to it. Try again later, or ask the site's owner." | — (**Retry** stays in the pane's header) |
   | Certificate status unknown (`detail: revocation_unknown`), {host} the link's host | "Bitwire couldn't check whether the certificate of {host} is still valid, so it didn't connect. Check your connection, then try again." | — (**Retry** stays in the pane's header) |
   | Saved request context unreadable (`detail: credentials_unreadable`) | "This download's saved cookies and headers can't be read." | — |
   | Credentials that may not go where the sign-in was asked (`detail: sign_in_not_sent`) | "Another site asked for a sign-in. This download's credentials only go to its own site." | — |
   | Sign-in refused (`detail: sign_in_rejected`) | "The server refused the sign-in." | **Sign in…** |
   | Proxy sign-in (`detail: proxy_sign_in_needed`) | "The proxy needs a sign-in." | — |
   | `file_exists`, `detail: conflict_skip` | "A file in the folder already has this name, so the download was skipped. Move that file or rename this download with Edit…, then retry." | **Retry** (checks the name again) |
   | `file_exists`, `detail: conflict_fail` or none | "A file in the folder already has this name, so the download stopped. Move that file or rename this download with Edit…, then retry." | **Retry** |
   | `file_exists`, `detail: folder_in_the_way` | "A folder in the download's folder has this name, and a download never replaces a folder. Move the folder or rename this download with Edit…, then retry." | **Retry** |
   | `file_exists`, `detail: file_in_the_way` | "A file in the download's folder has this torrent's folder name, and a download never replaces a file it didn't place. Move or rename that file, then retry." | **Retry** |
   | `file_exists`, `detail: names_exhausted` | "Every numbered name up to {name} (9999) is taken in this folder. Move or remove some of those files, or rename this download with Edit…, then retry." (a torrent job leaves out "or rename this download with Edit…" while its rename is not built) | **Retry** |
   | `adapter_disabled` | "Paused because {plugin} is turned off." | **Turn on {plugin}** |
   | `internal` | "This download failed because of a problem in Bitwire, not in its source. Retry it; if it fails again, remove it and add it again. Please report the problem, with the file from Settings → Advanced → Export diagnostics." | **Retry** |
   | Any other | The engine's error message | **Retry** |

   This is not built yet on Linux: until it is, Bitwire there doesn't check whether a site's certificate was withdrawn, so it connects to such a site as to any other, and "Certificate withdrawn" and "Certificate status unknown" show only on macOS and Windows.

   Not built yet: the host named is the one whose certificate was refused, which may be a host the link redirected to; the link's own host is named only when the engine doesn't say which host refused.

   A download added with Overwrite (`conflict: overwrite` in `job.get`'s view,
   as in the list's) that has not finished says, as an info alert above the
   progress: "Replaces an existing file with the same name."

   A finished download whose file another download replaced (`fileReplaced`)
   shows a warning above the progress: "Another download replaced this file.
   Open and Reveal are off for this one, and removing it with its file leaves
   the new file alone." Its row has no **Reveal** button, and **Open** and
   **Reveal** are left out of its menu; **Enter** goes to the details.

   **Sign-in sheet** (from **Sign in…**, which opens a sheet and so ends in an
   ellipsis, where the add dialog's row says "Sign-in required" and its **Sign
   in** acts in place; a modal sheet titled "Sign in", 480 pt wide). It is offered for `sign_in_needed`, `sign_in_rejected`, and an
   `auth_required` with no detail, each only when it carries a `challenge`
   the sheet can answer (nothing else says who asked or how), and only when
   the origin that asked is one the link's credentials are sent to: the
   link's own origin, or from an `http` link the same host upgraded to
   `https`, both on their scheme's default port (the engine's rule, F-2.6
   "Upgrades"). Any other origin, as after a redirect to another site,
   shows the `sign_in_not_sent` words with no action: the engine would send
   what was typed to the link's own site, never to the one that asked, so a
   client never asks for a password that could not be sent there. It is
   never offered for `sign_in_not_sent` or `proxy_sign_in_needed`: a
   proxy's sign-in is not a job's, and credentials the job may not send to
   the site that asked cannot be fixed by typing them again. It is in the
   alert of one selected job only, not in the row, the context menu, the
   palette, or the many-jobs pane, even when several selected jobs failed
   for the same site and realm; **Retry** stays on the header's row button
   and in the menu, since an alert holds at most one action.

   | Part | Behavior |
   | --- | --- |
   | Who receives it | First, always: "Bitwire will send this to {link origin}.", the origin of the job's link, which is where the engine sends the credentials. When the origin that asked is that link's `https` upgrade, a second line: "{origin} asked for it: the same site over https." The origin that asked is shown only then |
   | The server's words | The `challenge`'s realm, which the server chooses and so may imitate Bitwire's own text or a site's origin: on a muted line of its own after who receives it, labelled "The site calls this:", in a monospace box, never bold and never inside a sentence; as text, never markup. Every invisible formatting character (Unicode category Cf: bidirectional controls, zero-width characters, word joiner, byte order mark, soft hyphen), control character, and line or paragraph separator is left out, except a joiner where it joins letters or an emoji, and the tags of a flag emoji (ARCHITECTURE §12.3); at most 128 characters are shown; a realm with nothing left shows no line |
   | Fields | The Advanced section's **Sign-in** field (below, "Advanced"), as the add dialog and the editor show it, kept to the schemes offered: **User name** and **Password** when `basic` or `digest` is offered (a password answers either, the engine picking the strongest); **Token** when `bearer` is offered. When both kinds are offered its segmented choice, "Sign in with", offers **User name and password** (first, and chosen at the start) and **Bearer token**; a kind not offered is not shown, and only the chosen kind is sent. The password and the token are secret fields (DESIGN §4.6), and what is typed is sent as typed, untrimmed, as there. The first field has the focus as the sheet opens |
   | `http` link | The field's warning, "This link uses http, so anyone on the network could read the sign-in. It is sent only if you choose Allow sending it unencrypted.", shown once, in the sheet's description rather than under the field, and the field's box **Allow sending it unencrypted**, which must be on before **Sign in** is enabled; it sends `allowUnencrypted: true`. While it is off, under the field: "Sign in stays off until “Allow sending it unencrypted” is on." |
   | **Sign in** | Disabled until the sign-in is whole: a user name and a password, or a token; `Enter` in the user name with no password yet moves to the password, as in the add dialog. It sends `job.update` with `credentials` and, once that is accepted, `job.retry`, as one action. A refused update retries nothing. The sheet closes when both are accepted |
   | Saved, not restarted | When the update is accepted and the retry is not, the sheet says at its top "The sign-in is saved, but the download wasn't restarted: {reason}. Retry tries it again."; the fields go (the secret is dropped, since it is saved), **Sign in** becomes **Retry**, which sends `job.retry` alone, and **Cancel** becomes **Close**; the focus moves from the fields that go to that message, so `Esc` still closes the sheet. Closed then, the job's alert, which the engine still reports as `sign_in_needed` or `sign_in_rejected`, reads "The sign-in is saved, but the download wasn't restarted." with **Retry** instead, until the job leaves Failed or another job is shown: the job list carries no state for a saved sign-in, so the window keeps this for the alert it opened the sheet from |
   | Refusals | As the field words them in the add dialog and the editor (below, "Advanced"), by `data.field: credentials` and `data.path`, under the field. A keychain failure (`data.error.detail`) reads "Bitwire couldn't reach the system keychain to keep the sign-in. Unlock it, then try again." or "Bitwire can't keep the sign-in: the system keychain holds its key in a form it can't read." Any other refusal shows the engine's reason in an alert at the top of the sheet. A refusal clears when the sign-in changes |
   | Refused again | The sheet closes once the update and the retry are accepted. If the server then refuses what was sent, the job fails with `sign_in_rejected` and the alert says "The server refused the sign-in." with **Sign in…** again. Nothing retries or asks again by itself |
   | Screen reader | The sheet's description, read with its title as it opens, is who receives the sign-in, the line on the `https` upgrade, the server's words, and the warnings. The disabled **Sign in** of an `http` link is described by the message under the checkbox (`aria-describedby`), so the reason it is off is heard |
   | Request changed | If the job fails again while the sheet is open and the request differs (who receives it, the `https` upgrade that asked, the realm, the kinds offered, or the link's scheme), the sheet shows the new request, clears the password and the token (the user name stays), and says at its top "The site's request for a sign-in changed, so Bitwire cleared the password and token. Check who receives it, then type them again." until a field is edited. The same request reported again changes nothing |
   | Keyboard | Opens on the first field; `Enter` in a field saves, except while an input method composes; `Esc` closes, giving the focus back to **Sign in…**. After a save, which removes the alert, the focus moves to the detail pane. A sheet whose job is no longer failing this way closes |
   | Secrets | A saved password or token is never shown back: **Show** reveals only what is being typed. What is typed appears in no URL, title, label, hint, attribute, log, or preview log, and is gone from the page once the sheet closes, its state dropped with it |

2. **Progress**: 6 pt bar; "1.2 GB of 4.7 GB · 26%"; speed and ETA;
   elapsed time. Completed jobs show total time and average speed.
3. **Segment map**: 6 × 6 pt cells with 1 pt gaps, filling the pane width,
   at most 8 rows; each cell is an equal byte slice. Colors: complete =
   accent, in flight = accent at 40%, missing = neutral, failed chunk
   verification = error. A cell with any failed byte shows as failed, ahead
   of complete and in flight. Hover shows the cell's byte range and status
   ("Failed verification"). Exposed as `role="img"` labeled with a summary
   ("1,204 of 1,800 blocks complete, 6 in progress, 2 failed"). With size unknown, replaced by "Shown once the
   file size is known."
4. **Post-processing** (when steps are configured): one row per step with
   status Pending, Running {n}% (with the step's progress message), Waiting
   for batch, Done, or Failed with reason.
5. **Details**: Folder (path, **Reveal**), URL (**Copy**), Queue, Category,
   Added, Completed, Type (MIME), Resumable (Yes or No, from range support).
   The Folder row's **Reveal** shows the job's file, as the row's does, so it
   is off while the job has no folder or no file to show. With `folderKept`, an info line under the folder: "Saved here: the
   {category} category's folder path would be too long." ({category} the
   category's label, else its id)
6. **Plugin panels** (v0.2): one section per plugin `jobPanels` entry whose
   `when` holds, titled with the panel label, as label/value rows.

**Sources:** table with Host (full URL in tooltip), Protocol, Speed (EWMA),
Errors, Downloaded (bytes from this source), and Status (Healthy,
Unhealthy, Disabled). Row actions: **Copy URL**, **Update link…**; from
v0.2 **Disable** and an **Add mirror…** button under the table.

**Connections:** summary line "6 of 8 connections · this host allows 8":
the open connections, the count the job aims for now (`targetConnections`),
and the count learned for the host (`HostProfile`, `hostConnectionLimit`);
a count the engine does not report is left out, and a range waiting out a
retry backoff is not open. Table: source host, byte range
("120.0–184.0 MB"), speed, status, retries. In a narrow pane, retries go first, then the byte range; host, speed, and status always stay. Status is Connecting until the
first byte arrives, then Downloading; Stalled once nothing has arrived for
`connections.stall_after` (default 10 s, a range of 1 s to 10 min, and
shorter than `connections.read_timeout`), counted from the request until
the first byte, and Downloading again when bytes come; Retrying while its
range waits out a backoff. Statuses and speeds are measured once a second.
A stalled connection stays open until the read timeout fails it
(ARCHITECTURE §7.2). Not active: empty state "No open connections.
Connections open while the download is active."

**Integrity:** table with Algorithm, Expected (monospace, truncated in the
middle, **Copy**), Origin (You, Server header, Metalink, Sidecar file,
Plugin), and Status (Not yet verified, Verifying {n}%, Verified {time},
Mismatch, Ignored). {time} follows the Added column: "just now", "12 min ago", or
"3 h ago" within 24 h, otherwise the localized date, with the absolute time
in a tooltip. A mismatch row uses the error color with the computed value on a
second line. **Add checksum…** opens Edit with the Checksum field focused (Edit otherwise
opens on Name). Without checksums: empty state
"No checksum to verify against. Add one to confirm the file is intact."

A weak algorithm (MD5, SHA-1) carries the word "Weak" under its name in the
`warning` color, since status color always comes with a word (DESIGN §2).
**Add checksum…** is left out for a `Complete` job, which Edit does not take.
**Copy** confirms with the toast "Copied checksum". An expected or computed
digest longer than 13 digits shows its first 6 and last 6, the whole value in
its tooltip and in the text screen readers read.

A piece checksum (a server's `Content-Digest` that failed, F-4.1) names
its bytes under the algorithm, "Bytes {first}–{last}", the first and
last byte in the locale's digit grouping. A Mismatch row shows what the
bytes hashed to, as any mismatch does; an Ignored row is not in the
error color and says why on a second line: "The server's digest of
these bytes failed the same bytes twice, so it is no longer checked.",
or, for a digest that covered more than was asked for (a row with no
computed digest): "The server sent this digest for more bytes than were
asked for, so it is no longer checked."
While any whole-file checksum came from the server or a sidecar file, a
note under the table says what Verified proves (a piece checksum never
reads Verified, so it brings no note): "A checksum from the server, or
from a file it publishes next to the download, shows the file arrived
as that server sent it. It does not show who made the file; only a
checksum from the publisher, entered as yours, does."

**Log:** the job's events from the `events` table: time (`HH:MM:SS`, with
the date when it is not today), level icon (info, warning, error), message.
Toolbar: level toggles and **Copy log**, which copies the entries the tab
shows, as they read. Follows new entries while scrolled to the bottom;
scrolling up stops following and shows **Jump to latest**. When the log's
bounds dropped older entries (`hasEarlier`), the first line reads "Earlier
entries were removed." The entry kinds, their bounds, and what they leave
out are in ARCHITECTURE §8.1; each reads:

| Kind | Message |
| --- | --- |
| `added` | "Added" |
| `started` | "Started" |
| `redirected` | "Redirected to {to}" |
| `downloading` | "Downloading {size}, resumable", "Downloading {size}, not resumable"; "size unknown" for {size} without `totalBytes` |
| `connection_failed` | "A connection failed: {message}. Retrying it."; with `count` above 1, "Connections failed {count} times from {firstAt} to {time}: {message}. Retrying." |
| `retrying` | "{message}. Retrying at {time}." |
| `offline` | "Waiting for the network." |
| `host_busy` | "The server asked to wait until {time}." |
| `paused` | "Paused", then for a reason other than `user`: "with all downloads", "with its queue", "because the disk is full", "because a plugin is off", "until you answer"; a reason this version does not know reads as plain "Paused" |
| `resumed` | "Resumed" |
| `verifying` | "Verifying" |
| `verified` | "Matches its {algorithms} checksum" |
| `checksum_mismatch` | "Doesn't match its {algorithm} checksum. Downloading again." |
| `completed` | "Completed" |
| `failed` | "Failed: {message}", else "Failed"; with `storage`, "Failed: couldn't write {file}: {reason}", where {file} is "the file" without `file` and {reason} by `storage.kind` is "the disk is full" (`no_space`), "Bitwire can't write to this folder" (`permission_denied`), "the folder is gone" (`not_found`), "a file of that name is in the way" (`already_exists`), else {message}; with neither, "Failed: couldn't write {file}"; with `internal`, "Failed: a problem in Bitwire ({message})", or "Failed: a problem in Bitwire" without a message; with `detail`, "Failed: keychain unavailable" (`credentials_unavailable`), "Failed: saved cookies unreadable" (`credentials_unreadable`), or a sign-in's detail, worded as the State column words it |
| `stopped` | "Bitwire quit. Queued again at the next start." |
| `interrupted` | "Bitwire stopped while this was running. Queued again." |
| `retried` | "Retried" |
| `link_updated` | "Link updated" |

{algorithms} and {algorithm} are the labels the checksum views use, and the engine's own name for one this version has no label for; {algorithms} joins them as a list in the system's language. {time} is the entry's `retryAt` for `retrying` and `host_busy`, else its
time, and {firstAt} the first failure's time; each reads as the time column
does.

The tab reads the log with `job.get` (`include: ["log"]`) as the pane
refreshes (4 Hz) while the job downloads and the window shows, and once on
each state change, asking with `logAfter` only for entries after the last
it holds, and replacing its newest entry by a merged connection failure as
ARCHITECTURE §9.2 says; it keeps at most the newest 500 and reads nothing
while it is not the selected tab, while the engine is away, or because the
window hid. Until the first read answers the list says "Loading the log."
and is marked busy. A read that fails shows "Bitwire couldn't load the
log: {reason}" and is tried again after 1 s, then 2 s, doubling up to 30 s,
and at once when the engine connection returns, whatever the job does; the
alert goes with the next read that answers. Each entry opens with a date header when it is the first
shown of its day; the header is the localized date. A time inside a message
that is not today names its date. Level toggles are buttons that are
pressed while their level shows, all three at first; with none shown or no
entry yet, the list says "No entries at the levels shown." or "No events
yet."; a log with no entry that lost earlier ones shows only "Earlier entries
were removed." **Copy log** copies what is shown, a line each: date, time, level,
message, with "Earlier entries were removed." first when it is shown, and
confirms "Copied log". The list is a scrollable region reachable by `Tab`;
a status region announces new entries at the levels shown when they arrive
(the level and message, or their count and the latest), at most once every
2 s, so entries that come in between are announced together; showing or
hiding a level announces nothing. An entry whose kind this version does not
know reads "An event this version doesn't know", counts in **Copy log**, and
is not announced.

**Request:** read-only method, link, user agent, referrer, connection limit,
speed limit, custom headers, and cookies, worded as the job editor words them:
"Bitwire's own" without a user agent, "None" without a referrer, header,
cookie, or speed limit of its own, "Default" without the job's own connection
limit, the speed limit as the app writes a speed it only shows, in the largest
unit that holds it ("5 MB/s", "500 KB/s", "100 GB/s"; the editable field keeps
its number and unit),
the referrer as its site alone with
"Only its site is shown.", and headers and cookies as "{n} headers saved:
{names}. Values are not shown." ("1 header saved: {name}. Its value is not
shown."). The engine never reports a header or cookie value (ARCHITECTURE
§9.2), so no value is shown and the tab has no **Show** button; the link,
user agent, and referrer are set in the mono face; a link with a user name or
password in it is shown and copied without them. **Copy request** copies the
rows as a line each, label then text, and confirms "Copied request". **Edit…**
opens the job editor; it is offered for a download that is not finished while
the engine answers, also when the options cannot be read. A **Last response**
disclosure, collapsed by default, lists the status and response headers of the
job's last probe, which is the answer that failed it when the probe failed
with one, and none when it got no answer. After redirects that ended on
another site it adds an "Answered by" row with that site's origin alone,
never a path, query, or login. A header whose value the engine kept is a row,
its name wrapping in a column of bounded width so that a long name never
squeezes the value, a value the engine cut ends with "(cut)", and a name the
server sent on several lines shows its first value and "(sent {n} times)".
Headers whose values are not shown are not rows: one line sums them up, "{n}
headers hold values that are not shown: {names}." ("1 header holds a value
that is not shown: {name}."), and headers the engine did not list are counted
("3 more headers are not listed."). A job not probed yet has no disclosure.
The **Method** row, after the link, shows the
method the engine reports (`GET` for a download over HTTP); the tab never
shows an assumed method, so a job whose view names none has no method row.

The tab reads the options with `job.get` (`include: ["request"]`) once for the
selected job, and again whenever the engine reports the job added, updated
(an edit of its saved headers, cookies, user agent, referrer, connection
limit, or speed limit is one, in any state, whether or not what the list shows changed), or in
a new state, and when the engine connection returns; a running job's progress
does not read it again. It reads nothing
while it is not the selected tab, while the engine is away, or while the
window is hidden, and starts over when another job is selected. Until the
first read answers it says "Loading the request." (the tab is marked busy, as
the Log tab's list is) A read that fails shows
"Bitwire couldn't read this download's saved options: {reason}" (the editor's
alert, with the same reason: "keychain unavailable" or "saved cookies
unreadable" for a keychain failure, else the engine's) with a **Retry**
link-button, and at once when **Retry** is pressed; the alert goes with the
next read that answers. While a retry is read, **Retry** is marked busy and
takes no second press; when it answers, the focus that left with the alert
moves to the tab's content, and a retry that fails again is announced again.
The rows and **Copy request** of an earlier read are not shown beside the
alert of a later read that failed; **Edit…** stays. Whether it is tried again on its own depends on why it
failed, so a failing keychain is not touched again and again: "saved cookies
unreadable" is never tried again on its own; "keychain unavailable" is tried
again three times, after 1 s, 2 s, then 4 s, and then waits. A read that is
waiting is made again by **Retry**, by the window shown again, by the engine
connection returning, and by another job being selected. Any other failure is
tried again after 1 s, then 2 s, doubling up to 30 s, as the Log tab does.

**Two or more jobs selected**: no tabs; "{n} selected", combined size,
"{done} of {total}" with a combined progress bar, a count per sidebar
state, and one button per applicable action in context-menu order. The
window holds only some of the jobs, so the totals are read from the engine
(`job.list` with `ids`, 1,000 at a time, which brings each job's state,
`totalBytes`, and `completedBytes`) and added up as the pages come; they
say what has been read until the last page is in. {total} and the combined
size are the sum of the sizes that are known, and a job of unknown size adds
its downloaded bytes to neither {done} nor {total}
(`api/selection-totals-cases.json` holds the rule's cases). Once a job has
been read, {done} and {total} follow `job.progress`, which carries its
`completedBytes` and `totalBytes`: each event takes the numbers it gives in
place of the job's last ones, so the totals move as the jobs download
without a read. The engine is read again, by the `ids` of the selected jobs,
only after `job.state`, `job.updated`, or `job.removed` for a selected job,
once those events pause for 150 ms and at the latest 1 s after the first;
`job.progress` never starts a read, as a downloading job sends one every
250 ms and the totals would never settle. A job that stops existing or
changes state while the totals are read is counted as the read found it.

**Protocol tabs**, after Integrity: **Files** (v0.2, multi-resource jobs:
select which resources download) and **Peers**, **Trackers** (v0.3,
torrents).

**Messages:**

| Situation | Component | Text |
| --- | --- | --- |
| Copy (URL, checksum, log) | Toast | "Copied {what}" |
| Update link or Sign in fails | Field message, error, under the sheet's field | The engine's reason; for Sign in the window's words by `data.path` (the sign-in sheet) |
| Problem alert's action succeeds | None | The alert clears and the state line updates |

- **Accept:** a job failed with `auth_required` shows **Sign in…** and
  resumes after valid credentials; no header, cookie, or
  `Authorization` value appears in the Request tab or its copied text; the segment
  map's accessible label matches the `SegmentMap` counts.

#### Tray and menu bar

**Lifecycle:**

| Event | Behavior |
| --- | --- |
| Main window closed | Window hides; the app stays in the tray; downloads continue |
| **Quit Bitwire** | UI exits; the engine finishes active and scheduled jobs and exits per `engine.idle_exit`, also when the terminal the app was started from closes. It does not leave the app's systemd scope or cgroup, or on Windows a job object that forbids breakaway, so ending those still stops it (ARCHITECTURE §2) |
| **Stop downloads and quit** | `engine.pauseAll`, engine stop, UI exit; listed only while jobs are active |
| macOS Dock icon | Shown while the main window is open, hidden while closed; setting *Always show in Dock* |
| Linux without a StatusNotifierItem host | No tray icon; closing the window minimizes it; Settings → General shows an info inline alert: "Your desktop doesn't show tray icons. Closing the window minimizes Bitwire." |

**Icon input:**

| Platform | Click | Right-click |
| --- | --- | --- |
| macOS, Linux | Opens the menu | Opens the menu |
| Windows | Shows or hides the main window | Opens the menu |

On Linux a double click opens the menu too, and never shows or hides the window; **Open Bitwire** in the menu shows it.

**Icon states:**

| State | When |
| --- | --- |
| Idle | No job downloading |
| Downloading | At least one job downloading; static arrow glyph |
| Paused | All remaining jobs paused by **Pause all** |
| Attention (dot) | A job failed since the Failed view was last opened |
| Disconnected (slashed) | Engine unreachable |

On macOS, *Show speed in menu bar* (off by default) adds total speed as
text beside the icon, updated at 1 Hz. On Windows and Linux the tooltip
reads "Bitwire — ↓ 24.3 MB/s · 3 active".

**Menu**, top to bottom:

1. Status line, disabled: "↓ 24.3 MB/s · 3 active" (adds "↑ 1.1 MB/s" while
   seeding), or "No active downloads".
   While Disconnected, a **Restart engine** item follows it.
2. Up to 5 active jobs, most recently started first: "{name} — 42% · 3 min";
   selecting one opens the main window with it selected. Beyond 5, a
   "{n} more…" item opens the Downloading view.
3. Separator.
4. **Add download…**: the add dialog, standalone when the window is hidden.
5. **Pause all** while any job is Downloading, Queued, or Waiting;
   **Resume all** when every remaining job has pause reason `all`. Resume
   all resumes only jobs with that reason.
   Pause all applies to the jobs active when it is used; a download added
   afterwards starts normally.
6. **Speed limit ▸**: **Unlimited**, the presets from Settings → Limits,
   **Custom…** (small window with a number field and KB/s or MB/s);
   the active choice is checked.
   A preset reads as a rate, "5 MB/s": decimal units, the largest that holds it,
   one decimal ("1.1 MB/s"). **Custom…** is the one checked while the
   limit in effect is none of the presets. The menu follows `engine.limits`,
   which the engine sends on every change of its limit, for the limit in
   effect, and `settings.changed` for the presets, both read with
   `settings.get` before the first event, so a limit set elsewhere shows at
   once, and its items
   cannot be chosen while the engine is away. A choice calls `engine.setLimits`;
   a refusal shows as the shell's other failures do, over the main window.
   **Custom…** opens a window of its own, 360 pt wide and 230 pt high, in front,
   one at a time. It holds a number field, taking decimals, and a KB/s or MB/s
   choice, starting from the limit in effect; **Set limit** or Enter applies it
   and closes the window, **Cancel** or Esc closes it. What is not a number is
   refused under the field before anything is sent, and a value the engine
   refuses is worded as under "Refused speed limits" below, from the
   refusal's field and rule, or from the layer that fixes the limit; a
   refusal that names neither shows the engine's message there, as sent.
7. **Recent downloads ▸**: the last 5 completed jobs as "{name} · 12 min
   ago", each with a submenu **Open**, **Reveal** (both off for a job whose
   file another download replaced); then **Show all** (Completed view).
8. **Plugins ▸**, only while the engine is connected and a running plugin
   places a global action in the tray (PLUGINS §7.1); see "Tray actions of
   plugins" below.
9. "{n} failed downloads", only while unseen failures exist; opens the
   Failed view. A failure is seen once the main window has focus while it
   shows the Failed view; the window tells the shell which view it shows.
10. Separator.
11. **Open Bitwire**, **Settings…**.
12. **Quit Bitwire**; **Stop downloads and quit** while jobs are active.

Open menus refresh speeds and percentages at 1 Hz.

**Tray actions of plugins.** The submenu lists each running plugin's global
actions with placement `tray`, plugins in the order of the plugin list and
actions in the order of their description. A plugin's name is a line that
cannot be chosen, its actions follow, and a separator comes between
plugins; the submenu holds at most 32 actions, and a label or a name longer
than 80 characters is cut with "…". A global action has no `when`
(PLUGINS §7.1), so every action of a running plugin is listed. The submenu is
not in the menu while the engine is away, while no plugin places an action,
and in a window whose engine has no plugins; without plugins the menu is
exactly the one above. Only the main window sends the list, each time it changes,
and empties it when the window goes away; the shell also empties it each time the main
window's page starts loading, so a reloaded or crashed page leaves no stale menu; and it refuses a list over 64 KiB before it reads any of it (PLUGINS §7.1).
The shell does not trust it: it cleans each text as the window does
(PLUGINS §7.5; both read the `texts` cases of `api/plugin-ui-cases.json`),
leaving out control and invisible formatting characters (the bidirectional
marks and isolates among them) and line breaks, except a joiner where it joins letters or an emoji, and the tags of a flag emoji (ARCHITECTURE §12.3), trimming it, and
cutting what is left at 80 characters; it drops an action with an empty label or a token that is not
a generation, a `.`, and an index (`3.0`), a repeated token, and a plugin
left with no name or no action, and lists no more than 32. `&` shows as a letter on
every platform. Choosing an action brings the main window forward, as **Open
Bitwire** does, hidden or minimized or not, and sends it the action's token;
the window runs the action as the palette runs one, so its effects (toast,
form, link after its confirmation, reveal, copy) are the ones of "Plugin
actions and effects", and a failure reads "{plugin} couldn't run {action}:
{reason}", also when the plugin was turned off after the menu was drawn and
before the window heard of it. A token is opaque and lasts as long as the
list it was sent in: the window numbers each list it sends from its
generation, which grows with every one, and runs only a token of the latest
list that the shell answered it had kept. A token of an earlier list, one
the shell dropped, and one the window never sent show the toast "That
Plugins menu item is no longer available." On Windows and Linux the menu is drawn by the same code as the macOS one; only a click on the Windows icon differs (above).

**Dock and taskbar:**

| Element | macOS Dock | Windows taskbar |
| --- | --- | --- |
| Progress | Bar on the icon: combined progress of active jobs with known size | Taskbar progress; normal while downloading, paused state for Pause all, error state while unseen failures exist |
| Badge | Unseen failure count | Error overlay icon while unseen failures exist |
| Drop target | Opens the add dialog (F-1.3) | — |

Linux shows neither; no standard interface covers them.

- **Accept:** closing the window during a download leaves the download
  running and the icon in the Downloading state; **Resume all** after
  pausing one job individually and then using **Pause all** leaves that one
  job paused; on Linux without a StatusNotifierItem host, closing the window
  minimizes it.

#### Settings

| Property | Value |
| --- | --- |
| Window | Separate, 760 × 560 pt, centered, single instance; opened by `⌘,` / `Ctrl+,`, the tray, or the app menu; opening it while it is open brings it to the front with focus, by the system's activation request where focus is guarded (Wayland's `xdg-activation`), and asks for attention if even that is refused. The same holds for the main window and the standalone add window. On Linux this is built when the window is opened by starting Bitwire again (from the app launcher or a terminal), by opening a link or file with Bitwire, from the tray, or by clicking a Bitwire notification, each asking for attention where the desktop gives no way to come to the front; but not yet from inside Bitwire: until it is, a menu item or shortcut such as `Ctrl+,` may leave an open window behind the others, without asking for attention, on desktops that guard focus (GNOME and other Wayland desktops). |
| Layout | Section list on the left (200 pt) with a search field filtering settings; section content on the right |
| Saving | Every change applies immediately; no Save button. Text and number fields apply on blur or `Enter`. A number field is saved on `Enter` or when it loses focus, never per arrow step or click of its + and − buttons, which put the focus in the field; `Esc` restores the saved value |
| Invalid value | Field message, error, under the field; the previous value stays |
| Engine rejects a change | Field message, error, with the engine's reason; a text or number field keeps what was typed until it is edited, and `Esc` restores the saved value; a switch or select reverts. A refusal of the value itself (`invalid_input`, `invalid_params`, a rule) is not sent again until the field is edited; a refusal that is not about the value (the engine away, a lost connection with an unknown outcome, a store failure, the engine busy) is sent again on `Enter` or on leaving the field, with no edit; a change a newer one replaced (`superseded`) is never sent again: the field keeps what was typed with the information message "This setting was changed elsewhere to {value} while you were editing. Press Enter to save yours instead.", `Enter` sends the typed value, `Esc` takes the value in force, and leaving the field sends nothing; in the Bypass text area, where `Enter` adds a line, the message is "This setting was changed elsewhere while you were editing. Press ⌘Enter to save yours instead." on macOS and "… Press Ctrl+Enter to save yours instead." on Windows and Linux, that chord saves the typed list, `Esc` takes the value in force, and leaving the area sends nothing. While the engine is away the message reads "Bitwire couldn't save {setting}: {reason}." |
| Engine disconnected | Inline alert, warning, atop the content: "Settings are unavailable while the engine is disconnected." with **Restart engine**; engine settings disabled, per-client settings stay editable |
| Scope | Engine settings ([ARCHITECTURE §12.4](ARCHITECTURE.md#124-configuration)) apply to every client; Appearance, Notifications, and settings marked *client* are stored per client |
| Reset | Each section ends with **Restore defaults**, behind a confirmation dialog |

**General**

| Setting | Control | Default | Key |
| --- | --- | --- | --- |
| Download folder | Path, **Choose…** | OS Downloads folder | `storage.default_dir` |
| Sort into category folders | Switch | Off | `storage.sort_by_category` |
| Launch at login | Switch | Off | `system.launchAtLogin`, the system's own item |
| Skip the add dialog | Switch | Off | client |
| Clipboard monitor | Switch; when on, an extension tag list | Off; `.iso .zip .dmg .exe .msi .7z .rar` | `clipboard.enabled`, `clipboard.extensions` |
| Check for updates automatically | Switch, channel select (Stable, Beta), **Check now** with result text under it | On, Stable | `update.check`, `update.channel` |
| Run setup again | Button | — | — |

In the browser preview, where no desktop shell runs the flow, the row is left out.

A refused folder is worded from the refusal's `data.rule` alone, under the field and never with the setting's key: `notFound`, `notADirectory`, and `notWritable` read "Choose a folder that exists and that Bitwire can save to."; `notAbsolute` reads "Enter a full folder path."; any other refusal of the folder reads "Bitwire couldn't use that folder: {reason}." The window makes no check of its own for a full path, only for an empty field, since what is a full path depends on the system the engine runs on. The add dialog, a category's sheet, and the queue sheet use the same words. A refusal of a setting's value reads as that field's own message (for a number, "Enter a whole number from {min} to {max}."); any other refusal of a setting reads "Bitwire couldn't save {setting}: {reason}.", {setting} being the row's label and {reason} the engine's text with the setting's key left out. A reason that names another setting says it by that row's label. A setting the Settings window has no label for is never shown by its key: as the subject it reads "a setting" ("Bitwire couldn't save a setting: {reason}."), and named inside another setting's reason it reads "another setting". The edit sheet words a job's refused folder the same way, under its Folder field. No refusal shows a settings key.

A write refused because of the other setting of its pair (`data.pair`) reads under the field: "This can't be more than {other label}, which is {value} in your settings." (or "…which is {value} by default.", "…which config.toml sets to {value}.", "…which your organization's settings set to {value}.", "…which Bitwire was started with set to {value}." for a variable or flag); a setting with no row reads "another setting" for its label. When the start left saved settings out because they don't fit together, an inline alert (warning) tops the Settings section that holds the pair: "Your saved {label 1} and {label 2} don't fit together, so Bitwire isn't using them. Change one of them so they fit." Each field shows the value in force, no toast shows, and the alert goes once a write makes the pair valid. When one of the person's categories has the name of a built-in category, an inline alert tops Settings → Categories: "One of your categories is named {name}, like a built-in category, so Bitwire isn't using the built-in {name}. Rename yours to use both." (several: "Some of your categories have the names of built-in categories ({names}), so Bitwire isn't using those built-ins. Rename yours to use both."). In the CLI, once per command on stderr, hidden by `-q`: "warning: your saved {key 1} and {key 2} don't fit together, so bitwire isn't using them" then "hint: set one of them so they fit, for example with 'bitwire config set {key 1} <value>'."; for a category, one pair of lines per name: "warning: one of your categories is named {name}, like a built-in category, so bitwire isn't using the built-in {name}" then "hint: rename yours to use both." A refused write reads "error: retry.base must not exceed retry.cap (10m from your settings)".

When the start left out only one saved setting of such a pair, because the other one's value comes from the default, `config.toml`, the organization's settings, or a variable or flag, the warning names that other setting and its value. In Settings: "Your saved {label} doesn't fit with {other label} ({value}), so Bitwire isn't using it. Change it so they fit." (a setting with no row reads "another setting", with no value). In the CLI: "warning: your saved {key} doesn't fit with {other key} ({value} from {source}), so bitwire isn't using it" then "hint: set it so it fits, for example with 'bitwire config set {key} <value>'.", {source} being "the default", "config.toml", "your organization's settings", or the variable or flag.

Updates: checks run a minute after the start and then daily, only while the
switch is on. A newer release downloads by itself; then the status bar says
"Bitwire {version} is ready." with **Restart to update**, which also replaces
**Check now**. Left alone, it installs the next time Bitwire starts.
**Restart to update** shows only while an update is ready. When an install
fails, the kept update is gone: the status stays Failed with its own reason,
and **Check now** returns in place of **Restart to update**. "The downloaded
update was damaged. Check again." shows only when a kept update failed its
check. A kept update no newer than the running app isn't damaged, it's just
not needed: Bitwire deletes it without a word, at the start or at a press, the
status becomes Idle, never over Failed, and **Check now** shows. A press that arrives with nothing kept (a second press, or a race)
shows no sentence and keeps the status, never Idle over Failed; the button
gives way to **Check now**.

| Result under **Check now** | Text |
| --- | --- |
| Nothing newer | "Bitwire is up to date." |
| Downloading | "Downloading Bitwire {version}…", then " {n}%" once the size is known (whole percent, never over 100) |
| Ready | "Bitwire {version} is ready. It installs the next time Bitwire starts." |
| Failed | The reason; nothing was installed |
| Built without an update key | "This build doesn't get updates." |

The offer shows the version's release notes as plain text, their first 12 lines, then **Full release notes**, which opens the release's page; a version without notes shows the link alone. This is not built yet: until it is, the offer shows no release notes.

Launch at login: the switch shows the system's own login item, read from the system each time Settings opens, never a stored setting ([ARCHITECTURE §10.1](ARCHITECTURE.md#101-desktop-tauri-2)). The shell reads, sets and opens it; the row and these texts are not built yet and land with the welcome flow's startup step (W5):

- macOS, under the switch: "macOS lists this in System Settings → General → Login Items, under Allow in the Background."
- macOS, when macOS still needs the person's approval after they turn the switch on: the switch stays off, and under it, in the info style: "macOS needs you to allow Bitwire in Login Items before it can start at login." with the button **Open Login Items**, which opens that pane. The line goes once the switch next reads on.
- Windows, when Windows refuses to clear Task Manager's "disabled" mark as the switch turns on: the switch stays off, and under it, in the info style: "Windows is keeping Bitwire from starting at login. Turn it on in Task Manager → Startup apps." No button.
- Windows, Task Manager's "disabled" mark alone: it is the person's own choice, and turning the switch on clears it, so with only that mark the switch reads plain off with no line. The line above shows whenever a fresh read finds Windows actually holding Bitwire off (a policy, or a mark that cannot be cleared), as a fourth state, `blocked`, if a read alone can tell; if it cannot, the line shows only right after the refused attempt. The mark itself is read, and reads plain off; what a read cannot prove is whether clearing it would be refused, and nothing probes by writing. Two reads that write nothing could suggest it, opening the mark's key for writing and the policy that has Windows skip the run list, but neither is used, and neither has run on Windows. So the status keeps its three states until #442, and the line shows only right after the refused attempt, as `keptOff` ([ARCHITECTURE §10.1](ARCHITECTURE.md#101-desktop-tauri-2)).

**Appearance** (client)

| Setting | Control | Default |
| --- | --- | --- |
| Theme | Segmented: System, Light, Dark | System |
| Density | Segmented: Comfortable, Compact | Comfortable |
| Language (`v1`, shown once Bitwire has a second language) | Select | System |
| Show speed in menu bar | Switch, macOS only | Off |
| Always show in Dock | Switch, macOS only | Off |

**Notifications** (client): a switch per event, all on by default —
Download finished, Download failed, Added while the window is hidden,
Clipboard link detected — and an **Open system notification settings**
link. The desktop shell decides and posts every notification, so they
appear however long the window has been hidden. An inline alert above the
switches says what the system allows, asked again each time the Settings
window comes forward:

| System says | Severity | Text |
| --- | --- | --- |
| Off for Bitwire | Warning | "Notifications are turned off for Bitwire in the system settings, so none will appear while the window is hidden." |
| Not asked yet | Info | "The system will ask whether Bitwire may show notifications the first time one is due." |
| Answered only on the screen (Windows, run as administrator) | Info | "Bitwire is running as administrator, so a notification can be answered only while it is on the screen, not from the Action Center." |
| Can't be asked | Warning | "Bitwire can't tell whether it may show notifications: {reason}" |

**What was not added** is no "Added" notification and has no switch. When an
add from the add window's own window leaves rows out (Skip's names, or the
options a skipped duplicate did not take), the shell posts that sentence as
a notification of its own, apart from "Added {name}", whatever the Download
added switch says; it has no button. When the system will not show it (it
is off for Bitwire, or refuses it), the sentence waits in the shell and the
main window shows it as a toast the next time it is shown, as it takes the
jobs a notification asked it to show.

Linux has no way to tell, so nothing shows there. Activating a
notification itself shows the jobs it names. The first notification asks
for permission on macOS, which needs the packaged app. A notification the
system refuses shows the toast "Bitwire couldn't show a notification:
{reason}", once per run. A notification can be answered for 24 hours, on
the screen or from the system's list (Notification Center, the Action
Center); then it leaves the list, and the shell forgets it. On macOS,
which keeps no expiry, the shell removes it with the next notification it
shows or the next answer it hears after then, or at the next start. An
answer that comes later does nothing in a running Bitwire; where Bitwire
was not running, macOS still starts it to deliver the answer, so its
window opens as at any start, and nothing more happens. A notification stays in the system's list after
Bitwire quits only where a later run can act on it: on Windows and macOS,
a finished or failed job's notification carries its job, so **Open**,
**Reveal**, **Show**, and activating the notification itself work from
the Action Center or Notification Center after Bitwire quit, through the
run the system starts for them, once it is connected to the engine; for
a job removed since, the window opens and nothing more. Every other
notification belongs to the run that showed it: on Windows and macOS a
clipboard offer, which holds the copied links, "Added", and what was not added; on Linux
every notification, since the notification server cannot start Bitwire.
Bitwire removes those when it quits, and, on Windows and macOS, what an
earlier run left of them at the next start. Dismissing a notification
never starts Bitwire. Either way an answer is acted on once.
The shell remembers the 100 latest unanswered notifications. Until a
window has given the shell the switches, after launch, the notifications
that come due wait, the 100 latest, and show then if their switch is on.
On Windows the shell registers its own notification id and COM activator
for the current user at each start, so a build that was never installed
notifies too; when that fails, the "Can't be asked" alert gives why. Run
as administrator, it registers no activator, so no notification outlives
the run and all of them leave the Action Center when it quits.

**Downloads**

| Setting | Control | Default | Key |
| --- | --- | --- | --- |
| When a file already exists | Select: Rename, Overwrite, Skip, Fail | Rename | `storage.conflict` |

While **Overwrite** is the value, the row says under the control: "Overwrite
moves an existing file with the same name to the Trash when a download
completes." It does so whoever fixes the value (a variable, a flag, the
policy), with the note of who fixes it after it. Changing the value to
Overwrite asks first (Confirmation dialogs); a value fixed to it asks nothing,
since nothing changes.
| Look for published checksums | Switch | Off | `checksum.sidecar_discovery` |
| Keep history | Select: Forever, Days…, Items… (number field for the last two); a value that would remove downloads now asks first (Confirmation dialogs); the number is saved as every Settings number field is. When the engine refuses the value after the question is answered, the question stays open with the reason as an inline alert, error, at its top, and the field keeps what was typed; **Keep current setting** closes it and restores the saved value | Forever | `history.retention` |
| Clear completed | Button, confirmation dialog | — | — |

**Keep history** is a select and, for Days… and Items…, a number field beside it
(1 to 36,500 days; 1 to 1,000,000 downloads). Choosing Days… or Items… with no
number yet sends nothing until one is entered, applied on `Enter` or when the
field is left; with a number already there, choosing the other unit applies at
once, and so does Forever. A value that would remove no download, now or once
the clock is confirmed, is set without asking. A value fixed by a variable, a
flag, or the policy disables both controls, with the note of who fixes it. The
window words a refusal from `data.field` and `data.rule`, never from the
engine's message, under the row, and the field keeps what was typed:

| Rule | Message |
| --- | --- |
| `notARetention` | "Enter a number of days or downloads, or choose Forever." |
| `notACount` | "Enter a whole number." |
| `tooLarge`, `tooSmall` | "Enter a number of {days or downloads} from {min} to {max}." ({min} and {max} from `range`, in the system's number format) |

**Connections**

| Setting | Control | Range | Default | Key |
| --- | --- | --- | --- | --- |
| Per download | Stepper | 1–32 | 8 | `connections.per_job` |
| Per server | Stepper | 1–64 | 16 | `connections.per_host` |
| Total | Stepper | 1–256 | 64 | `connections.global` |
| Smallest segment | Select: 256 KiB, 512 KiB, 1 MiB, 4 MiB, 16 MiB | — | 1 MiB | `connections.min_segment` |
| Silent server timeout | Duration | 5 s – 10 min, longer than Show stalled after | 30 s | `connections.read_timeout` |
| Show stalled after | Duration | 1 s – 10 min, shorter than Silent server timeout | 10 s | `connections.stall_after` |
| Retries per source | Stepper | 0–50 | 10 | `retry.max_attempts` |
| Longest requested wait | Duration | 1 s – 24 h | 1 h | `retry.max_after` |

A Duration control is a stepper and a unit select (sec, min, hr; the units
the range reaches a whole one of, plus ms when a value set elsewhere uses
it). The value applies as typed, in the largest unit that holds it exactly,
so 60 sec reads back as 1 min. A value outside the range, or one that would
put Show stalled after at or past Silent server timeout, stays in the field
with the reason and is not sent.

**Limits**

| Setting | Control | Default | Key |
| --- | --- | --- | --- |
| Limit download speed | Switch, number, unit (KB/s, MB/s) | Off | `limits.download` |
| Limit upload speed | Same; shown once the torrent adapter is installed | Off | `limits.upload` |
| Presets | Editable list; used by the tray and the status-bar popover | 1, 5, 10 MB/s | `limits.presets` |
| Yield to other apps (`v1`, F-2.12; left out until built) | Switch: "Slows downloads when other apps need the network." | Off | `limits.auto` |

Limit download speed is the same control as the queue sheet's. The switch and
the unit apply when changed and the number on `Enter` or when left, like any
number field. A number typed with a unit of its own (`500k`, `5 MB/s`, read as
in the palette) takes it in place of the unit beside it, and on `Enter` or when
left the field shows the number and unit apart (`500` and KB/s); a number that is not a speed stays in the field with the
wording in "Refused speed limits" below and is not sent. Presets lists each as
"5 MB/s" with **Remove**, and a field with **Add** that takes a rate as typed
anywhere. The window sends the whole list and shows what the engine answers:
at most 8, slowest first, each once, so a repeat changes nothing and a ninth is
refused under the list. Both rows name where the value comes from as the other sections do
("Set in {file}.", or the variable or flag that fixes it, which disables
them), and **Restore defaults** resets both.

**Refused speed limits.** The window words them from the refusal's
`field` and `rule` ([ARCHITECTURE §9.3](ARCHITECTURE.md#93-errors)), with
bounds written as a rate, and shows each under the control that holds the
value, whichever control changed. A refusal whose rule the window does not know
shows the engine's message.

A refusal that carries `data.locked` (`{key, layer}`) is worded from the layer
alone, never from the engine's message, by the Settings window, the status bar
popover, the Custom… window, the palette, the queue sheet, and the tray: layer
`environment` is "Set by the {variable} variable.", `flag` is "Set by the --set
flag the engine started with.", and `policy` is "Set by your organization's
policy." The same sentences stand under a locked row in Settings.

| Rule | `field` `download`, `downloadLimit`, `limits.download` | `field` `limits.presets` |
| --- | --- | --- |
| `outOfRange` | "Enter a speed from {min} to {max}." | "Each preset must be from {min} to {max}." |
| `notARate` | "Enter a speed such as 5 or 500k." | "Enter a preset such as 5 or 500k." |
| `tooManyPresets` | — | "Keep at most {max} presets." |

**Proxies**

| Setting | Control | Default | Key |
| --- | --- | --- | --- |
| Mode | Radio: System, Manual, None; info line under it for System (the system's proxy, its configuration script, none, or unreadable); help "Changes apply to new connections at once, including those of downloads already running."; "Update checks use this computer's proxy settings, not these, for now." until the update check follows Bitwire's proxy setting. This is not built yet: until the system proxy is, the info line for System reads "Bitwire doesn't use this computer's proxy settings yet, so downloads connect directly." | System | `proxy.mode` |
| Type, host, port | Select (HTTP, HTTPS, SOCKS5), text, number; shown for Manual only; "Enter a host name or address, such as proxy.example.com.", "Enter a port from 1 to 65535.", and for a port the engine won't use "That port can't be used for a proxy. Enter another port."; Manual takes effect once both are valid ("Enter the proxy's host and port to use it."), and while Manual is saved and either is missing, under Host and Port: "Downloads can't connect until both a host and a port are set. Bitwire won't connect directly instead." (P-130); a Type or Resolve DNS chosen while a send is in flight goes out as soon as it answers, once the saved proxy has a host and a port (P-155); if the engine refuses that Type, the Type row reverts and shows the recorded refusal under it as a field message (error) until the next change (P-159), and a refused Resolve DNS does the same under its own row (P-165), as does each of the two when both were held in one change; "A host or port typed without the other stays in its field until Settings closes, and isn't used." | — | `proxy.manual.type`, `.host`, `.port` |
| User name, password | Text, password; Manual only; a saved password reads "Saved" with **Clear** and is never shown; stored via `CredentialPort`. This is not built yet: until it is, Settings has no User name or Password rows. | — | keychain |
| Resolve DNS through proxy | Switch, SOCKS5 only | On | `proxy.remote_dns` |
| Bypass | Text area, one per line: a host, `*.domain` or `.domain`, an address, or a CIDR range; loopback always goes direct; at most 256; shown for System and Manual; "Downloads from these go directly, not through the proxy."; "Line {n} isn't a host, a *.domain, an address, or an address range."; "There can be at most 256 bypass entries." | Empty | `proxy.bypass` |
| **Test proxy** | Button; connects through the settings in force to `example.com:443` within 10 s; result as an inline alert under it: "Connected through the proxy in 84 ms.", "This connection goes directly, not through a proxy.", or the reason it failed. This is not built yet: until it is, Settings has no **Test proxy** button. | — | — |

**Browser integration:** *Show the add dialog for captured downloads*
(select: Always, Only when needed, Never; default Only when needed;
client). Then one row per detected browser with icon, name,
status (Installed, Not installed, Needs repair), and **Install** (opens the
store page) or **Repair** (as `bitwire integrate browser`). Then *Capture
downloads larger than* (number and unit, `capture.min_size`, 1 MiB) and
*Site rules*: a list of sites set to Always or Never capture, with **Add**
and **Remove**.

**Categories:** table of name, extensions (tags), folder (path,
**Choose…**), and an edit button. Built-ins are editable, not deletable;
**Restore built-in categories** resets them. **Add category** opens a
sheet with name, extensions, folder.

The section has two rows, **Built-in categories** and **Your categories**,
each listing its setting's categories in their order (F-3.3), read from the
window's read of the settings, which the shared category list (§5 "Sidebar")
is made from. A category shows its name, its first six extensions and how many
more, and its folder (or that it is named after the category inside the
download folder), with **Edit…** and, for the person's own, **Remove**. The
built-in row ends with **Restore built-in categories**, behind a confirmation
(below); the person's with **Add category…**, disabled at 64 with "There can
be at most 64." There is no control to reorder the person's categories: they
are matched in the order they were added. **Restore defaults** resets both
lists.

**Edit…** and **Add category…** open one sheet, 480 pt wide: **Name**,
**Extensions** (a tag list: Enter or a comma adds what was typed, and Enter in the empty field saves the sheet like Enter in the other fields; a leading dot
and capitals are dropped and a repeat kept once; a word that is not letters and
digits, up to 16, is left out and named under the field), and **Folder** (blank,
or a full path, with **Choose…**). **Save** (**Add** for a new category) is off
while a name is wrong. The window checks the name before sending and says it
under the field: a name that is not 1 to 64 characters, cannot be a folder's
name, or that another category has (as the engine folds it, across both lists;
it says "A category named {name} already exists.", {name} being the existing
category's name as the sidebar shows it). It makes no check of the folder: what is a full path depends on the system the
engine runs on, so the engine decides, and its refusal shows under the field in
the words of its rule (P-102): "Enter a full folder path." for a path that is
not full, "Choose a folder that exists and that Bitwire can save to." for a
folder that is missing, is a file, or cannot be written to. An extension another
category lists is allowed, as the engine allows it; the field says which
categories list it. A new category's id is its name's lowercase letters and
digits joined by `-`, made unique with `-2`, `-3`, and so on (`category` where
the name has none). **Remove** reads how many downloads are in the category
and asks (below); while it reads, the row is busy ("Counting…") and every
**Remove** is off, so a press cannot start a second read. The read is the
first page of 1,000, and the question says "More than 1,000" when there is a
page after it. If it cannot be read the row says why and nothing is asked.

**Refused categories.** A refusal shows under the field of the category it
names. The engine names the list in `data.field` and the place in `data.path`
(`categories.user[2].name`), and no rule, so the window words each place from
its list and field alone: a name, "The engine didn't accept this name. Use 1 to
64 characters that can name a folder, and no name another category has."; extensions,
"The engine didn't accept these extensions. Use letters and digits, up to 16
each, and at most 64."; a folder, "This folder doesn't exist, or Bitwire can't
write to it."; a list as a whole, "The engine didn't accept your categories.
There can be at most 64." or "The engine didn't accept the built-in
categories." A refusal about a category other than the one the sheet is open
for (the engine checks every folder of the list it is given, so another
category's folder on an unmounted drive refuses this save) shows on that
category's row, which stays after the sheet is closed until something changes,
and in the sheet as an alert that names the category: "Nothing was saved. The
folder of {name} doesn't exist, or Bitwire can't write to it. Close this sheet
and fix it in its row." (a name, "The name of {name} isn't one the engine
accepts."; extensions, "The extensions of {name} aren't ones the engine
accepts."). The alert does not open that category's sheet, which would drop what
was typed. A removal the engine refuses keeps its dialog open and says in it,
as an alert, "{name} was not removed." and the same sentence about the category
the engine named. One the window has no sentence for shows the engine's message. A list a variable, a flag, or the policy fixes is worded from
its layer, as for every setting, and its controls are disabled, except that
**Edit…** reads **View…** and opens the category to be read: a sheet titled "View
{name}" with the name, every extension (the row shows six), and the folder, none
of them changeable, "{who fixes the list} Its categories can be read here, not
changed.", and only **Close**. When the limit note ("There can be at most 64.")
shows on a fixed list, the line saying who fixes the list follows it in the
same message.

**Edits that overlap.** Each list is sent whole, so the window sends one change
of a list at a time: a second change (a removal while a save waits for its
reply, say) waits for the reply and is made from the list as that reply left
it, not from the list the person saw when asking. A category's sheet that was
opened before another window removed the category refuses **Save** with "This
category was removed elsewhere." in the sheet, and does not add it back. A new
category whose id was taken in the meantime gets the next free one.

Restoring the built-in categories gives them Bitwire's names back, and the
engine refuses that while a category of the person's has one of those names
(it reads the lists together), at that category's entry. The window checks
first (the dialog table says what it shows); if the engine still refuses, the
dialog stays open and says, from `data.field` and `data.path` and not from the
engine's message, "Nothing was restored. {name} in Your categories has the name
of a built-in category. Rename it first." **Restore defaults** of the section
empties the person's list along with the built-in one, so it is refused only
when something fixes that list.

**Privacy**

Bitwire sends no usage statistics and no crash reports (F-7.3).

**Plugins** (v0.2; Browse v0.3)

List of installed plugins: icon, name, version, publisher with **Verified**
badge, status, enable switch. The badge is the app's own chip with its
icon, beside the publisher's name and never part of it: "Verified" only
when the engine checked the package's signature against a verified
publisher (PLUGINS §9.1; `publisher.isVerified`), and "Unverified" for
every other sideloaded plugin (§9.2), whatever its publisher's name says. Above it, **Install from file…** (hidden when
`plugins.allow_sideload` is false, when the engine refuses every package
from no registry, signed or not) and, from v0.3, **Installed** and
**Browse** tabs.

| Status | Row | Switch |
| --- | --- | --- |
| Enabled | Normal | On |
| Disabled | Normal | Off |
| Update needs approval | Info: "Update needs approval" | Unchanged |
| Disabled by faults | Error: "Turned off after repeated errors" | Off |
| Blocklisted | Error: "Removed by Bitwire: {reason}" | Off, disabled |

**Plugin page**, a drill-in with Back: icon, name, version, publisher and
badge, homepage link, enable switch, and **Sign in** when the plugin declares
`signInAction`; tabs **Settings** (the ui-schema form, in its groups),
**Permissions** (granted capabilities with scope and risk, including hosts
added through `url` fields, **Revoke** each; optional capabilities the
device lacks listed as "Not available on this device"),
**Activity** (plugin log, call count, faults in the last 10 minutes, peak
memory, last and next scheduled run with **Run now**, dropped events),
**About** (description, README rendered as text, license);
footer **Update** when available and **Uninstall…** (confirmation with
"Keep saved credentials", off).

Settings lists the **Plugins** section only while the engine has plugins
(PLUGINS §7.5), and the palette's "Go to Settings: Plugins" with it. A
plugin's name opens its page. A refused switch, grant, revoke, update, or
**Run now** says so in a toast ("Couldn't turn on {plugin}: {reason}"); a
**Install from file…**, which offers only `.bwx` files, installs nothing
by itself: it reads the chosen package with `plugin.inspect` and opens the
install review, and only the review's **Install** installs it, by the hash
the review read. A package Bitwire can't read shows "Couldn't install
{file}: {reason}" under **Install from file…**; an install refused from the
review shows the same words in the review, which stays open. A chosen
package whose name, or a folder's above it, isn't valid text is not read,
and an info toast with no action says "The file you chose has characters
Bitwire can't read in its name, or in a folder above it, so it wasn't installed.
Rename it, then install it again." (P-159; the picker gives one file; P-151's
words for a picker, "A file you chose has characters Bitwire can't read in its
name, or in a folder above it, so it wasn't added. Rename it, then add it
again.", stand for the add dialog's **Import file…** once it exists). The Settings tab
saves with **Save** and then reads "Saved."; it starts again when a secret
is saved elsewhere, as by **Sign in**, which runs the plugin's
`signInAction`. A plugin that is off reads "Turn on {plugin} to change its
settings."; one whose description fails its check reads "{plugin} sent
settings Bitwire can't show." Each capability has a title ("Connect to the
internet", "Use saved credentials", "Keep its own data", "Read downloaded
files", "Change downloaded files", "Use folders you choose", "Run
programs", "See and manage downloads", "Show notifications", "Open network
connections"), its scope in words, and its risk; a granted one offers
**Revoke**, a revoked one **Allow**. **Allow** on a revoked high-risk
capability asks first (PLUGINS §4: high-risk capabilities show an explicit
warning): "Allow {plugin} to {sentence}?" with the install review's sentence
for it, "You turned this permission off before.", an inline alert, warning,
"High risk: {plugin} can then {sentence}.", and the checkbox "I understand
this plugin can {sentence}", off, which **Allow** (primary) needs; **Cancel**
keeps it revoked. Activity shows the newest 200 log entries. **Save** with a `url` field whose `grant` would add a place the
plugin can't reach yet asks first, once the form's own checks pass: "Allow
{plugin} to connect to {places}?", body "{plugin} can then reach {places}.
You can revoke this in Permissions.", each place as it will be granted (the
host in Punycode, never a user name or password, and for `sockets` its
port, the scheme's default when the address gives none); **Allow**
(primary) saves, and the engine adds them. **Uninstall…** asks "Uninstall {plugin}?" and returns to the list.

| ui-schema type | Control |
| --- | --- |
| `string` | Text field, validated against `pattern` |
| `text` | Multi-line text field |
| `number` | Stepper within `min`/`max` |
| `bool` | Switch |
| `select` | Select; options from `optionsFrom` load with a spinner and an error row with **Retry** |
| `multiselect` | Checkbox list up to 6 options, multi-select combobox above |
| `list` | Editable list with **Add** and a remove button per row |
| `map` | Key/value table with **Add** and a remove button per row |
| `secret` | Password field reading "Saved" once set |
| `url` | URL field; with `grant`, saving a new place asks "Allow {plugin} to connect to {places}?" (**Cancel**, **Allow**) |
| `path` | Path and **Choose…**; the choice is the `files.fs` grant |
| `button` | Secondary button running the action; its effects apply (PLUGINS §7.4) |
| `info` | Read-only text |

Fields with `visibleWhen` hide while their predicate is false. A setting the
plugin rejects shows its message in an inline alert, error, atop the
Settings tab; the value reverts. Plugin columns appear in the job list
column picker under the plugin's name. Plugin forms (`show-form`,
`needs-input`) open as a sheet with the form's title, message, fields,
**Cancel**, and the submit label. Every sheet, form, and dialog that shows a
plugin's content starts its title with a line the app draws, "From
{plugin}" with the plugin icon, in a style no plugin text takes; the
plugin's own title follows it, so a form titled "Bitwire needs your
password" reads as the plugin's. A sign-in first asks "Sign in to
{plugin}?" as any link from a plugin does (below); **Open** opens the
browser and shows a sheet "Finish signing in to {plugin} in your browser."
with **Cancel**; it closes on success or after 10 minutes.

**Plugin surfaces in the main window.** A plugin's context actions are
listed, with the labels it gives, when their `when` holds for every
selected job (PLUGINS §7.3), and act on all of them; they are left out
while the engine is away. The palette's **Plugin actions** follow
**Commands** in the empty palette too. A plugin panel leaves out a row
the job has no value for, and a panel with none; a `url` row shows its
address as text with **Open** beside it when it is an `http` or `https`
address. **Answer…** opens the job's question as a plugin form whose
submit sends `job.answer`; a question that fails its check shows the
toast "{plugin} asked a question Bitwire can't show." **Turn on
{plugin}** sends `plugin.enable`; a refusal shows "Couldn't turn on
{plugin}: {reason}". A download a plugin failed with `auth_required`
(`job.plugin` names it, PLUGINS §7.5), while that plugin runs and declares
`signInAction`, shows the alert "{plugin} needs you to sign in." with
**Sign in to {plugin}** in place of the app's own: it runs the action with
the download's id, as the plugin page's **Sign in** runs it (the question
naming the host, then the browser and the sheet). Once `plugin.changed` says
that sign-in is `done` and its effects ran, the window reads the failed
downloads from the engine (`job.list`) and retries, in one `job.retry`,
every one that plugin failed with `auth_required`, the one the sign-in was
started from among them: a person signs in once, and every download that
waited on that sign-in goes on. A failed download stays failed until a
person's action retries it (F-2.3), and the sign-in begun from a download's
alert is that action for each download that waits on it; one begun from the plugin page retries nothing, and so
does one that failed or expired (it says so as below) or was cancelled at
the question or the sheet. What the window shows or selects by then
changes nothing: a download removed meanwhile, or no longer failed, is not
retried and nothing is said. When one is removed or retried elsewhere
between the read and the retry, an engine that refuses the whole
`job.retry` for it (`not_found`), or stops there (`invalid_state`), has the
window read the failed downloads again and retry the rest, once; an engine
that skips such a download needs nothing more. A refused retry shows "Signed in to {plugin},
but Bitwire couldn't retry its downloads: {reason}". A plugin turned off or
uninstalled while its sign-in is asked about or open ends it: the question
or the sheet closes, "Signing in to {plugin} stopped: it was turned off."
(or "…: it was uninstalled.") shows, and nothing is retried. Sign-ins are
kept apart by their id: a second one's question waits until the one asked
before it is answered, the questions coming one at a time in the order
they came, and each sign-in opened waits for its own end, which closes it,
performs its effects, and retries what it was begun for, whichever sheet
is showing; the sheet shows the oldest still open, out of the way while
a question is asked so only one asks at a time, and **Cancel** closes only
that one. A sign-in begun from a form the sign-in action showed is
begun from the download as the action was. A plain link a plugin asks to
open while a question is asked is dropped, so the question can't change
under the pointer. The sign-in sheet is titled "Sign in to {plugin}";
**Cancel** only closes it (the engine ends the flow), a failed sign-in
shows "Signing in to {plugin} didn't finish.", an expired one "Signing in
to {plugin} stopped after 10 minutes.", and a browser that can't be
opened "Bitwire couldn't open the sign-in: {reason}". `revealJob` from
the Settings window does nothing, as that window has no list.

**Plugin field messages.** A value the client refuses shows under its
field once the field was edited or the form was sent, and focus goes to the
first refused field when a send is stopped: "Enter a value." ("Choose an
option." for a select, "Choose a folder." for a path), "This isn't in the
form the plugin expects.", "Use at least {n} characters.", "Use at most {n}
characters.", "Enter a number.", "Enter {min} or more.", "Enter {max} or
less.", "Enter a value in steps of {step}.", "Choose one of the options.",
"Use at most {n} entries.", "Checking these entries against the plugin's
pattern takes more than {n} steps, the most Bitwire spends on one field. Use
fewer or shorter entries." (PLUGINS §7.5),
"Entry {n} isn't in the form the plugin expects.", "Key {n} is empty or isn't in the form the plugin expects.",
"Key {n} is used twice.", "Entry {n} is longer than {max} characters.",
"Key {n} is longer than {max} characters.", "The value of key {n} is
longer than {max} characters." (each at most 4,096 characters, PLUGINS
§7.5), "Enter a full address, such as
https://example.com.", "Use an address that starts with {schemes}.",
"Take the user name and password out of the address. Enter them in the
plugin's password or token field instead." (a `url` field's address with
either, which only a secret field holds, PLUGINS §7.5), "Add
the port to the address, such as example.com:7000." (a `sockets` field's
address whose scheme has no default port, PLUGINS §4), "Use a port from 1
to 65,535." (port 0). A value
the engine refuses shows its words under the field until the field changes.
A saved value that breaks a rule added after it was saved shows its message
from the start, and while it is left as it is **Save** sends the other
fields and the engine keeps it; a saved address that held a user name or
password shows without them, with the note "Bitwire took the user name and
password out of this address. Enter them in the plugin's password or token
field." until the field is edited (PLUGINS §7.5 "Saved values under later
rules").
An option source that is loading reads "Loading choices…"; one that failed
reads "Couldn't load the choices: {reason}" with **Retry**. A select with
nothing chosen reads its placeholder, else "Choose…". A form whose plugin is
turned off or removed while it is open keeps what was typed, locks its
fields and its submit button, and says "{plugin} was turned off, so this
form can't be sent." or "{plugin} was removed, so this form can't be
sent."; turning the plugin on again unlocks it. An update of the plugin
gives an open form the new description's fields, keeping the values of
fields that kept their id and type, and leaves a locked form locked; when
the new description fails its check, the form locks for good and says
"{plugin} sent settings Bitwire can't show." A send or a `button` that
fails for another reason shows an alert in the sheet: "{plugin} couldn't do
this: {reason}", "{plugin} isn't allowed to do this: {reason}" with **Open
Permissions**, or "This didn't go through: {reason}".

**Plugin actions and effects.** A context action, a global action, and a
`button` field run at once; their effects follow in order (PLUGINS §7.4,
§7.5). A failed action shows the toast "{plugin} couldn't run {action}:
{reason}". A toast effect shows the plugin's message in the app's toast,
which has no tone, so `tone` changes nothing shown. `copy-text` copies
without a toast of its own (the plugin adds one if it wants); a failed copy
shows "Couldn't copy the text: {reason}", a failed open "Bitwire couldn't
open the link: {reason}". Before a link or a sign-in from a plugin opens,
a dialog names where it goes, as the browser's own consent dialogs do:
title "Open a link from {plugin}?" (or "Sign in to {plugin}?"), body
"{plugin} wants to open {host} in your browser." with the host as the
address names it (Punycode, never a user name or password) and its port
when the address gives one, and **Cancel** and **Open** (primary). Only
**Open** opens it; a sign-in that is cancelled is not started. An effect the client refuses says so in a toast:
"Bitwire didn't open a link from {plugin}: only web links open.",
"Bitwire didn't open the sign-in from {plugin}: only web links open.",
"{plugin} sent a form Bitwire can't show.", "{plugin} sent more text than
Bitwire copies." The plugin list is read again on each `plugin.changed`
that adds, removes, turns on or off, updates, or faults a plugin, and after
a `refresh` effect; a list that fails to load before it ever loaded tries
again after 1 s, doubling to 30 s, as the detail pane's tabs do, and one
that fails to load again keeps what it showed until the next change. Each
plugin's description is read on its own and its contributions show as it
arrives; one lost to a dropped engine link is asked again on the same
backoff, and one the engine or the plugin refuses turns that plugin's
contributions off.

**Install review** (sheet): title "Install {name}?"; version and
publisher line with the Verified badge, or for a package not signed by a
verified publisher the Unverified badge and an inline alert, warning,
"Unverified plugin. Bitwire can't confirm who made it."; the description; one row per
capability with icon, sentence, and risk chip (PLUGINS §4):

| Capability | Sentence |
| --- | --- |
| `network` (hosts) | "Connect to {hosts}" |
| `network` (`*`) | "Connect to any website" |
| `network` (`local`) | "Connect to devices on your network: {hosts}" |
| `network` / `sockets` (`url` field) | "Connect to servers you enter in its settings" |
| `sockets` | "Open direct connections to {hosts}:{ports}, bypassing your proxy" |
| `credentials` | "Store secrets ({keys}): {purpose}" |
| `storage` | "Store up to {quota} of its own data" |
| `files.read`, `files.write` | "Read / change the files of downloads it processes" |
| `files.fs` | "Access folders you choose" |
| `exec` | "Run programs on this computer: {programs}" |
| `engine.jobs` | "See your downloads" (`read`), "See, add, and label downloads" (`write`), "Control and remove your downloads and speed limits" (`control`) |
| `notify` | "Show notifications" |

Optional capabilities carry an "Optional" chip, and one the device lacks
"Not available on this device". The sheet also lists what the plugin adds,
one line each: "Link resolver: {name}", "Downloads over {name}",
"Processes finished downloads: {name}", "Verifies downloads: {name}",
"Signs requests: {name}", "Event handler: {name}", "Sends alerts about your downloads: {name}", "Background task
{name}, every {interval}", and "Actions and settings in Bitwire". High-risk capabilities add an inline alert, warning, "High risk: {plugin}
can {sentences}.", and **Install** stays disabled until "I understand this
plugin can {sentences}" is checked. Buttons: **Cancel**, **Install**
(primary).

An update adding capabilities posts an OS notification "{plugin} update
needs your approval"; the plugin page's **Update to {version}…** opens its
sheet, "Update {plugin} to {version}?", "{plugin} {version} asks for new
permissions. Until you approve them, {plugin} {current version} keeps
running.", which lists only the new capabilities (`update.newCapabilities`),
each as in the install review, with the same high-risk alert and "I
understand…" checkbox, and **Keep current version** and **Approve and
update** (primary), which the checkbox gates and which updates to the
version the sheet named (`plugin.update { id, version }`), even when
another was offered since. An offer that says it adds capabilities
(`addsCapabilities`) but lists none, or lists some but says it adds none,
also opens the sheet, with the inline alert, error, "Bitwire can't tell
which permissions {plugin} {version} asks for, so it can't update it." in
place of the list, and **Approve and update** off. Auto-disable after 5 faults
in 10 minutes posts an OS notification; the plugin page shows an inline
alert with **Turn on again** and **View activity**.

**Browse** (v0.3), as F-6.3 says: a search field ("Search plugins"); a **Kind** filter (Finds files on pages, Adds a way to download, Works on finished files, Checks files, Sends alerts, Reacts to downloads, Runs on a schedule, Signs requests); **Sort** (Best match, Name, Recently updated). Plugins that can't run on this system are hidden; one needing a newer Bitwire shows "Needs Bitwire {version} or later" and can't be installed. Each result shows its icon, name, publisher with the "Verified" badge, one-line description, kinds, and **Install** or **Installed**, with no download counts. A result opens the plugin's page with **Install** (the install review) and **Report…**. A failed refresh shows an inline alert, error, "Couldn't reach the plugin registry: {reason}. Showing the list from {time}."; an index past 7 days disables Browse with "The plugin list is out of date and couldn't be renewed: {reason}." This is not built yet: until it is, Settings → Plugins has no Browse.

**Remote access** (v0.4)

| Setting | Control | Default | Key |
| --- | --- | --- | --- |
| Allow remote access | Switch; turning on asks: "Allow other devices to control Bitwire?" / "Bitwire will accept connections on {address}. Each device needs a pairing code." / **Keep off**, **Turn on** | Off | `remote.enabled` |
| Listen on | Select: **This computer only** (`127.0.0.1`), **Local network** (all interfaces), **Custom…** (address and port) | This computer only, port 8617 | `remote.listen` |
| Web address | Read-only URL with **Copy**, **Open** | — | — |
| Certificate | "Self-signed · fingerprint {fp}", **Use my certificate…** (certificate and key files), **Regenerate** (confirms: "Paired apps will need to pair again.") | Self-signed | — |
| Paired devices | Table: name, access level, created, last used, **Revoke** (confirms); **Pair a device…** below | Empty | `tokens` |

**Pair a device** (sheet): step 1, device name and access level as a
segmented control, each with a description: **View only** (`read`, see
downloads), **Control** (`control`, add, pause, remove), **Full**
(`admin`, also settings and pairing); default Control; **Create**. Step 2:
QR code (address, certificate fingerprint, token), the web address with
**Copy**, the access code in monospace with **Copy**, and a field message,
warning, "This code is shown only once."; **Done**.

**This browser** (web UI only): device name, access level, **Sign out**.


**Advanced**

| Setting | Control | Default | Key |
| --- | --- | --- | --- |
| Reserve disk space up front | Select: Automatic, Always, Never | Automatic | `storage.preallocate` |
| If the server's file changes | Select: Restart, Fail, Keep going | Restart | `resume.on_remote_change` |
| Skip certificate checks for | Host list under an inline alert, warning: "Downloads from these hosts aren't protected against tampering."; see below | Empty | `tls.insecure_hosts` |
| Stop engine when idle | Select: 5 min, 10 min, 30 min, Never | 10 min | `engine.idle_exit` |
| Restart engine | Button ([Engine connection](#engine-connection)) | — | — |
| Data folder | Read-only path, **Reveal** | — | — |
| Export diagnostics | **Export diagnostics…** opens the sheet "Save diagnostics?": "This file helps find a problem in Bitwire. It holds versions, your system, changed settings, counts, and Bitwire's logs, and never a link, a file name, or a sign-in. Nothing is sent: you choose where to save it.", **Show summary** (the summary exactly), **Cancel**, **Save…** (primary; the system's save dialog in Downloads, the default name). Saved: toast "Diagnostics saved" with **Reveal**; failed: toast "Bitwire couldn't save the diagnostics: {reason}." With the engine away it is made without the engine's parts. This is not built yet: until it is, Settings → Advanced has no Export diagnostics button | — | — |
| Experimental features | A switch per flag with its description | Off | `experimental.*` |
| Reset all settings | Button, confirmation dialog | — | — |

*Stop engine when idle* lists a time set elsewhere, such as `"2h"` in
`config.toml`, first, as it is written.

*Skip certificate checks for* lists one host per row with **Remove**, or
"No hosts." when empty, then a text field (placeholder "Host name or IP
address") and **Add…**. Add checks the text first, with the reason as a field message:
"Enter a host name, such as nas.local." (blank), "Enter each host by its
full name. Wildcards aren't allowed.", "Enter the host name alone, without
https://, a port, or a path.", "Enter a host name or IP address, such as
nas.local or 192.168.1.20.", "{host} is already on the list."; the
engine's reason when it refuses. Then it confirms (NFR-S1): "Skip
certificate checks for {host}?" / on macOS and Windows "Bitwire won't
check whether {host}'s certificate is trusted, but still refuses one its
issuer withdrew. Downloads from it aren't protected against tampering.",
on Linux "Bitwire won't check {host}'s certificate. Downloads from it
aren't protected against tampering." / **Cancel**, **Skip checks**. **Remove** does not ask. A list from
`config.toml` shows an info line "Set in {path}." so the file that turns
checks off is always named. Matching rules are in
[ARCHITECTURE §12.3](ARCHITECTURE.md#123-security) ("Insecure hosts").

`credentials.backend` is not shown on desktop installs, which always use
the OS keychain; the file vault is for headless installs.

`settings.get` says which layer each value comes from: default, `config.toml`
(with its path), stored, a `BITWIRE_*` variable (with its name), `--set`, or
the managed policy ([ARCHITECTURE §12.4](ARCHITECTURE.md#124-configuration)).
A value that a variable, `--set`, or the policy sets cannot be changed in the
window: its control is disabled, and under it an info line reads "Set by the
{name} variable.", "Set by the --set flag the engine started with.", or "Set
by your organization's policy." A locked setting has no other badge, and
**Restore defaults** and **Reset all settings** leave it as it is. Values from
`config.toml` or the defaults can be changed, which stores the change over
them.

On Linux and Windows the engine reads `config.toml` from the config folder
([ARCHITECTURE §8.2](ARCHITECTURE.md#82-platform-directories)), not the data
folder. When the data folder still holds a `config.toml`, the General section
opens with an info alert: "Bitwire no longer reads {file}. It reads {path}:
move your settings file there to use it." **Dismiss** hides it for good on
this device. Nothing is moved or deleted.

While the engine reads a `config.toml` that others may read and that it
couldn't make private (`startWarnings` `config_not_private`, P-139), the
General section opens with an inline alert, warning: "Other people on this
computer can read Bitwire's settings file, {path}, and Bitwire couldn't make
it private: {reason}. Have its permissions set so only your account can read
it." With no reason, the sentence ends at "private.". {path} is written in
full; the engine gives the path and the reason as typed data. It has no
action. No toast and no notification.

- **Accept:** every control's change is observable through `settings.get`
  within 1 s; with the engine stopped, Appearance stays editable and engine
  settings are disabled; an invalid value leaves the previous value in
  effect.

#### Job editor

| Property | Value |
| --- | --- |
| Opened by | **Edit…** in the context menu, the detail pane's **⋯**, and the Request tab (not for a finished job: the tab is about request options, which a finished job no longer takes; its category is edited from the menu, the **⋯**, or `⌘/Ctrl+E`), `⌘/Ctrl+E` |
| Available for | `Queued`, Downloading, `Waiting`, `Paused`, `Failed`; a lone `Complete` job, for its category alone |
| Form | Modal sheet on the main window, 520 pt wide |
| Commit | **Save** and **Cancel**; `Enter` saves, `Esc` cancels |

Fields, top to bottom: Name; Folder (path, **Choose…**); Queue (select);
Category (select, below); Speed limit (switch, number, unit); Connections (stepper 1–32, empty means
"Use default ({n})", where {n} is `connections.per_job`); Checksum (as in the
add dialog); **Advanced**, collapsed: headers (key/value list), cookies,
sign-in (below), user agent, referrer.

**Sign-in** in the editor: when the job has one, the engine reports only its
kind and whether `http` is allowed (`job.get` `request.credentials`), so the
fields read "Saved" and cannot be typed in (User name and Password, or Token),
with **Replace…** and **Remove**, as headers and cookies have them. **Replace…**
starts empty fields of the same kind, with the same say on `http`, and focus
in the first. Nothing typed over a saved sign-in sends nothing; **Remove**
sends `credentials: null` on **Save**. As with the other saved secrets, it is
read when the sheet opens: no event reports a change of a job's request
options. A sign-in is typed for one site: when the job's link moves to
another site while the sheet is open (the link updated elsewhere), a sign-in
typed before is not sent, the field says "The link changed to {origin}. Type
the sign-in again to send it there." and **Save** does not offer it until the
person types it again. Everything else is as in the add dialog's **Sign-in**.

The Checksum field
holds the one the user gave, written `algorithm:hex`, and **Save** replaces it;
clearing the field removes it. Checksums from the server or a sidecar file are
not editable. With several jobs selected only Folder and Queue appear; a field
whose values differ shows "Mixed" as placeholder; fields left untouched are
not applied.

**Category.** The select of the add dialog: **Automatic**, written
"Automatic ({category})", then every category. For a job the rules sorted it
shows Automatic with the job's category and says "Chosen from the name and
type of the file."; for one set by hand (`isCategoryChosen`) it shows that
category and says "Chosen by hand. Choose Automatic to go back to the rules."
**Save** sends the category chosen, or `null` for Automatic, so the name and
the media type decide again; for a job set by hand, or once its Name has been
changed in the sheet (the engine sorts a job again when it is renamed),
Automatic shows the category the rules would give the name typed and the media
type now. A lone finished job
(**Edit…** is listed for one finished job, not for several) opens a sheet with
this field alone, whose **Save** sends only the category (F-3.3). A refusal
(`data.field` `category`) shows "This category no longer exists. Choose
another, or Automatic." under the field, with **Save** disabled until it is
changed. Category follows the job as the sheet's other fields do, with no
"Changed elsewhere" hint. A key an input method is composing with does nothing
in the select.

While the sheet is open, a change to the job elsewhere (`job.updated`) is
followed. A field the person has not touched, or has typed back to what the
job had, shows the job's new value; a field they changed keeps their text.
**Save** compares each field with the job as it is now, so a value the job has
since come to have is not sent again and one that still differs is. This holds
for Name, Folder, Queue, Checksum, Speed limit, and Connections. User agent,
referrer, headers, and cookies are not in the job's events: they are what the
sheet read when it opened, and **Save** compares with those. A job that is
removed while the sheet is open (`job.removed`) leaves the sheet showing it as
it was last seen, with the warning alert below and **Save** disabled.

A one-job sheet whose job completes while it is open (`job.updated`) becomes the
sheet of a finished job: it shows the info alert "This download finished; only
its category can change." and the Category field alone, and what was typed into
the fields it no longer shows is neither checked nor sent. **Save** works for
the category.

The Category select is a button that `Enter` opens, and the sheet of a finished
job has no other field to press `Enter` in. There, `Enter` on the select opens
its list until a category has been chosen, and saves it from then on.

When **Save** would overwrite a value that changed elsewhere after the person
typed (a field they changed whose job value is now neither what it had when
they started nor what they typed), the field shows the hint "Changed elsewhere
to {value}" in the info style, under it: for Name, Folder, Queue (the queue's
name), Checksum, Speed limit ("no limit" when it was taken off), and
Connections. It does not block **Save**, and goes when the field is typed back
to the job's value. User agent, referrer, headers, and cookies are never
shown this way; their values are secrets or not reported.

**Request options.** The engine never reports a header or cookie value, so the
sheet cannot show one. It reads the job's saved options when it opens
(`job.get` with `include: ["request"]`) and Advanced shows them as follows:

- **Headers** and **Cookies**, when the job has some saved, read "{n} headers
  saved: {names}. Values are not shown." and "{n} cookies saved: {names}.
  Values are not shown." (one: "1 header saved: {name}. Its value is not
  shown.") with **Replace…** and **Remove**. **Replace…** opens the same fields
  as the add dialog, empty, and a **Keep saved** button; **Save** then sends
  what was typed in place of everything saved (a replaced header list holds
  the whole list, since the engine replaces it whole), and sends nothing for an
  option left empty. **Remove** says "Headers will be removed when you save." with
  **Keep** to undo; **Save** then removes them. With nothing saved the
  fields are shown empty.
- **User agent** and **Referrer** show what is saved and are plain fields;
  emptying one returns it to Bitwire's own or to none. The engine reports a
  referrer as its origin only (its path and query can name a private page),
  so the field shows that and says "Only its site is shown; the page is kept
  unless you change it." A referrer left untouched is not sent again.
- **Connections** shows the job's own limit, empty for none. Emptying it
  returns the job to the setting.
- **Speed limit** shows the job's own limit, off for none, as in the add dialog.
- Only what differs from what is saved is sent, in the same `job.update` as the
  other fields. For a download that is running (Starting, Resolving,
  Downloading) Advanced says "A running download keeps the options it started
  with; pause and resume it to use the new ones."
- Nothing typed in a header or cookie field is kept once **Save** has been
  pressed successfully or the sheet is closed.

The engine checks the name and the folder when **Save** is pressed, before
it changes anything. A refusal (`invalid_input`, or `storage` with
`permission_denied`) shows under the field it concerns, with **Save**
disabled until that field is edited: a taken name (`data.takenName`) under
Name, a folder Bitwire can't write to under Folder, and any other refused
check under the field that changed. It shows as the "Couldn't move the file"
alert instead when several fields changed, or when the field it concerns is
not the one that changed, with the field message as its reason ("Couldn't
move the file: a file named {name} already exists in this folder."). Any
other failure is the "Move failed" alert. With
several jobs, they are saved in list order and the first refusal stops the
rest.

Saving a new folder or name for an active job pauses it, moves the partial
file, and resumes it. **Save** shows a spinner and "Moving…" until the move
completes; the sheet then closes.

| Situation | Component | Text | Save |
| --- | --- | --- | --- |
| Name taken in the folder (the engine refuses on **Save**) | Field message, error, under Name | "A file named {name} already exists in this folder." | Disabled |
| Folder not writable | Field message, error, under Folder | "Bitwire can't write to this folder." | Disabled |
| Another check refused | Field message, error, under the field that changed | "{reason}." | Disabled |
| A request option refused | Field message, error, under Headers, Cookies, User agent, Referrer, or Connections, whichever `data.field` names; for a header, under its row, with that row's name or value marked | The window's words from `data.field` and `data.path`: "Header 2's name can't be used. Use letters, digits, and !#$%&'*+-.^_`\|~ only, and not a header that Bitwire or another option sets, such as Host, Range, or Cookie.", "Header 2's value can't be used: it must be printable ASCII, at most 8 KiB.", "This referrer can't be used: it must be an http or https address without a user name or password, at most 8 KiB." and likewise for the others | Disabled until an option or field is edited |
| Saving options failed because the keychain did (`data.error.detail`) | Inline alert, error, top of the sheet | "Couldn't save the changes: keychain unavailable." or "…: saved cookies unreadable." | Sheet stays open |
| Saving options failed for a reason that names no option | Inline alert, error, top of the sheet | "Couldn't save the changes: {reason}." | Sheet stays open |
| Saved options could not be read | Inline alert, error, in Advanced | "Bitwire couldn't read this download's saved options: {reason}", where {reason} for a keychain failure is "keychain unavailable" or "saved cookies unreadable" and otherwise the engine's reason | Enabled for the other fields |
| Too little space in the new folder | Field message, warning, under Folder | "{volume} has {free} free; this download needs {remaining}." ("these downloads need" for several) | Enabled |
| Move failed | Inline alert, error, top of the sheet | "Couldn't move the file: {reason}." | Sheet stays open; job stays in its old folder, paused |
| A job was removed while the sheet is open | Inline alert, warning, top of the sheet | "This download was removed, so there is nothing to save." With several jobs: "1 of these downloads was removed. Close this sheet and edit the rest again." ("{n} of these downloads were removed.") | Disabled |
| Saved | None | — | Row and detail pane update |

#### Confirmation dialogs

Modal alert dialogs. The safe button is the default and answers `Enter` and
`Esc`; the destructive button uses the destructive style and sits on the
platform's trailing side. No "Don't ask again". Files go to the Trash or
Recycle Bin, never deleted outright; partial data, unusable outside Bitwire,
is deleted.

| Trigger | Title | Body | Checkbox (default) | Buttons |
| --- | --- | --- | --- | --- |
| Cancel (incomplete) | "Cancel {name}?" / "Cancel {n} downloads?" | "{size} downloaded so far." | "Delete downloaded data" (on) | **Keep downloading** / **Cancel download** |
| Remove (finished) | "Remove {name} from the list?" / "Remove {n} downloads from the list?" | "The file stays on disk unless you choose otherwise." | "Move the file to the Trash" (off) | **Keep** / **Remove** |
| `Delete` on a mixed selection | "Remove {n} downloads?" | "{k} are still downloading and will be cancelled." | Both above, same defaults | **Keep** / **Remove** |
| Re-download | "Download {name} again?" / "Download {n} downloads again?" | "The {size} already downloaded will be discarded." | — | **Keep** / **Download again** |
| Clear completed | "Clear {n} completed downloads?" | "The files stay on disk." | — | **Keep** / **Clear** |
| Keep history, to a value that removes downloads now or once the clock is confirmed | "Remove downloads older than {n} days from history?" ("…older than 1 day…"), or "Remove all but the last {n} downloads from history?" ("Remove all but the last download from history?"), from the new value | "{n} downloads will be removed from history. The files stay."; one: "1 download will be removed from history. The file stays."; while the engine watches the clock (`pending`), a second sentence: "{p} more will be removed once Bitwire has confirmed this computer's clock, after about {m} minutes of running."; one: "1 more will be…"; with none now: "No downloads are removed now. {p} will be removed once Bitwire has confirmed this computer's clock, after about {m} minutes of running. The files stay." ({n} is `count` and {p} is `pending.count` less `count`, from `history.countExpired` for the new value; {m} is `pending.remainingSeconds` in whole minutes, rounded up (one is written "1 minute"); none now and none pending: the value is set at once, with no dialog). While the change waits on the engine, **Remove from history** keeps the focus, reads "Removing…", and can't be pressed again; the field behind the question shows the number asked about, and **Keep current setting** puts the saved one back. A **+** or **−** press that leaves the field commits what was typed without stepping it. | — | **Keep current setting** / **Remove from history** |
| Delete queue | "Delete the queue {name}?" | "Its {n} downloads move to the {default} queue."; one: "Its 1 download moves to the {default} queue."; none: "It has no downloads." ({default} is the Default queue's current name) | — | **Keep** / **Delete queue** |
| Remove category | "Remove {name}?" | "{n} downloads in it will go to the category their names give them. A category you chose by hand for them is forgotten. Files already saved stay where they are; those not yet started that sorting put in its folder go to the folder of the category they get."; one: "1 download in it will go to the category its name gives it. A category you chose by hand for it is forgotten. A file already saved stays where it is; if it hasn't started and sorting put it in this folder, it goes to the folder of the category it gets."; none: "No downloads are in it."; past the first page of 1,000: "More than 1,000 downloads in it will go to the category their names give them. A category you chose by hand for them is forgotten. Files already saved stay where they are; those not yet started that sorting put in its folder go to the folder of the category they get." | — | **Keep** / **Remove** |
| Restore built-in categories | "Restore the built-in categories?" | "Their names, extensions, and folders go back to Bitwire's. Your own categories stay."; when one of the person's categories has the name of a built-in one's default: "Restore unavailable until you rename {names} in Your categories: it has (they have) the name of a built-in category this would restore." and **Restore** is off; when that list is fixed by a variable, a flag, or the policy: "Restore unavailable: {names} in Your categories has (have) the name of a built-in category this would restore, and that list can't be changed here. {who fixes it}" | — | **Keep** / **Restore** |
| Restore section defaults | "Restore defaults for {section}?" | "Your changes in this section will be lost."; in Categories, when the person's list is fixed (so it is not emptied) and has such a name, the text above for a fixed list, and **Restore** is off | — | **Keep** / **Restore** |
| Reset all settings | "Reset all settings?" | "Queues, categories, and downloads are not affected." | — | **Keep** / **Reset** |
| Uninstall a plugin (PLUGINS §7.5) | "Uninstall {plugin}?" | "{plugin} and the data it keeps are removed from this device." | "Keep saved credentials" (off) | **Keep plugin** / **Uninstall** |
| Change "When a file already exists" to Overwrite | "Overwrite existing files?" | "Overwrite moves an existing file with the same name to the Trash when a download completes. This applies to every download you add, including suggested names, quick add, and clipboard adds." | — | **Keep current setting** (the value stays as it was) / **Use Overwrite** |

In Settings → Categories, **Remove** and **Restore** hold the question open while the engine is asked: **Keep** is off and `Esc` does nothing, since closing would not stop the change. A refusal that comes back is shown in the question, with the focus on **Keep**, which works again. The pressed button keeps the focus and reads "Removing…" or "Restoring…". Every section's **Restore defaults** question holds the same way, its button reading "Restoring…". The other held buttons read "Overwriting…", "Skipping…", "Deleting…", "Re-downloading…", and, on the cancel-only question, "Canceling…".

A finished download whose file another download replaced (`fileReplaced`) has
no file of its own to trash: the engine leaves the new file alone. When every
finished download removed is such a one, the dialog has no "Move the file to
the Trash" check and its body adds "Another download replaced this file, so it
is left alone." ("Other downloads replaced these files, so they are left
alone."); when only some are, the check reads "Move {n} of {m} files to the
Trash" and the body adds "{k} of them were replaced by other downloads and are
left alone."

After confirming:

| Action | Toast | Action |
| --- | --- | --- |
| Remove, file kept | "Removed {n} downloads."; one: "Removed 1 download." | **Undo** |
| Remove, file to Trash | "Moved {n} files to the Trash."; one: "Moved 1 file to the Trash." | **Undo** (restores rows and files) |
| Remove, some files to Trash (others replaced) | "Removed {n} downloads. Moved {k} files to the Trash."; each count takes its own form ("Removed 1 download. Moved 1 file to the Trash.") | **Undo** |
| Remove to the Trash, some files would not go | "Removed {n} downloads. Moved {k} files to the Trash. {m} files stayed in their folders." ("1 file stayed in its folder." for one); with no file moved, "Removed {n} downloads. {m} files stayed in their folders." | **Undo** |
| Clear completed | "Cleared {n} downloads."; one: "Cleared 1 download." | **Undo** |
| Cancel | None; partial data is deleted | — |
| Cancel, some partial data would not be deleted | "Canceled {n} downloads. The partial data of {m} downloads stayed in their folders." ("The partial data of 1 download stayed in its folder." for one) | **Undo** |

Each count reads in the singular for one: "Removed 1 download.", "Moved 1
file to the Trash.", "Canceled 1 download."

**Undo** on these toasts:

- It is offered while the toast shows, in whichever window showed it, as
  the toast's button and as `⌘/Ctrl+Z`, which runs the newest toast's
  **Undo** unless focus is in a text field. The engine keeps a removal for
  60 s on its own clock, and until it stops; Undo after that shows the
  toast "Bitwire couldn't undo: {reason}".
- It brings back every job the toast counts, with its id, state, queue, and
  place in the queue. A job that was running queues again; one whose queue
  was deleted meanwhile joins the Default queue. Until the removal is final,
  no new or renamed download takes a removed job's file name. A finished
  job comes back as just completed for the history's retention (F-3.4).
- The rows come back unselected, and the selection stays as it is: the
  person may have selected other rows since.
- Files moved to the Trash go back to the names they had, on every
  system, and a folder deleted since is made again. Undo never replaces a
  file: one that has the name by then keeps it, and the restored file stays
  in, or goes back to, the Trash. When a file cannot come back that way, or
  because the Trash no longer holds it (it was emptied, or the file was
  moved out), the row still comes back, and a second toast says "Bitwire
  couldn't bring back 1 file from the Trash." / "Bitwire couldn't bring
  back {n} files from the Trash.", with no action.
- One **Undo** covers the whole removal, however many engine calls the
  window split it into (an engine call takes at most 250,000 jobs; each
  later call joins the first one's Undo). The engine brings the jobs back
  1,000 at a time, each thousand at once; if one thousand cannot come
  back (the database refuses, say), those before it stay back, the toast
  "Bitwire couldn't undo: {reason}" says so, and the rest stay removed
  under the same Undo, their names still kept for them, so **Undo**
  again, while the removal is kept, brings back the rest.
- A removed download whose file would not go to the Trash, or whose
  partial data would not be deleted, is still removed; its data stays
  where it was, the toast says how many stayed in their folders (never
  why: the engine's reason is not shown), and **Undo** brings it back.
- Cancel has none when its partial data is deleted at once; when some
  would not be deleted, the toast above says so and offers **Undo**,
  which brings back the canceled downloads whose data stayed. Neither has
  **Forget job** (F-7.3).

#### Command palette

| Property | Value |
| --- | --- |
| Opened by | `⌘/Ctrl+K` |
| Form | Floating panel over a dimmed main window, 560 pt wide, its top at one third of the window height; search field and up to 8 whole result rows, group headings not counted, then the list scrolls, ending on a whole row at rest at the top and the end of the list and after a keyboard move, with no shadow at its lower edge (the list is flat, DESIGN §2); in a window too short for 8, as many whole rows as fit |
| Placeholder | "Type a command or search downloads" |
| Row | Icon, label, shortcut hint right-aligned |
| Keyboard | `↑/↓` move, `Enter` runs and closes, `Esc` closes. After each change of the query the first row that can be chosen is highlighted, also when a group arrives later and is placed above; once the person moves the highlight, results that arrive keep it on their row. |
| Focus | Closing it, by `Esc` or by running an item, returns focus to the control that had it when it opened; the item runs after that, so a sheet it opens returns focus to the same control |
| Accessibility | ARIA combobox with listbox; result count announced |
| Matching | Commands (Selection, Go to, Commands, Plugin actions): fuzzy over labels and aliases ("speed" finds "Set speed limit"). The **Downloads** group is the exception: the engine's search (F-3.4), by the words of a job's name, URL, and host, each word of the query matching the start of a word, and the newest five matches first |

Groups, in order: **Selection** (context-menu actions for the selected
jobs, when any); **Downloads** (up to 5 jobs; choosing one
selects it and opens the detail pane; the engine finds them, not the
window's fuzzy match: `job.list` with the trimmed query, `limit` 5, and the
sort `added` descending, so the newest five matches show, whatever the
window holds, by F-3.4's word-prefix search of name, URL, and host); **Go to** (every sidebar view and
Settings section); **Commands** (Add download, Pause all or Resume all, Set
speed limit to Unlimited or each preset, Theme System/Light/Dark, Density,
Restart engine, Check for updates); **Plugin actions** (v0.2: plugin
global actions with placement `palette`, each prefixed by the plugin's
name). Global actions with placement `tray` appear in a **Plugins** submenu
of the tray menu.

The Downloads group is read once typing has paused for 150 ms, and at the latest 1 s after the first keystroke of a run; an answer for an older text is never shown, and nothing says a read is under way. While the engine is away the group's place shows one row that can't be chosen, "Downloads can't be searched while Bitwire's engine is disconnected."; a failed read for the text in the field shows "Bitwire couldn't search your downloads: {reason}." there in the same way, and one for an older text shows nothing. The palette shows no toast for its search. The Downloads group is the answer as of its read and is not refreshed while the palette stays open; choosing a download that has since been removed shows the toast "{name} was removed from Bitwire.", and one Bitwire couldn't read then shows "Bitwire couldn't show {name}: {reason}.". A reason that doesn't end in a full stop gets one.

Moving the Downloads group to the engine changes what a person sees, which
the slice of the window that does it states in its notes: a query of some of
a name's letters, such as "ubnt", no longer finds ubuntu.iso (a word of the
query must start a word of the job, so "ubu" and "ubuntu" still do), and a
host matches the jobs from that host ("example.com" lists them). The
commands keep their fuzzy match.

| Input | Top result |
| --- | --- |
| A URL | "Add {url}" (add dialog, prefilled) |
| `limit 5`, `limit 500k` | "Set speed limit to 5 MB/s" |
| `limit off` | "Remove speed limit" |

A rate after `limit` is a number with an optional unit and an optional `/s`:
a bare number is MB/s, `k` or `KB` is KB/s, `m` or `MB` MB/s, `g` or `GB`
GB/s, and the `KiB`, `MiB`, `GiB` forms are binary, in any case; `off`,
`unlimited`, and `none` remove the limit. The row is listed first, without a
heading, and a command for the same limit is not listed again. The speed limit
commands are labelled "Set speed limit to Unlimited" and "Set speed limit to
5 MB/s", leave out the limit already in effect, and are not offered while the
engine is away or its settings are unknown. The engine's refusal of a value
shows as a toast, "Bitwire couldn't set the speed limit: {reason}".

An empty query lists the 5 most recent commands, then **Commands**. No
match shows one row, "Search downloads for '{query}'", which closes the
palette and fills the job list's search field.

The row's text is the trimmed query, and a query of only characters that
draw nothing is empty, as in the search field. The palette's own count says
"No matches" while the row is all that is offered. Choosing it, by `Enter` or a click,
closes the palette, gives focus back as for any item, then replaces whatever
the field held with that text and puts the focus in the field, so the next
key edits the search. It keeps the sidebar view and the filters as they are,
and while the engine is away it fills the field all the same: the search is
read when the engine returns. The row is never offered beside another match,
and `Enter` while an input method composes is the method's own.

Details the table leaves open. Rows are titled **Recent** for the recent
commands, and the typed link's row sits first without a heading. A **Go to**
row reads "Go to {view}"; when two views share a name (a category named like a
queue or a state), each reads "Go to {name} — {kind}" with the kind "state",
"queue", "category", or "view" for All, and the plain name still finds both. "Go to
Settings: {section}" opens the settings window on that section. **Pause all** is listed while any job is running or
waiting, **Resume all** while any is paused, and neither while the engine is
away. The current theme and density are not offered again. `⌘/Ctrl+K` while the
palette is open closes it, and while a sheet or dialog is open it does nothing.
Choosing a row closes the palette, then runs it. A failed command shows a
toast.

#### Add dialog

**Opened by** `⌘/Ctrl+N`, pasting a URL anywhere in the main window
(`⌘/Ctrl+V` outside a text field), drag and drop (F-1.3), the clipboard
toast (F-1.2), browser capture (see *Captured downloads* below), and
`bitwire://add` deep links.

**Form.** A modal sheet attached to the main window, 640 pt wide. When the
main window is hidden or minimized (tray, deep link, capture), it opens as a
standalone window, 640 pt wide and 640 pt high (at least 420 pt), centered on
the display under the pointer, above other windows, with the URL field
focused. The window is the same dialog: **Esc** or **Cancel** closes it,
and so does a successful add. A second request while it is open brings it
forward and adds the new entries to its list. The standalone window takes
drops like the main window does, and it never quick adds: with nothing to
show a toast in, it opens the dialog.

**Layout, one URL**, top to bottom:

1. URL field, prefilled and editable; editing it probes again.
2. Summary card: file-type icon, name, size, type.
3. Name field.
4. Folder field with **Choose…** button.
5. Queue select.
6. Category select.
7. Checksum field.
8. **Advanced** disclosure, collapsed by default.
9. Footer: **Cancel**, and the split button **Download** with a menu holding
   **Add paused** and, from v0.2, **Start at…**.

**Layout, several URLs:** the URL field becomes a list, one row per entry
with columns checkbox, name, size, type, status. Folder, queue, and start
option apply to every checked row and sit below the list. Selecting a row
opens a detail panel under the list with that row's name, category, checksum,
overwrite option, and Advanced section. The checksum field is per row only.
With one row the panel needs no selecting and its fields follow *Layout, one
URL*: Name right below the list, above Folder, and Category and Checksum below
Queue. With
several, clicking or focusing a row selects it. A
row to be added whose checksum is not recognized says "Checksum not
recognized" under its name, so the disabled **Download** has a visible cause
even when another row is selected.

**Folder resolution**, first match wins:

1. A folder set in this dialog.
2. The selected queue's default folder (F-3.1).
3. The category's folder (F-3.3), when category sorting is on.
4. The download folder from the welcome flow or Settings → General.

**Category** (per row; with several URLs in the row's detail panel, between Name
and Checksum). A select whose first choice is **Automatic**, written
"Automatic ({category})" with the category the rules give the row now; then
the categories of `categories.builtin` in their order (Documents … Other by
default), then those of `categories.user`, each under the name the settings
give it, which a person can change for a built-in one too (the table in F-3.3
names them only before the first read). The settings (`categories.builtin`,
`categories.user`, `storage.sort_by_category`, `storage.default_dir`) are read
when the dialog opens and kept current from `settings.changed` and
`events.resync`, so a rename or a new category shows at once.

- **What Automatic shows.** The window gives the name the engine will save the
  row under (the one typed, else the probe's, else the link's last path
  segment, which is empty when the path ends in a slash) the engine's rules
  (F-3.3), after the engine's own cleaning of a name: its last path component,
  with control and invisible formatting characters (Unicode category Cf:
  bidirectional controls, zero-width characters, the word joiner, the byte
  order mark) and line and paragraph separators, except a joiner where it joins letters or an emoji, and the tags of a flag emoji (ARCHITECTURE §12.3),
  leading whitespace, and trailing dots and whitespace removed, cut at 255
  bytes, and `download` when nothing is left, so `report.pdf ` is Documents, `movie.mkv.` Video, and a link ending
  `/files.zip/` Other. (The `_` the engine puts before a Windows device name,
  and for the `~` of a name shaped like a Windows short name such as
  `REPORT~1.PDF`, changes no extension and is not applied.) The name's extension first (the extensions in the settings, which a person
  can edit for a built-in category too), the person's categories before the
  built-in ones, then, once the probe has answered, the media type it reports, else Other.
  `job.probe` reports a media type and no category, so the window applies the
  same table (`api/builtin-categories.json`) and the settings' extension lists
  itself; its tests run the engine's cases. The job's own probe sorts it again
  when it runs, so the real category can differ from the preview only where
  that probe reports another media type or another file name. While the probe
  that names a row is still running and no name was typed, the field says
  **Automatic** alone and nothing is claimed of the row's folder; a refused
  option keeps the name and type of the last probe that answered. While the settings are unread, or
  could not be read, the field offers only **Automatic**, disabled, and says
  "Bitwire couldn't read the categories: {reason}" under itself.
- **Sent as.** A category chosen is the entry's own `category` in `job.add`
  (set by hand: neither the name, the probe, nor a rename changes it later);
  **Automatic** sends none. The dialog sends no shared `options.category`: the
  rules give each row its own.
- **With the Folder field.** While `storage.sort_by_category` is on, no folder
  is typed, and the queue has none of its own, the folder a row will go to is
  its category's (its own folder, else a folder of its name in
  `storage.default_dir`), and the Folder field shows it: as the empty field's
  placeholder, with "From the {category} category" below. Checked rows whose
  categories differ say "From each file's category" and "Each file's category
  folder". It follows each change of category or name at once. A folder the
  person typed or picked is never replaced, and says nothing below it. While
  the queues are unread, or could not be read, the dialog cannot know that the
  queue has no folder of its own, which wins over the category's, so it names no
  category folder. The free
  space is asked of that folder when every checked row goes to the same one.
  With no category sorting the placeholder is the queue's folder, else the
  download folder.
- **Refused.** The engine refuses a category it does not know (`invalid_input`,
  `data.field` `category`), as after another window removed it. With `data.path`
  `inputs[N].category` the message "This category no longer exists. Choose
  another, or Automatic." shows under that row's Category field; the row reads
  "Category refused" with "See Category" below, stays checked, and its
  **Download** is disabled until a category is chosen again. A refusal that
  names no row (`options.category`) is the alert at the top.
- **Keys.** A key an input method is composing with does nothing in the
  select, like `Enter` in the other fields (`isComposingKey`).

**Advanced** (per job), in this order: connections, speed limit, custom
headers (key/value list), cookies, username and password (stored via
`CredentialPort`), user agent, referrer, and a **Private download** toggle
(F-7.3). Until Private download is built (see [TODO](TODO.md)), the section
holds connections, speed limit, headers, cookies, sign-in, user agent, and
referrer.

- **Connections:** a stepper, 1–32; empty reads "Use default ({n})" with {n}
  the `connections.per_job` setting ("Default" while it is unknown). A number
  outside 1–32 reads "Enter a whole number from 1 to 32." under the field and
  disables **Download**.
- **Speed limit:** the queue sheet's switch, number, and unit (KB/s or MB/s;
  1 KB/s to 100 GB/s, a bare number is MB/s as in the palette), off for a new
  row, which reads "No limit of its own"; while on it reads "The tightest of
  this, its queue's, and the engine's limit applies." (F-2.4). A number that
  is not a speed reads as in Settings → Limits ("Enter a speed from 1 KB/s to
  100 GB/s.", "Enter a speed such as 5 or 500k.") under the field and disables
  **Download**. A row sends it as its own `downloadLimit` in bytes per second,
  and nothing while the switch is off; the dialog sends no shared limit. In
  the editor the field sits above Connections, outside Advanced, and shows the
  job's own limit; **Save** sends a changed limit, and `null` once the switch
  is turned off. A limit applies to a running download at once (F-2.4), so
  the editor's note about options that wait for a restart does not cover it.
  The engine's refusal (`data.field` `downloadLimit`, with `data.path`) is
  worded from its `rule` as under "Refused speed limits" and shown under that
  row's field, or under the editor's, until the number is edited; a rule the
  window does not know shows the engine's message. A speed limit is not a
  setting, so no layer locks it. `Enter` in the number commits it, and in a
  field being composed by an input method it does nothing, there and in the
  dialog and the editor, which otherwise take `Enter` as **Download** and
  **Save**.
- **Headers:** a list of name and value rows, **Add header** below it, and a
  remove button on each row. **Add header** moves focus to the new row's name;
  removing a row moves it to the row that took its place, else the one before,
  else **Add header**. A row with neither name nor value is ignored. Values are
  masked, with a show/hide button on each.
- **Cookies:** one masked field, a `Cookie` value such as `name=value;
  name=value`, with the same show/hide button.
- **Sign-in:** a segmented choice, **User name and password** or **Bearer
  token**, then User name and Password (masked, with the show/hide button) or
  Token (masked likewise). Both kinds keep what was typed while the choice
  moves, and only the chosen kind is sent. Nothing typed sends nothing; a
  user name and password are sent as typed, untrimmed, and the engine's rules
  (F-2.6, ARCHITECTURE §9.2) decide what it accepts. The password and token
  carry `autocomplete="new-password"` and the user name `off`, so the web view
  does not offer to save them. The sign-in goes with a row's `job.add` entry
  and not with the probe that follows a pause in typing, which would try
  half-typed passwords on the server. It goes with `job.probe` only on the
  person's own action: the row's **Sign in** (**Retry** on a failure that is
  not a sign-in) and focus leaving the sign-in fields of a row whose probe
  failed with `auth_required`, once a user name and password, or a token, are
  typed. Later probes of that row (a header edited) carry it too until it is
  edited. For an `http` link the field warns
  "This link uses http, so anyone on the network could read the sign-in. It is
  sent only if you choose Allow sending it unencrypted." and offers **Allow sending it unencrypted**
  (`allowUnencrypted`), off by default; without it the engine refuses the
  sign-in and the row says so. A link that holds its own user name and
  password (`https://user:pass@host/`) shows "This link holds a user name and
  password. Bitwire signs in with them unless you type a sign-in here, and
  keeps them out of the link it saves." under the field; the dialog shows such
  a link without the login (row name, tooltip, and labels), and the engine
  moves the login into the job's sealed sign-in. When that link is `http` and
  no sign-in is typed, the engine sends its login unencrypted whatever the box
  says, so the field says so in a warning instead: "This link holds a user name
  and password and uses http, so Bitwire will send them unencrypted, and anyone
  on the network could read them. Use an https link, or type a sign-in here,
  and the Allow sending it unencrypted box then decides."; the warning above
  and the box show once a sign-in is typed. The add dialog's sign-in is a group named "Sign-in"; the
  http warning and the note about a link's login are the description of its
  fields, and the warning of the box too. In the editor a saved
  sign-in reads as described under "Job editor".
- **User agent** and **Referrer:** plain fields; empty sends Bitwire's own
  user agent and no referrer.
- Header, cookie, and sign-in values are secrets: they are masked, never
  filled in by the browser, never written to local storage, never put in a
  link, a title, or an accessible name, and cleared when the dialog closes or
  the jobs are added. A value shown with its show/hide button is masked again
  in the next row.
- Each row has its own Advanced section (with several URLs, in the selected
  row's detail panel). A refusal of one of the row's options opens the
  disclosure when it arrives, and so does going to a row that holds one; it
  then stays open until the person closes it, however the field is edited.
  Opening for a refusal is not remembered across opens. The job editor's
  Advanced section does the same.
- The options that reach a request (headers, cookies, user agent, referrer) go
  with `job.probe` too, so a link that needs a cookie probes correctly. The row
  probes again once typing in them settles (300 ms, as for the URL field). A
  row whose probe failed and then succeeds is checked again; a row the person
  unchecked stays unchecked.
  A row removed from the text is not probed for an edit it was waiting on,
  and an edit to an option the probe does not carry (connections, speed limit)
  never probes: clearing the engine's refusal of one restores the row as the
  last probe found it. A refusal from `job.add` stands until its field is
  edited, whatever a probe that started earlier, or was waiting out its
  pause, answers.
- The engine refuses an option in `job.probe` and `job.add` alike, naming it
  (`data.field`) and, for `job.add`, the row and header (`data.path`, whose
  header index counts the headers sent, so rows left empty do not shift it).
  The message, in the window's words, shows under that field of that row (for
  a header, under its row; for a sign-in, under its user name, password, or
  token when `data.path` names one (`credentials.userName`, `.password`,
  `.token`), else under the sign-in as a whole: an `http` link not allowed
  (the path ends at `credentials`: "This sign-in can't go to an http link
  unless you choose Allow sending it unencrypted. Choose it, or use an https link."),
  and a login the link holds that the engine cannot send (`inputs[N]`,
  `inputs[N].input`, or `input`, worded "The user name or password in this
  link can't be used. Take them out of the link and type them under
  Sign-in."); the row reads "Options refused" with "See
  Advanced" below, stays checked, and its **Download** is disabled until the
  field is edited. A refusal of options shared by the whole call (the dialog
  sends none: each row carries its own) shows in the alert at the top.
  A value typed that is not valid (connections outside 1–32, a speed that is
  not one) is told the same way, as "Options not valid" with "See Advanced"
  in the row of a checked row, so a closed section never leaves **Download**
  disabled without a visible reason; going to such a row opens the section
  as it does for a refusal. A disabled button cannot be pressed, so the row
  is where the reason is read.
- A row that is already a download and set to **Skip** is not sent, so what
  was typed in its Advanced section is not used; the row says "Its options
  won't be applied while it is skipped." If a link became a job after the
  dialog looked and `job.add` skips it (`requestOptionsNotApplied`, by index
  in the call), the toast "Options not applied to {names}: already in
  downloads." follows the add ("{a}, {b} and {n} more" beyond two names).
  The standalone add window has no toast: it closes, and the same sentence
  is the body of its "Added" notification, or its title when no job was added.

The duplicate status comes from `job.checkDuplicates` (ARCHITECTURE §9.2),
asked with the links of the checked rows alone, as they are parsed, once
typing has settled for 300 ms, as for the name preview; it asks again when a
row's link changes and when a row is checked or unchecked, because a row's
answer depends on the checked rows above it. An unchecked row is not asked
about, as the add does not take it. Its `existing` answer gives the job's
state for the status text. A `repeat` answer is two checked rows the dialog
lists apart that the engine takes for one link (they differ only in the
login or the way the URL is written): the later row shows the info line
"Same link as an earlier row" in the place of the duplicate line, has no
choice, and is left out of the add, which keeps the first, but not yet: until
it is built, every row is asked about, checked or not, and a link given twice
in one add shows no line; the add makes one download of it, from the first
of its rows. Unchecking the first of them leaves the other a row of its own,
which the next answer then shows as it is, fresh or a duplicate of a job. A
repeat row's own login, typed in its link or in its Sign-in field, and its
other Advanced options go with it: the add reports its place in
`requestOptionsNotApplied`, so the row says "Its options won't be applied
while it repeats an earlier row." and the toast "Options not applied to
{names}: already in downloads." follows the add, as for a skipped duplicate.
A login that should be used goes with the row that is kept, or the earlier
row is unchecked. The call is `read` scope, so the answer shows once the
engine is reached; until then the row shows no status and the add decides,
as it always does. The choice **Skip**, **Add again**, or **Replace** is
sent as `onDuplicate`.

The checked rows go in one `job.add` while they fit in one, each row's
Advanced values as its entry's own options (ARCHITECTURE §9.2), so those
rows are added together or not at all. Rows set to **Add again** or
**Replace** cannot share that call, since the duplicate treatment belongs to
the call: they go in a call of their own for each treatment, and each call
is a batch (F-1.5). Rows past what one call takes (10,000, or 12 MiB of
links and options) go in the next call, in order, so a Download of more is
several calls, each added whole or not at all, and several batches. When a
later call is refused, the calls before it stay added: their rows leave the
dialog, which stays open with the rows not added and the refusal under the
row it names (or in the alert), so **Download** again sends only those rows
and adds nothing twice. **Add paused** sends `options.start: "paused"`, so
every call stores its jobs paused in the write that adds them and none of
them starts, however soon its queue has a slot (ARCHITECTURE §9.2); the jobs
a refused add leaves behind are paused too. Once every call is added the add
has succeeded, whatever happens after: the dialog closes, the window selects
the new jobs by their ids, and when their views could not be read back the
toast says how many were added ("Added {n} downloads.").

When the connection closes before a call is answered, the alert says so, the
rows of the calls added before it leave the dialog, and that call's rows stay
as they were; the engine may have stored them, so **Download** may add them
again until the dialog sends each row's add key, so a resend is answered as
the same add (TODO). A row whose link
is longer than the engine takes (64 KiB) is neither probed nor sent; and a
row whose call alone is larger than one message (16 MiB), which the shell
refuses before sending it, is unchecked and says why, so the other rows can
be sent. A value a row sets replaces the shared one for that row alone,
field by field; a value left unset keeps the shared one. Cookies and headers
apply only to the site (scheme, host, and port) of the row
that carries them: shared ones are refused when rows of more than one site
would take them. A refusal names the row and field (`data.path`, such as
`inputs[1].options.headers[0].value`), and the dialog shows it under that
row's field.

**Plugin fields** (v0.2): when `job.probe` says a running plugin's resolver
comes first for the row's link and that plugin declares `addDialog` fields
for it, they appear below the Checksum field (with several URLs, in the
row's detail panel, whose group is then labelled "Name, category,
checksum, and plugin options of {name}") under "From {plugin}", rendered
like plugin settings; values are passed to that resolver as answers. The
`stepOptions` fields of each plugin post-processor `job.planSteps` says the
rules give the row's job, asked again as the row's name, category, or the
queue changes, appear beside them, and those of a `batch` step once per
call below Queue with "Applies to {n} rows". A row's section is named
"{plugin} options for {name}", a shared one "{plugin} options for {n}
rows", and the count is its description. A value the field's checks
refuse, or the engine refuses, shows under the field, and the row reads
"Options not valid" or "Options refused" with "See {plugin}", **Download**
disabled until that field is edited; a required field says so once edited
or after **Download**. A refusal of a whole section probes and plans the
row again. A plugin named but turned off reads "{plugin} is turned off, so
its options aren't used."; one whose description can't be shown reads
"{plugin}'s options can't be shown, so its defaults are used." Nothing is
remembered across opens. With no plugins the dialog is as above. The rules
are in [PLUGINS §7.5](PLUGINS.md#75-client-contract) "The add dialog".

**Checksum:** one field; the algorithm is detected from length or an
`algo:` prefix (MD5, SHA-1, SHA-256, SHA-512, BLAKE3; bare BLAKE3 digests are
as long as SHA-256's, so it needs its prefix). A prefix the engine does not
know is taken as a verifier plugin's name and shown as typed. When
`checksum.sidecar_discovery` is on and the probe finds a published checksum
(a `{url}.sha256` sibling, or the file's entry in `SHA256SUMS` in its
folder; F-4.1), the field shows a **Use published checksum** button
while it is empty, so using it never replaces a checksum the user typed;
clearing the field brings the button back.

**Name clashes** with an existing file in the target folder follow
`storage.conflict` (default `rename`: `name (1).ext`); overwriting is
opt-in per row. **Overwrite** is a checkbox under the Name field, in the
one-URL layout and in the row's detail panel alike. It is disabled until a
name is typed, because it replaces the file of that name and a server's
suggestion could change it; clearing the name unchecks it. It replaces the
file of that name in one folder, so changing what decides the folder unchecks
it too: the row's Category, or the dialog's Folder or Queue. A checked row is
sent with its own `conflict: overwrite` and its `name`. The words under the box sit in a
status region that is always on the page, so a screen reader announces them
when the box is ticked.

**Name preview:** each row to be added shows, on a second line under its
name, what the add would do to the name now. The dialog asks the engine
(`job.previewNames`, ARCHITECTURE §9.2) for the checked rows together, with
the typed name, else the name the probe found, the type the probe found, the
folder, queue, category and Overwrite choice of each, once typing has settled
for 300 ms; it asks again when any of them changes, when a row is checked or
unchecked, when a setting changes (the policy included), and when another
download is added, removed, changed, or completes, or events were lost. From
such a change until its answer no row shows a line, so Overwrite's words
show again and no line says a name is safe that the change may have freed;
an answer the engine set aside for a newer question (another window's, on
the shared connection) shows nothing and is no failure. It asks one
question at a time: a change while one is open waits, only the newest
waiting question is asked once the answer comes, and an answer to a
question that changes have overtaken is dropped. One question carries at
most the first 500 rows to be added, the most the engine takes; rows past
them show no line, no "Path too long", and no kept-folder note, so such a
row's path is refused at Download, on its row (TODO). A row shows nothing while its question is open, so a
line never describes an earlier name. The line itself is not announced; a
polite live region reads the edited row's line, with the row's name, once
its answer comes. The answer is
advice: nothing is reserved, a file can appear before the add, and the add
decides again. A row is judged after the rows above it, as the add judges
it, so two rows with one name show the second numbered. A row that has no
name yet (no typed name, probe not answered), a name the add refuses, and a
preview the engine cannot answer show no line, and **Download** stays
enabled in each case.

**Remembered across opens:** last queue and the Advanced disclosure state.
Opened from **Add download** in an empty queue view, the dialog starts on
that queue instead; only a queue the user picks is remembered.
The folder is not remembered; resolution decides it.

**Keyboard:** `Enter` activates **Download**, `Esc` cancels, `⌘/Ctrl+Enter`
activates **Add paused**; in the list, `Space` toggles the focused row.
The list is one stop for `Tab`, on the selected row's checkbox (else the
first shown row's); `↑`, `↓`, `Home`, `End`, `Page Up`, and `Page Down` move
focus between rows from any of a row's controls, selecting the row they
reach, scrolling it into view, and focusing its checkbox. `←` and `→` move
focus among the focused row's own controls (its checkbox, **Retry** or
**Sign in**, and a duplicate's **Skip**, **Add again**, and **Replace**), as
they move between the job list's column titles; `Space` acts on the control
focused, so moving to a treatment does not choose it.

**Probing many rows.** The dialog keeps at most two `job.probe` calls out
and sends the next as one answers: the engine runs two of a connection's
probes at once, apart from its other calls (ARCHITECTURE §9.2), so more
would only wait behind them, and a Download or a Pause never waits on a
probe. Probes go in this order: first one the person asks for (**Retry**,
**Sign in**, an edited option); then the selected row and the rows drawn in
the list, top to bottom, so a row scrolled into view or picked is probed
next rather than after the rest of a paste; then the other rows waiting, in
the order they came into the list. A row scrolled out of view goes back to
its place in that order, and a scroll reorders only the rows it draws. A
row removed while waiting is not probed, and none is sent once the dialog
closes. A waiting row reads "Checking…". A row's probe waits at most 5
seconds for a free connection to its server under the per-host and global
limits (F-2.1); when none frees in that time the row says that Bitwire's
connections to that server are in use by other downloads and that its
details are read when it starts, as info, with **Retry**. The row stays
checked and **Download** stays enabled. When the global limit is the one
in use, the row says that all of Bitwire's connections are in use by
other downloads instead, and names no server as the cause; when the
server asked to wait, the row says until when, and that the download
starts after that, as info with **Retry** as well. A row the dialog
unchecked because its probe failed is checked again when a later probe
succeeds or finds the connections in use or the server asking to wait,
and its failure is no longer shown; a row the person unchecked stays
unchecked whatever a probe answers.

**Many rows.** The list draws only the rows in view and eight beyond them,
as the job list does, so a paste of 10,000 links draws a screenful; each row
tells a screen reader its place in the whole list (`aria-posinset`,
`aria-setsize`), and the row holding focus stays drawn when scrolled away.

**Messages:**

The free space is that of the volume the download will land on: when the
folder does not exist yet, the nearest folder above it that does. When none
can be read, the dialog says nothing. The volume is named by its label. A
volume with no readable label is named by its drive (`D:`), share, or the
folder it is mounted in on Windows, by its mount point on Linux, and on macOS
by the name `/Volumes` lists.

| Situation | Component | Position | Text | Action | Download button |
| --- | --- | --- | --- | --- | --- |
| Not enough disk space | Inline alert, warning | Above the footer | "Not enough space on {volume}. Needs {total}, {free} free." Appends "Some sizes are unknown." when applicable | **Change folder** (opens the folder picker) | Enabled |
| Free space can't be read | None | — | Nothing is shown and the Download button stays enabled | — | Enabled |
| Invalid lines in input | Inline alert, warning | Above the list | "{n} lines aren't valid URLs and were skipped."; one: "1 line isn't a valid URL and was skipped." | **Show lines** (expands the rejected lines inside the alert) | Enabled |
| Probing | Row status | Status column | Spinner, "Checking…" | — | Enabled; probing continues in the engine after adding |
| Size unknown | Row status | Status column | "Size unknown", secondary color | — | Enabled |
| Probe failed | Row status, error | Status column; reason on the second line: the HTTP status the server answered with its reason phrase ("404 Not Found"), "Couldn't resolve host", "Certificate not trusted", "Certificate withdrawn" (`revoked_certificate`), "Certificate status unknown" (`revocation_unknown`), "keychain unavailable" or "saved cookies unreadable" for the credential store, "Bitwire only opens files on this computer's own drives. Copy it to one, then add it." for a file that isn't on one of this computer's own drives (P-132), else the engine's reason | "Failed" | **Retry** in the row | Row unchecked |
| Server's connections in use (no free connection within 5 s under the per-host limit; probe answered `connections_in_use`, `limit` `host`) | Row status, info | Status column; "Other downloads use Bitwire's connections to this server; details come when it starts" on the second line | "Connections in use" | **Retry** in the row | Enabled; the row stays checked, and the download probes when it starts |
| All connections in use (no free connection within 5 s under the global limit; probe answered `connections_in_use`, `limit` `global`) | Row status, info | Status column; "Other downloads use all of Bitwire's connections; details come when it starts" on the second line | "Connections in use" | **Retry** in the row | Enabled; the row stays checked, and the download probes when it starts |
| Server asked to wait (probe answered `host_busy`: the host is quiet after a `Retry-After` until `retryAt`) | Row status, info | Status column; "Until {time}; the download starts then" on the second line, {time} as the Log tab's `host_busy` entry shows it | "Server asked to wait" | **Retry** in the row | Enabled; the row stays checked, and the download starts after that time |
| Options refused | Row status, error; field message, error, under the field the engine names | Status column, with "See Advanced" on the second line | "Options refused" | — | Row stays checked; Download disabled until the field is edited |
| An option typed that is not a valid value (connections, speed limit) | Row status, error; field message, error, under the field | Status column, with "See Advanced" on the second line | "Options not valid" | — | Row stays checked; Download disabled until the field is valid |
| Rows that keep Download disabled (options or a category refused, options not valid, a checksum not recognized, a plugin's values refused or not valid, a path too long) | Inline alert, error | Below the list | "{n} rows need a change before Download."; one: "1 row needs a change before Download." | **Show next**: selects the next such row after the selected one (round to the first), scrolls it into view, and moves focus to its checkbox, however far outside the drawn rows it is | Disabled |
| Sign-in required (probe failed with `auth_required`) | Row status | Status column, the server's answer ("401 Unauthorized") on the second line; the row's Advanced section opens on the Sign-in field | "Sign-in required" | **Sign in** (probes again with the typed sign-in, as does focus leaving its fields once whole) | Row unchecked until the probe succeeds with the sign-in, which checks it |
| Duplicate of an existing job (the engine decides, `job.checkDuplicates`: links are compared as it stores them, without the login either holds) | Row status, info | Second line under the name | "Already in downloads ({state})", {state} the State column's name for the job's state in lowercase, without its detail ("completed", "paused") | Segmented control: **Skip** (default), **Add again**, **Replace** | Skipped rows excluded |
| The duplicate check failed (`job.checkDuplicates` refused) | Inline alert, info | Below the list | "Bitwire couldn't check these links against your downloads, so one you already have may be added again." | — | Enabled; the check runs again at once when the rows change or the engine returns, and otherwise after 1 s, doubling up to 30 s; any failure other than the engine being away shows this alert; it goes when a check answers |
| Nothing to add (no checked row would add a download or change one: every checked row is a skipped duplicate, no link is there, none can be downloaded, or none is checked) | Field message, info | Beside **Download** | "Nothing to add: these links are already in downloads." when every checked row is a skipped duplicate; otherwise the line below the table | — | Disabled; a torrent row on **Skip** that gives its job trackers or web seeds counts as changing it, and **Download** stays enabled |
| Overwrite not yet possible (no name typed) | Field message, info | Under the Overwrite checkbox, which is disabled | "Type the name of the file to replace." | — | — |
| Overwrite checked | Field message, info | Under the Overwrite checkbox | "If {name} exists in {folder}, it goes to the Trash when the download is complete." ({folder} is the folder the row will be saved to, resolved as in "Folder resolution"; "the folder it is saved to" while that cannot be known); not shown while the row's name line says the name is numbered around another download's or a folder has it, since nothing is then replaced | — | — |
| Overwrite checked, among several rows | Row note | Under the row in the list, selected or not | "Overwrite is on: an existing {name} is replaced."; not shown while the row's name line says the name is numbered or a folder has it | — | — |
| Rows left out by the Skip policy (`notAdded`, `reason: file_exists`) | Toast | Bottom-center of the main window | "Skipped {names}: a file has this name." for `reason: file_exists`, and "{names} was (were) not added." for a reason this window does not know; one sentence per reason (two names, then "and {n} more"; the options notice follows it in the same text) | — | Dialog closes; in a hidden window it is a notification of its own (Notifications), whatever the switches say |
| The engine refuses Overwrite (`data.field: conflict`) | Inline alert, error | Top of the dialog | "Overwrite needs the name of the file to replace. Type it in the row's Name field, or turn Overwrite off." | **Retry** | Dialog stays open; input kept |
| Name clash on disk, or another download's name, under Rename | Row status, info | Second line under the name | "Will save as {new name}" | **Overwrite** checkbox in the row's detail panel | — |
| Name clash under Overwrite (the row's own name) | Row status, info | Second line under the name | "Will replace {name}; the old file goes to the Trash" | — | — |
| Name clash under Skip, with a name typed | Row status, warning | Second line under the name | "Won't be added: a file has this name" | — | Row stays checked |
| Name clash under Skip with the server's name, or under Fail | Row status, warning | Second line under the name | "Will stop at once: a file has this name" | — | — |
| A folder has the name under Overwrite | Row status, warning | Second line under the name | "Can't replace: a folder has this name" | — | — |
| Folder source | Field message, info | Under the folder field | "From the {category} category", "From each file's category", "From queue {queue}", or "Default folder", or for a row whose category's folder is too long (`folderKept`), "The {category} category's folder path would be too long, so this saves to {folder}." (info; Download stays enabled) | — | — |
| A magnet line or a local `.torrent` file while torrents are not available, found by the dialog or listed in the engine's `data.inputs` (`detail: torrents_unavailable`) | Row status, error | Status column; "Torrents aren't available in this build yet." on the second line | "Not available" | — | The row is unchecked and can't be checked; Download is disabled when no other row is checked |
| A given folder too long once the name is in it (`job.previewNames` row `error`, or `job.add` `invalid_input` naming the row) | Row status, error; field message, error, under the Folder field the folder came from | Status column, "The folder and name together are too long. Choose a shorter folder or name." on the second line | "Path too long" | — | Row stays checked; Download disabled until the folder or name is edited |
| Folder inside a torrent's folder (`invalid_input`, `data.path` `options.directory` or `inputs[N]`, `data.jobId` the torrent) | Field message, error | Under the Folder field the path names: the shared one, or the row's own (its Advanced section opens) | "This folder is inside the folder of {torrent}, which holds that download's files. Choose another folder." ({torrent} the job's name, isolated; "another download" when it can't be read); each row it applies to reads "Folder refused", "See Folder" below | — | Disabled until the folder is edited |
| Folder whose name is not valid text (`invalid_input`, `data.detail` `folder_not_unicode`, `data.field` `directory`; or the folder picker's `not_unicode`, #617) | Field message, error | Under the Folder field; the same under the folder field of Settings → General, the category sheet, the queue sheet, the edit sheet and a plugin form, for a pick | "This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it." (P-146; no path) | — | The field keeps the choice (a pick changes nothing); the dialog or sheet stays open; editing the field clears it |
| No folder given while the system's download folder's name is not valid text (`folder_not_unicode`, `data.field` `storage.default_dir`) | Field message, error | Under the Folder field; Settings → General's download folder shows it as an info message while no folder is set (`defaultDirUnusable`) | "Your system's download folder has characters in its name that Bitwire can't read. Choose a folder for this download, or set one in Settings → General." (P-146) | — | The dialog stays open |
| The engine refuses a row's category (`data.path` `inputs[N].category`) | Row status, error; field message, error, under that row's Category | Status column, with "See Category" on the second line | "Category refused"; "This category no longer exists. Choose another, or Automatic." | — | Row stays checked; Download disabled until the category is chosen again |
| Folder not writable | Field message, error | Under the folder field | "Bitwire can't write to this folder." | — | Disabled |
| Checksum recognized | Field message, info | Under the checksum field | Algorithm name, e.g. "SHA-256"; a bare 64-digit digest says "SHA-256 (for BLAKE3, write blake3: before it)" | — | — |
| Checksum malformed | Field message, error | Under the checksum field | "Not a recognized checksum (MD5, SHA-1, SHA-256, SHA-512, BLAKE3)." | — | Disabled |
| Keychain unavailable for the add's cookies and headers (`data.error.detail: credentials_unavailable`) | Inline alert, error | Top of the dialog | "Bitwire couldn't reach the system keychain to keep the cookies and headers. Unlock it, then try again." | **Retry** | Dialog stays open; input kept |
| The key for cookies and headers can't be read (`data.error.detail: credentials_unreadable`) | Inline alert, error | Top of the dialog | "Bitwire can't keep new cookies and headers: the system keychain holds their key in a form it can't read." | **Retry** | Dialog stays open; input kept |
| Engine rejects the add | Inline alert, error | Top of the dialog | The engine's reason, e.g. "storage.default_dir is not an existing folder", or the window's wording when the call never got an answer, e.g. "Bitwire isn't connected to the engine." | **Retry** | Dialog stays open; input kept, less the rows of earlier calls of the same Download, which were added |
| Added, main window visible | None | — | — | — | Dialog closes; new jobs are selected and scrolled into view |
| A link longer than the engine takes (64 KiB, ARCHITECTURE §9.2) | Row status, error | Status column, the reason on the second line | "Too large", "Links may be at most 64 KiB." | — | Row unchecked and never probed; Download disabled while it is checked |
| A row whose call alone is larger than one message (16 MiB), refused before it is sent | Row status, error | Status column, the reason on the second line | "Too large", with "This is too much to send to the engine at once: {size}, more than the {limit} it takes." | — | Row unchecked, so the other rows can be sent; checking it again lets it be tried again. A call of several rows refused so says it in the alert |
| Added, but the new jobs could not be read back | Toast | Bottom-center of the main window | "Added {n} downloads." ("Added 1 download."), before any other notice of the add | — | Dialog closes; the new jobs are selected by id, and show as the list reads them |
| Added, the options of a skipped duplicate or of a repeat row not applied (`requestOptionsNotApplied`) | Toast | Bottom-center of the main window | "Options not applied to {names}: already in downloads." | — | Dialog closes |
| Duplicate set to Skip with options typed | Row status, info | Third line under the name | "Its options won't be applied while it is skipped." | — | — |
| Repeat of an earlier checked row, with options typed (a login included) | Row status, info | Third line under the name | "Its options won't be applied while it repeats an earlier row." | — | — |
| Added, main window hidden | OS notification | — | "Added {name}" or "Added {n} downloads", with "Options not applied to {names}: already in downloads." as its body when a skipped duplicate's options were not applied (its title when no job was added, with no button) | **Show** (opens the window with the jobs selected) | — |
| Quick add | Toast | Bottom-center | "Added {name}" | **Undo** (removes the job) | — |

Beside a disabled **Download**: with no links, "Paste or type a link to download."; with only links that can't be downloaded, "None of these links can be downloaded yet."; otherwise, with none checked, "Select a link to download."

Free space is checked when the dialog opens, when the folder changes, and
when rows are checked or unchecked.

**Quick add:** Settings → General → *Skip the add dialog*, off by default.
When on, a single URL from paste, the clipboard toast, or drag and drop is
added with resolved defaults and confirmed by the Quick add toast. Deep
links always open the dialog, and so do `⌘/Ctrl+N` and the tray's **Add
download…**, which ask for the dialog. Links and files passed to Bitwire
when it starts always open the dialog (F-1.3). The defaults are the
dialog's: the remembered queue, and the folder that folder resolution gives.
The dialog opens instead when the text holds several entries or a line that
isn't a URL, when the URL is already a job (which only the dialog's **Skip /
Add again / Replace** can answer), when the dialog is already open (the
entry joins its list), and when the engine refuses the add (the dialog then
shows why). **Undo** removes the job and its unfinished data, as **Remove**
does, and says so in a toast if the engine refuses.

**Captured downloads:** Settings → Browser integration → *Show the add
dialog for captured downloads*: **Always**, **Only when needed** (default:
size unknown, sign-in required, or a name clash), **Never**.

- **Accept:** dropping 1 link and a 10-line `.txt` shows 11 rows; a row
  answering 404 is unchecked with "404 Not Found"; choosing a folder on a
  volume with less free space than the checked total shows the disk-space
  alert and keeps **Download** enabled; every message above is announced
  by VoiceOver with its stated role.

### F-5.2 CLI — `MVP` · FR-U2

```bash
bitwire add https://example.com/big.iso --dir ~/iso --checksum sha256:<hex> --queue night
bitwire ls --state downloading --json
bitwire pause 01HF8...         # ULID or unique prefix
bitwire limit 10M              # global; `bitwire limit 2M --queue night`
bitwire get https://example.com/file.tar.zst -o ./file.tar.zst   # foreground, exits with status
bitwire watch                  # live TUI of active jobs
bitwire config set connections.per_job 12
```

- Commands: `add`, `ls`, `show`, `pause`, `resume`, `retry`, `rm`, `mv`,
  `limit`, `get`, `watch`, `queue`, `config`, `engine` (including
  `engine restart`), `integrate`, and from
  v0.2 `rule`, `plugin` (including `plugin action` and `plugin run`), and
  `job answer`; plus `completions`.
- Of these, `config`, `ls`, `show`, `pause`, `resume`, `retry`, `rm`, `mv`, `limit`, `queue`, `get`, `add`, `engine`, `integrate`, and `completions` are built, and `add` without `--private` (private downloads are not built yet) and `engine` without `logs` and `diagnostics` (neither is built yet); the others are not yet (see [TODO](TODO.md)): until they are, `bitwire` refuses them as unrecognized subcommands, exit `2`.
- Exit codes: `0` success, `1` failure, `2` usage, `3` engine unavailable, `4` checksum mismatch, `130` interrupted.
- Shell completions for bash, zsh, fish, PowerShell.

#### Conventions

| Topic | Rule |
| --- | --- |
| Streams | Results to stdout; errors, warnings, and progress to stderr. A result stdout does not take, as a closed pipe: `error: Bitwire can't write its output: {reason}`, exit `1` |
| `--json` | One JSON document per command; streaming commands (`watch --json`, `get --json`) emit NDJSON |
| Color and progress | Only when the stream is a TTY; honors `NO_COLOR`; `--color auto\|always\|never` |
| Verbosity | `-q` prints errors only; `-v` adds request detail and timings |
| Units | Output uses IEC units (`4.4 GiB`, `24.3 MiB/s`) so scripts read exact values. Input: `K`, `M`, `G` decimal; `Ki`, `Mi`, `Gi` binary; rates per second |
| Job references | Full ULID or a prefix of 4 to 26 characters, in either case, which the engine matches against every job; an ambiguous prefix exits `2` listing up to 10 candidates (id and name, then `and more`), and one that matches none is `error: no download matches {prefix}`, exit `2`; text that cannot be an id is `error: '{text}' is not a download's id` / `hint: give 4 to 26 characters of its id, as 'bitwire ls' prints it.`, exit `2`. Every job id the CLI prints is cut to the shortest prefix that tells its job apart from every other job (the engine's `idPrefixLength`, `job.list` with `fields: "withPrefix"`), and to at least 8 characters, so it resolves unless a job added since shares it |
| Errors | `error: {message}`, optionally followed by `hint: {fix}` |
| Settings file others may read | When a settings answer of `bitwire config` lists `config_not_private` (P-139), at most once per command, on stderr, hidden by `-q`: `warning: other people on this computer can read bitwire's settings file, {path}, and bitwire couldn't make it private: {reason}` / `hint: have its permissions set so only your account can read it.`; with no reason, the first line ends at `private`. `bitwired` writes the same two lines where it starts, naming the file in full at a terminal and with the home folder as `~` on any other stderr, as the log does (P-166) |
| Engine unavailable | The CLI starts the engine unless `--no-spawn`. With `--no-spawn` and no engine: `error: Bitwire engine isn't running.` / `hint: run the command without --no-spawn to start it.`, exit `3`. An engine the CLI cannot start: with no such program, `error: Bitwire can't start the engine: {program}: {reason}` / `hint: install bitwired beside bitwire or on the PATH.`; with any other refusal of the system, such as a program that may not be run, the error line alone; exit `3`. An engine the CLI started that ends before it listens ends the wait at once: `error: the engine didn't start: {its kind's meaning}: {the reason it marked on stderr}`, each folder the reason names by its role written as the folder this run asked for, so `could not create the data folder` names it in full (ARCHITECTURE §12.4 *A refused start*), or its exit status's meaning (F-5.1 *Engine connection*) when it marked none; what else it said, such as a notice, is shown with `-v` as `bitwire: the engine said: {line}`, its folders written so too; with a hint by that status (invalid settings: correct the setting it names; managed policy: ask the administrator; newer data: update Bitwire), exit `3`. One that ends because another engine holds the data folder (exit `3`), and an engine that closes the connection before it answers the hello, are no failure: that engine is still starting or on its way out (ARCHITECTURE §2), so the CLI keeps trying the endpoint and starts the engine again 500 ms after each such end, until one holds the lock and listens; if the wait ends while another still holds the folder it says `error: an engine holds {data folder} but does not listen at {endpoint}`, exit `3`. A refused settings file is the sentence of F-5.1 *Engine connection*, `error: Bitwire didn't start because other people on this computer can change its settings file, {path}. …`, exit `3` |
| Trust | Before it reads the endpoint record or the token, the CLI checks the data folder as the engine does, and ends with the engine's status and sentence when it refuses it (`80` to `83`; a token or record that is a link, not a regular file, not the user's, or open to others is `81`); it starts no engine then. An `81` it finds itself ends with `hint: run 'bitwire engine restart', then try again.` (P-166), and never a hint to remove a file. A program at the endpoint that runs as another user is sent nothing: `error: the program answering at {address} belongs to another user of this computer, so bitwire sent it nothing` / `hint: if another user is running Bitwire, ask them to quit it; otherwise, ask whoever manages this computer.`, exit `3` (ARCHITECTURE §9.1 *What a client trusts*) |
| Waiting for the engine | An engine the CLI started is tried every 100 ms for up to 30 s. A connection and its hello may take 5 s, and each call 30 s; past either the command ends with `error: {what} got no answer within {n} s`, exit `3`. An engine that refuses the token the CLI read is tried again, as it may have just rotated it; a token the CLI may not read is `error: Bitwire can't read the engine's access token {path}: {reason}`, exit `3`, never "isn't running" |
| Confirmations | On a TTY: `{question} [y/N]`, default No. Off a TTY without `--yes`: `error: refusing to {action} without --yes`, exit `2` |
| Partial failure | One `error:` line per failed job, with its `hint:` line when it has one, then `{Verb} {k} of {n}.`, exit `1` |

#### Commands

| Command | Human output and behavior |
| --- | --- |
| `add <url>…` | `Added 01HF8Q2K  big.iso  4.4 GiB → ~/iso  [night]`: an unknown size is left out (`Added 01HF8Q2K  big.iso → ~/iso`), `[queue]` is shown only when it is not the default queue, and the home folder is written `~`; `--json` prints the `job.add` result, the folder in full. Duplicates: on a terminal without `--on-duplicate`, `job.checkDuplicates` asks which links a download has, and when any are, `{k} of {n} links already in downloads. [s]kip / [a]dd again / [r]eplace` decides the call's treatment — the answer's first letter decides, anything else skips — and a probe the engine refuses or cannot answer leaves `skip` standing. Otherwise `--on-duplicate skip\|add\|replace`, default `skip`, printing `Skipped big.iso (already 01HF8Q2K)` with exit `0`. Each link is sent with an add key of its own, so a call whose connection dropped before any reply is sent again once, on a new connection with the same keys, and adds nothing twice; a call that times out is not sent again and exits `3`; a random source that fails ends the command before anything is sent, exit `1`. With several links, a link the engine refuses is that link's `error: {link}: {reason}` and the others are added, per *Partial failure*, ending `Added 1 of 3 (1 already in downloads).` (the parenthesis only when something was skipped), exit `1`; with one, its reason alone, exit `2` for a link no protocol takes. A file that isn't on one of this computer's own drives is `error: {input}: Bitwire only opens files on this computer's own drives` / `hint: copy it to one of them, then add it.`, with one link or several, and with one, exit `2`, as for any refused link (P-132). `--dir` is sent as an absolute folder, a relative one from where the command runs. `--checksum` is one file's: with several links it is `error: --checksum is one file's, so it takes one link` / `hint: add each link with its own checksum in a command of its own.`, exit `2`, before the engine is asked; `--name` is one file's, as `--checksum` is. A `--header` is `Name: value`, split at its first colon, its ends trimmed: one without a colon is `error: --header takes a name and a value, as 'Name: value'`, and `Cookie`, `User-Agent`, and `Referer`, which have their own options — `User-Agent` is `--user`'s — are refused. Both are exit `2`, before the engine is asked. Flags: `--dir`, `--name`, `--queue`, `--checksum`, `--header`, `--user`, `--paused`, `--private` |
| `ls` | Non-terminal jobs by default; `--all` adds history; `--limit N`. Filters: `--state downloading\|queued\|waiting\|paused\|completed\|failed`, `--queue`, `--category`, `--search`. Columns `ID` (the shortest prefix unique among all jobs, at least 8 characters, as every printed id is), `NAME`, `SIZE`, `PROGRESS`, `SPEED`, `ETA`, `STATE`; names truncated in the middle on a TTY, untruncated when piped. `SPEED` and `ETA` are decided but not yet filled: until live rates reach the CLI, they print `-` for every job and `--json` leaves them out. `STATE` reads `downloading`, `queued`, `waiting`, `paused`, `completed`, or `failed`. `--state` takes those names, repeated or comma-separated; `--queue` takes a queue's name ignoring case; one that names no queue is `error: no queue named {name}` / `hint: run 'bitwire queue ls' to list them.`, exit `2`. No rows: `No downloads.` on stderr, empty stdout |
| `show <id>` | Detail pane sections as text: Overview, Sources, Connections, Checksums, Request (names only: `(values hidden)` for headers, `(hidden)` after a sign-in's scheme), and the last 20 log lines; an empty section reads `none`; `--log` prints the full log; when the engine or the tail left earlier entries out, `(earlier entries are not shown)` comes first. A log line is `{UTC time}  {level}  {event words}[: message]` |
| `pause <job>…`, `resume <job>…`, `retry <job>…` | One line per job: `Paused 01HF8Q2K big.iso`, `Resumed …`, `Retried …`. A job the command does not apply to in its state is `error: {id} can't be paused while completed`; one the engine no longer has, `error: {id} is gone` |
| `mv <job>… [--queue <name>] [--before <job> \| --first \| --last]` | One line per job: `Moved 01HF8Q2K big.iso`. `--queue` names the queue by name, ignoring case; `--first` and `--last` place the jobs first or last, `--before` just before another download; at least one is needed and the three places exclude each other, else exit `2` |
| `rm <job>…` | Keeps files by default; `--trash` moves them to the Trash; incomplete jobs require `--cancel`, which deletes partial data. Confirms per *Confirmations*, `-y` or `--yes` skips it. One line per job: `Removed 01HF8Q2K big.iso` |
| `get <url>` | TTY: one line redrawn in place, `big.iso  42% ██████▌░░░░░░  1.9/4.4 GiB  24.3 MiB/s  ETA 2m`; off a TTY, a plain line every 5 s. Done: `Saved ./big.iso (4.4 GiB in 3m 12s, sha256 verified)`. `Ctrl-C` cancels, deletes the partial file unless `--keep-partial`, prints `Cancelled.`, exits `130`. An engine from before events, which has no `events.subscribe`, is asked for the job's view every 5 s instead |
| `watch` | Full-screen TUI: header with total speeds, active count, limit; the `ls` table; footer with key hints. Keys: `↑↓`/`jk` select, `p` pause or resume, `r` retry, `d` remove (inline confirm), `/` filter, `s` cycle sort, `?` help, `q` quit. Refreshes at 4 Hz; on disconnect the header reads `Engine disconnected, reconnecting…`. Off a TTY: exit `2`, `hint: use 'bitwire watch --json' to stream progress` |
| `limit [rate\|off]` | No argument prints global and per-queue limits; `limit 5M` sets 5 MB/s; `off` clears; `--queue <name>` targets a queue |
| `queue` | With no subcommand, `ls`: a `NAME`, `AT ONCE`, `LIMIT`, `FOLDER`, `STATE` table, the default queue first; folders read `~`-written or `-`, limits `unlimited` or an IEC rate, states `paused` or `-`. `create <name> [--at-once N] [--dir PATH]` makes a queue running `--at-once` (3 by default, 1 to 32) downloads at once. `set <name>` renames (`--name`), re-counts (`--at-once`), or re-folders (`--dir`, `''` for the default one); speed limits are `bitwire limit`'s. `rm <name>` deletes it, its downloads moving to the default queue, per *Confirmations*; the default queue cannot be removed, exit `2`. `move <name> --before <name> \| --first \| --last` places it among the others; the default queue stays first. `pause <name>` holds it and pauses its unfinished downloads; `resume <name>` releases it and queues again those its pause paused. A queue is named by name, ignoring case; one that names no queue is the `ls --queue` error, exit `2`. `--json` prints each method's result |
| `config show\|get\|set\|reset` | See *`bitwire config`* below. Invalid value: `error: invalid value 'x' for resume.on_remote_change` / `hint: expected one of restart, fail, trust`, exit `2` |
| `engine status\|start\|stop\|restart\|logs\|diagnostics` | `status` prints version, uptime, data folder, and connected clients; `start`, `stop`, and `restart` control whether the engine is running, `restart` per F-5.1 *Engine connection*. `logs` and `diagnostics` are not built yet: until they are, the CLI has no such commands — `logs` waits on the log files (#638), `diagnostics` on the diagnostics file (F-7.3) |
| `integrate browser` | One line per detected browser: `✓ Chrome  connected`, `✗ Firefox  native host missing, repaired`. A browser is detected by its user-data folder (Chrome, Chromium, Edge, Brave, Firefox). The native-messaging manifest is registered in the browser's own hosts folder (macOS and Linux), or under the data folder with the registry naming it (Windows), and names the bundled `bitwire-nmhost`. `connected` when the manifest is current and its host program exists; `repaired` when it is missing, stale, or unreadable, and is written or rewritten. With no browser detected: `No browsers detected.` on stderr, exit `0`. `--json` prints one array of `{browser, status, reason?}` objects, `reason` one of `missing`, `stale`, `invalid` |
| `completions <shell>` | Prints the script for bash, zsh, fish, or PowerShell |

**`bitwire config`** reads and changes the settings of ARCHITECTURE §12.4 by
their dotted keys. Every value is checked by the engine's own rules, so the
CLI never has a list of limits of its own.

| Command | Behavior |
| --- | --- |
| `config show [--effective]` | One `key = value` line per setting. A list is comma-separated, a list of categories is JSON, no speed limit reads `unlimited`, and another unset value (the manual proxy's host, port, or user) is empty. `--effective` ends each line with where the value comes from, `(default)`, `(file: {path})`, `(stored)`, `(environment: {variable})`, `(flag: --set)`, or `(policy: {origin})`, then names the managed policy and the keys it names that this version leaves out. An engine of an earlier build, which lacks settings added since, shows the settings it has |
| `config get <key>` | The value alone, written as `show` writes it. A setting the engine's build lacks is `error: the running engine has no setting {key}` / `hint: the engine is from an earlier build than this bitwire; restart Bitwire so both are the same version.`, exit `1`; so is a `config set` or a `config reset` of one that the engine refuses. A reply holding a setting that is not of its kind, or without `sources`, is a bad reply, exit `1` |
| `config set <key> <value>` | Keeps the value, as the settings window does, and prints it. Text, numbers, and `true` or `false` are written as they are; a list is comma-separated (`a.example, b.example`) and empty text is the empty list, with no escape for a comma as no list setting can hold one (host names, file extensions, and speeds have none); `categories.builtin` and `categories.user` are JSON; `limits.download` is a speed such as `5MB`, or `unlimited` |
| `config reset [<key>…]` | Forgets what was kept for the keys, so the file's value or the default applies, and prints what is in effect. With no key it resets every setting **except the two category lists**, which are the person's own and are reset only when named; the help says so. It prints `Reset every setting except the category lists.`, or, when a variable, an engine `--set` flag, or the managed policy fixes some keys, `Reset every setting except the category lists and these, which another layer fixes:` and a `show --effective` line for each. It asks no confirmation (*Confirmations* is for commands that lose downloads or files): it forgets only kept preferences, which `config set` puts back |

- A value that is not of its setting's kind (`many` for a number, `yes` for
  `true` or `false`, text that is not JSON) is refused before the engine
  sees it, with the reason as the hint. A value the engine refuses is worded
  from the refusal's typed data: a speed limit by `data.rule` (the range,
  the most presets, a size per second); `history.retention` by
  `data.rule` too (`expected from 1 to 36500 days`, `expected forever, a
  number of days such as 30d, or a number of downloads such as 500 items`);
  a choice, number, size, or duration
  by `data.allowed` (`expected one of …`, `expected a whole number from 1
  to 32`, `expected a size from 256KiB to 16MiB`, `expected a duration from
  100ms to 1h`), with sizes, speeds, and durations in units, never bytes;
  a category by `data.path`; only `storage.default_dir`,
  `tls.insecure_hosts`, `clipboard.extensions`, and `engine.idle_exit`
  (`never` or a duration, which no `data.allowed` form holds), which carry
  no typed data, by the engine's reason. Both exit `2`.
- A key that another layer fixes is refused with exit `1`, naming who fixed
  it, from `data.locked` and the layer's origin: `error: connections.per_job
  is fixed by the managed policy /etc/bitwire/policy.toml` / `hint: ask your
  administrator to change the policy.`; for a variable or an engine `--set`
  flag, `hint: start the engine without it to change this setting.`
- An unknown key exits `2` with `hint: run 'bitwire config show' to list the
  settings.`, before the engine is asked.
- `--json`: `show`, with or without `--effective`, prints the
  `SettingsView` exactly as `settings.get` returns it (its dotted keys,
  `"sources"`, and `"policy"` when the machine has one; no `limits.download`
  when there is no speed limit), and `reset` the `SettingsView` that
  `settings.reset` returns; both validate against those methods' result
  schemas in `api/bitwire-rpc.json`. Against an engine from an earlier
  build, the document is that engine's reply as sent. No RPC result holds one setting, so
  `get` and `set` print the CLI's own document, `{"key", "value",
  "source"}`: `value` as the key's value in `SettingsView`, `null` for no
  speed limit, and `source` a `SettingSource` (`api/cli/config-entry.json`).
- No setting holds a secret (credentials live in the system keychain), so
  nothing is redacted; a setting that held one must be masked here before
  it is built.
- Global options: `--json`, `--no-spawn`, `-q`, `-v`, `--color`, and
  `--data-dir <path>`. `-q` prints errors only: a command that succeeds
  prints nothing, its `--json` document included. `-v` writes, on stderr
  before the result, `bitwire: connected to {endpoint}` and one
  `bitwire: {method} answered in {n} ms` (or `failed in`) per request; `-q`
  with `-v` is a usage error. `--color auto|always|never` and `NO_COLOR`
  are read by every command, but `config` prints no color, so they change
  its output in nothing; the commands that color (`ls`, `get`, `watch`)
  follow them. Without
  `--data-dir` the CLI finds the engine where `bitwired` and the desktop
  app do (ARCHITECTURE §8.2: `BITWIRE_DATA_DIR`, then the per-user
  folders; portable mode joins them with F-7.2); `--data-dir` is an
  explicit override of both that picks the engine of that data folder.

**`ls --json` and `show --json`.** `show` prints the `job.get` answer exactly,
and `ls` the `job.list` answer. `ls` follows `nextCursor`, so
its document is one `job.list` result of the same shape with the jobs of
every page followed, the first page's `total`, and the last page's
`nextCursor`, present only when `--limit` stopped the list before the
end. Its rows carry
`idPrefixLength`. Both validate against those methods' result schemas.

**The job commands** (`pause`, `resume`, `retry`, `rm`, `mv`, `limit`):

- A job is named as everywhere (*Job references*); each reference is resolved before anything changes, and a job named twice is changed once. A reference that fails is that input's failure. With one input it ends the command with its own status (`2` for text that is no id, an ambiguous prefix, or one that matches none); with several, the others still go through, each failure is an `error:` line, and the last line is `{Verb} {k} of {n}.` on stderr, exit `1`. `-q` keeps the `error:` lines and the status.
- Every id printed, in a line or an error, is cut as *Job references* says; the lengths are read after the command, and for `rm`, before the removal.
- `rm`: off a terminal without `--yes` it ends before the engine is asked (exit `2`). A download that is not finished and no `--cancel` is `error: {id} isn't finished` / `hint: add --cancel to remove it and delete its partial data.`, exit `2`, and nothing is removed; each reference that matches nothing is told before it. Every reference is resolved first; each that matches nothing prints its `error:` line, and its `hint:` line when it has one, before the question, which asks only about the downloads matched, and when none matched there is no question. The question is `Remove {n} downloads: {what happens}? [y/N]`, or `Remove 1 download: {what happens}? [y/N]` for one, where what happens is `keep finished files` or `move finished files to the Trash` and, for unfinished downloads, `delete the partial data of {k}`; anything but `y` or `yes` says `Nothing removed.` on stderr and exits with the status of the references that failed (`2`), else `0`. Finished and unfinished downloads are removed in two `job.remove` calls, each naming its group. A removed job whose data the disk would not let go is an `error:` line (`{id} was removed, but its data stays where it was`).
- `limit`: a speed is a number with an optional unit per second, in either case: `K`, `M`, `G` decimal and `Ki`, `Mi`, `Gi` binary, with an optional `B` and `/s` (`5M`, `512Ki`, `1.5GB/s`); a bare number is MB/s, as in the palette. The byte mark is `B` only: `5Mb` is `error: '5Mb' is not a speed` / `hint: Bitwire's speeds are in bytes: use 5M or 5MB, or off.`, exit `2`. A limit of 0 is `error: a limit of 0 would stop every download` / `hint: use 'bitwire limit off' to remove the limit, or 'bitwire pause' to stop downloads.`, exit `2`. A speed above 0 but below 1 B/s, such as `0.5B`, is `error: '{text}' is below 1 B/s` / `hint: give at least 1 B/s, or off to remove the limit.`, exit `2`, before the engine is asked. A speed above 100 GB/s is `error: '{text}' is out of range` / `hint: give a speed of at most 100 GB/s, or off.`, exit `2`. `off` removes the limit. Setting prints `Limit set to 4.8 MiB/s` or `Limit removed`, and with `--queue`, `Limit of queue night set to 4.8 MiB/s`. A speed that is none is `error: '{text}' is not a speed` / `hint: give a number with a unit per second, such as 5M or 512Ki, or off.`, exit `2`, before the engine is asked; one the engine refuses prints its reason, exit `2`. Without a speed, a table `LIMIT`, `SPEED` of `all downloads` and each `queue {name}`; `--queue` prints only that queue.
- Exit codes of a failed call, from the engine's typed error: a value or reference it refuses (`invalid_params`, `invalid_input`, `not_found`) is `2`; a connection that fails or goes unanswered is `3`; any other error is `1`.
- `--json`: `pause`, `resume`, `retry`, and `mv` print the `job.pause`, `job.resume`, `job.retry`, `job.move` result exactly (with inputs that failed, the result of the others, then the failures on stderr and exit `1`); `limit N` prints the `engine.setLimits` result, or with `--queue` the `queue.update` result. `rm` prints one `job.remove` result that adds up its two calls (`api/cli/rm.json`), and `limit` with no speed `{"download", "queues"}` (`api/cli/limit.json`: `download` is bytes per second or `null`, left out with `--queue`, and `queues` are `queue.list`'s views).

`--help` groups commands as Downloads (`add`, `get`, `ls`, `show`),
Control (`pause`, `resume`, `retry`, `rm`, `mv`, `limit`), Organize
(`queue`, `rule`), and System (`config`, `engine`, `integrate`, `plugin`,
`completions`). Each command's help ends with two examples.

- **Accept:** CI proves every RPC method has a subcommand; `--json` output validates against the OpenRPC result schemas, except the documents this section defines as the CLI's own (`config get` and `config set`); each exit code is produced by its scenario.

### F-5.3 RPC API — `MVP` · FR-U3

Documented OpenRPC schema; typed clients for Rust and TypeScript; stable
within a major version. See [ARCHITECTURE §9](ARCHITECTURE.md#9-api-layer).

- **Accept:** contract tests cover every method and error code; the schema snapshot and generated clients are current in CI.

### F-5.4 Remote engine and web UI — `v0.4` · FR-U4

- Engine listens on a configured address with TLS (self-signed with pinning or user cert).
- Scoped tokens: `read`, `control`, `admin`; QR pairing from desktop app.
- Web UI is the desktop front end built for the browser. Pairing and
  devices are managed in Settings → Remote access.
- **Sign-in page:** after the browser's own warning for a self-signed
  certificate, a centered 400 px card: logo, "Connect to Bitwire on
  {hostname}", **Access code** field (masked, paste allowed), **Remember this
  browser** checkbox, **Connect**. The code is exchanged for an `HttpOnly`,
  `Secure`, `SameSite=Strict` session cookie (browser session, or 30 days
  when remembered); the code itself is never stored by the browser.

  | Situation | Component | Text |
  | --- | --- | --- |
  | Invalid code | Field message, error | "This code isn't valid. Pair again from Bitwire on {host}." |
  | Throttled | Inline alert, error | "Too many attempts. Try again in {s} s." |
  | Incompatible engine | Inline alert, error | "This Bitwire version can't be controlled from here. Update Bitwire on {host}." |
  | Token revoked mid-session | Sign-in page with inline alert, warning | "This device was removed. Pair it again." |

- **Differences from the desktop app:**

  | Area | Web behavior |
  | --- | --- |
  | Absent | Welcome flow, tray, Dock, launch at login, Restart engine, Open, Reveal (files are on the engine host) |
  | Notifications | Off until **Allow browser notifications** in Settings → Notifications requests permission |
  | Folder fields | Text field; with `admin`, server-side autocomplete via `fs.listDirs` |
  | `read` token | All mutating controls hidden; "View only" badge beside the view title; Settings read-only |
  | `control` token | `admin` settings read-only, with an inline alert, info, "Changing settings needs full access." |
  | Connection lost | Banner "Connection lost. Reconnecting…", retrying at 1, 2, 4… s, capped at 30 s |

- **Accept:** a `read` token is refused every mutating method with `forbidden`; a request with a foreign `Origin` is refused; the web UI passes the desktop front-end E2E suite.

### F-5.5 aria2 RPC shim — `v0.4` · FR-U5

Implements the commonly used `aria2.*` methods
([ARCHITECTURE §9.5](ARCHITECTURE.md#95-remote-mode-and-aria2-shim-v04)) so
existing front ends and scripts work against Bitwire.

- **Accept:** AriaNg adds, pauses, resumes, and removes a download and shows live progress, unmodified.

### F-5.6 Mobile — `Later` · FR-U6

- Android: Tauri 2 mobile shell over the shared front end, with the engine
  linked in-process. Transfers run as user-initiated data transfer jobs
  (Android 14+) or a `dataSync` foreground service (older releases). Remote
  mode included.
- iOS: Tauri 2 mobile shell in remote-control mode for a desktop/NAS engine;
  share-sheet "Send to Bitwire".
- **Accept:** an Android download survives the app being backgrounded for 30 min; the iOS share sheet adds a job to a paired engine.

---

## 6. Extensibility

### F-6.1 Adapter architecture — `MVP` · FR-X1

All built-in protocols, storage, and post-steps are adapters behind core
ports. The person never meets adapters as such: they see the protocols of F-2, and a plugin's adapters under that plugin in Settings → Plugins (F-6.2).

- **Accept:** `xtask check-layers` passes; every built-in adapter passes its port's contract suite.

### F-6.2 Plugins — `v0.2` · FR-X2, FR-X4, FR-X5

Install, enable, configure, and remove plugins; review and grant requested
capabilities; per-plugin logs and resource usage. Plugins resolve links,
sign requests, verify, post-process (per resource, job, or batch), notify,
react to engine events, run scheduled tasks, and contribute settings,
columns, detail panels, actions, add-dialog fields, and sign-in flows.
Details in [PLUGINS.md](PLUGINS.md).

Settings → Plugins lists Bitwire's own plugins under "From Bitwire", each with its description and **Install**, which shows its permissions as any plugin's does. A plugin's downloads have the source `feed` and their Overview says "Added by {plugin}"; a plugin item that failed its last check or send marks the plugin "Needs attention". This is not built yet: until it is, Settings → Plugins has no "From Bitwire" list, and Bitwire releases none of its own plugins (PLUGINS §13).

- A plugin that requires a capability this version of Bitwire does not provide cannot be installed; the install says it needs a newer version of Bitwire and names what it needs. A capability it asked for that this version does not provide shows as unavailable, and once an update provides it, it is granted only when the person approves it.
- The plugin page's **Settings** tab, **Update to {version}…**, and **Run now** are decided but not yet built: until they are, the page shows Permissions, Activity, and About only, and leaves those out rather than showing them disabled. When the engine the app is connected to can't change permissions, the Permissions tab shows each permission's state with no buttons and, under the list, "This Bitwire engine can't change permissions. Update Bitwire, or remove {plugin} to take them all away."
- **Accept:** the plugin fault-injection suite passes (NFR-R5, NFR-S4); a plugin's declarative settings render in the desktop app and through `bitwire plugin config`; an event handler receives `job.completed` for a finished job and nothing for a private one; a scheduled task runs on its interval and adds a job with `engine.jobs = "write"` but is denied `pause-job`; a host typed into a `url` field is reachable and a private address that was not is refused; a 4 GiB file uploads through `http` with a 64 MiB memory limit; a `batch` step runs once for a 5-job batch; a context action's `copy-text` effect reaches the clipboard.

### F-6.3 Plugin registry — `v0.3` · FR-X3

Settings → Plugins has **Installed** and **Browse**. Browse searches the registry's signed index, filters by kind in plain words, sorts by best match, name, or recently updated, and shows each plugin's publisher (badge "Verified": "{publisher} proved they own {domain}."), description, and kinds; a plugin's page adds its permissions, licence, source, README, and versions, with **Install** and **Report…**. Updates apply automatically (`plugins.auto_update`) unless they ask for new permissions, which wait for **Review update…**. A blocklisted plugin is turned off at the next refresh ("Turned off by Bitwire's registry: {reason}") and can't be turned on; a withdrawn version says so. An untrusted index is ignored ("The plugin list Bitwire received couldn't be trusted, so it kept the one from {time}."), a mismatched package is refused ("Bitwire didn't install {plugin}: its package doesn't match what the registry signed."), and past 7 days Browse is disabled. A report opens the registry's page in the browser; Bitwire sends nothing about the person, and **Use the plugin registry** (`plugins.registry`) turns every request off.

This is not built yet: until it is, Bitwire fetches no plugin list, Settings → Plugins has no **Installed** and **Browse** tabs, **Use the plugin registry**, or **Update plugins automatically**, a plugin's page has no **Report…**, and no plugin is turned off by a blocklist.

- **Accept:** a package with a bad signature or digest is refused; a blocklisted plugin is disabled on the next index refresh; a rolled-back index is rejected.

---

## 7. Settings and data

### F-7.1 Import/export — `v1` · FR-D2

Export settings, queues, rules, and plugin list to a single TOML file; import
from it. Import history from aria2 session files. Secrets are never exported.

- **Accept:** export → fresh install → import reproduces identical effective settings, queues, and rules.

### F-7.2 Portable mode — `v1` · FR-D3

Windows/Linux: run from a folder with `portable.flag`; all data next to the
binary. Credentials use the file vault; no browser integration is registered.

- **Accept:** after a portable session, no file or registry key exists outside the folder and the download targets.

### F-7.3 Privacy controls — `MVP` · FR-D1

- **Crash reports** are an opt-in, off by default (`telemetry.crash_reports`). With them on, a failure in Bitwire's own code, or an error Bitwire caught, saves a report; a process the system ends, for example after a fatal signal, saves none on this computer, the newest 10 kept and older ones removed the next time Bitwire starts, holding Bitwire's version, the system, and where in Bitwire it failed, and never a message, a path, a link, a file name, or anything about a download. The next launch shows the report exactly as saved, with **Save report…** and a link to report the problem. Nothing is sent anywhere. This is built only in part (see [TODO](TODO.md)): for now the setting is turned on only with `bitwire config set telemetry.crash_reports true`, and no screen yet shows, saves, or removes a report. With it on, a failure in the engine's code or in the desktop app's once it has reached the engine, or an error one of them caught, saves a report in the data folder's `crashes` folder, the newest 10 kept and older ones removed the next time Bitwire starts; the CLI saves one only in a run of `bitwire config`; a crash of the app before it reaches the engine saves none.
- **Diagnostics.** A diagnostics file (`bitwire-diagnostics-{YYYY-MM-DD-HHMM}.zip`, at most 20 MB) is made on this computer and never sent. It holds `summary.txt` (the versions of the app, engine and CLI; the system, its version and architecture, the Linux desktop, and the language; the schema version; the engine's uptime or "Engine not reachable"; settings that differ from their defaults, by key; numbers, switches and fixed choices show their value, lists their count, and paths and text only that they changed; downloads counted by state; the number of queues and categories; each plugin's id, version, state and faults in the last 24 h; the extension's browser and version if it connected; and, if logs were cut, the line "Logs from {time}"), the engine's and the app's logs newest first until the file would pass 20 MB, the saved crash reports, and the engine's recent warnings. It never holds a download's link path, name, or file name, a header, cookie, sign-in, or token, the list of downloads, or a path of the person's own; a download is named by its id and host only. This is not built yet: until it is, Bitwire makes no diagnostics file.
- Bitwire collects no usage statistics and shows no switch for them while it has nowhere to send them. Should it gain a destination, sending statistics or crash reports becomes its own opt-in, off by default, with what is sent shown in plain words and a crash report shown in full before it goes.
- "Forget job" removes its history row, request context, and audit events.
  What Bitwire writes to its logs (its log files, and its processes' output when another Bitwire process or the system keeps it as a log) and to the diagnostics bundle identifies a job by its id and host only, never its link's path, its name, a file's name, a header, or a sign-in name; a path of Bitwire's own is written there with the home folder as `~` (`%USERPROFILE%` on Windows). A message to the person, such as the engine's refusal to start, names the full path of the file it is about so they can find it; the app or the CLI that started the engine shows that message, and writes it to a log only with the home folder as `~`. A job's own log, shown in its Log tab, is the job's and is removed with it. What the CLI prints, a refusal's full path included, goes only where its output is sent: a terminal, a file, or a service manager's journal or mail when the person runs it from one.
- Private downloads (`--private`, or **Private download** in the add dialog, and every capture from a private browser window): Bitwire learns no settings for its site, and the file's origin marker records no link. When one finishes, nothing of it stays on disk: its row is deleted as it completes and is shown, with the lock, only until the person removes it or the engine stops; until it finishes it is kept like any download, so it can resume, and removing it forgets it. Copies your system makes of Bitwire's data folder while a private download runs, such as Time Machine backups or file-system snapshots, are outside Bitwire's reach and can keep its link and name. Its notifications never name it ("A private download finished.", "A private download failed."), and it never appears in Recent downloads. Whether a download is private is chosen when it is added. A private torrent stops when its data is complete and does not seed. A filename template's `{counter}` still advances for a private download, which records that a file was named, never which. This is built only in the engine's API so far: the add dialog, `--private` and private browser windows can't ask for one yet, a finished one leaves the list as soon as it completes, and its notifications still name it, and removing an unfinished one keeps its link and partial file until the removal can no longer be undone, as for any download.
- Bitwire's data folder, which holds your downloads list, settings, sign-in token, logs, and crash reports, can be opened only by your own account on this computer: Bitwire makes it so when it starts, and doesn't start if it can't. When it doesn't start for its data folder, it says why, naming the folder, as the app's Start failed screen and the CLI's `error:` line:
  - "Bitwire can't use its data folder, {path}, because it belongs to another user of this computer."
  - "Bitwire didn't start because it couldn't make its data folder, {path}, private to your account: {reason}."
  - "Bitwire didn't start because its data folder, {path}, is on a drive that can't keep it private to your account. Choose a folder on another drive."
  - "Bitwire didn't start because other people on this computer can change its data folder, {path}. Choose a folder inside your home folder, or have its permissions set so only your account can change it."
- **Accept:** after forgetting a job, its URL and filename appear nowhere in the database or logs; NFR-S7 verification passes.
- **Accept:** after a private download finishes, its link and name appear nowhere in the data folder (the database, logs, and pre-migration backups included), and the saved file carries no origin link.

---

## 8. Feature flags

New features land behind runtime flags (`experimental.<flag>` settings) until
their tier ships. Flags are listed in `bitwire config show --experimental` and in
Settings → Advanced. A flag is removed within one minor release of the
feature becoming default.
