# Bitwire UI

SolidJS front end shared by the desktop app (Tauri) and the web UI. Commands run
in this folder.

| Command | What it does |
| --- | --- |
| `pnpm dev` | Vite dev server on port 1420, for the desktop shell |
| `pnpm check` | Type-check, including the preview |
| `pnpm test` | Unit tests, and the DOM tests (see Testing components) |
| `pnpm build` | Type-check and production build into `dist/` |
| `pnpm preview:fake` | Browser preview over a fake engine, on port 1421 or the next free one |
| `pnpm gen:rpc` | Regenerate `src/engine/rpc.gen.ts` from `api/bitwire-rpc.json` |

## Rendering UI in a browser

A UI change is rendered with the preview before its pull request, and the PR
says what was seen. Reading the code or running the unit tests does not count.

```sh
pnpm preview:fake
```

Open `http://localhost:1421/preview.html` (the port Vite prints). With no
window chosen the page lists every scenario with links. A link is an address
with these query parameters:

| Parameter | Values | Default |
| --- | --- | --- |
| `window` | `main`, `settings`, `add` (the standalone add window; resize the tab to 640 px wide to see it as the desktop does), `limit` (the tray's **Custom…** window; 360 by 230 px) | the list of scenarios |
| `scenario` | see below | `all` |
| `theme` | `light`, `dark`, `system` | `light` |
| `density` | `comfortable`, `compact` | `comfortable` |
| `view` | a sidebar view key: `all`, `state:waiting`, `queue:q-work` | `all` |
| `add` | `1` opens the add dialog | off |
| `skip` | `1` starts with *Skip the add dialog* on | off |
| `text` | What the add window starts with, as the Dock icon or the tray would send it | empty |
| `empty`, `elsewhere` | A list a start was given, by file name, that has no link (`empty`) or whose every link is on another host (`elsewhere`): the main window shows one toast for each. Repeat for more | none |
| `not-unicode` | For one start, how many of its files had a path that isn't valid text: the main window shows one toast for it. Repeat it for more starts (`&not-unicode=1&not-unicode=2`) | none |
| `pick` | `not-unicode`: every folder pick and **Install from file…** answers that the chosen path isn't valid text | off |
| `locale` | `en-US`, or a test locale: `en-XA` (accented, 40% longer, bracketed) or `ar-XB` (right to left) | `en-US` |

Example: `/preview.html?window=main&scenario=low-space&theme=dark&view=state:waiting&add=1`.

Every load starts from empty browser storage, so an address always shows the same
thing. The add dialog is probed with fake links: a link containing `big` is
4.7 GB, `huge` 40 GB, `small` 3 MB, `unknown-size` has no size; `broken`
answers 404, `unresolvable` has a host that does not resolve, `untrusted` has a
certificate that is not trusted, `needs-cookie` answers 403 until the probe sends a cookie, `needs-sign-in` answers 401 until it sends a sign-in, `host-busy` is answered `connections_in_use` for the host's limit and `all-busy` for the global limit, each after the engine's 5 s wait, as a probe is while those connections stay in use, `host-quiet` is answered `host_busy` at once with a `retryAt` 30 s ahead, as one is while the host is quiet, `unsupported` is refused when added, a link that starts with two slashes in either direction (a file on a share) is refused before it is probed, and `fs.freeSpace` gives no figure for a folder that starts so, `keychain-locked` is refused as an engine whose keychain is locked refuses an add with cookies, and `keychain-unreadable` as one whose keychain holds the key in a form it can't read, `data-folder-full` as an engine whose own data's disk (Macintosh HD) is full refuses any change, and `data-folder-full-unknown` the same with the volume unknown (a setting's text with either word is refused the same); a checksum no algorithm recognizes is refused as `invalid_input`. The fake engine refuses as the real one
does, with the same codes, data, and wording: renaming a download to another's
name, moving one to a folder with `missing`, `a-file` or `read-only` in its
path (refused by the folder's rule), renaming `paused-all.bin`, which sits in
a `read-only` folder, adding into a folder with `inside-torrent` in its path
(a torrent's folder, naming the first download), and setting the download
folder to a path with `missing` or `read-only` in it. `job.previewNames` treats a finished download as a file of its name in its folder, an unfinished one as holding its name, and `Documents` as a folder, so a name typed in the add dialog shows each outcome. Request options given to `job.add`, `job.probe`, and
`job.update` (shared, or an entry's own) are checked by the engine's rules
and refused with its words, `data.field`, and `data.path`; shared cookies,
headers, referrer, or sign-in that links of two sites would take are refused,
as are a sign-in for an `http` link not allowed over it and a login in a link
that has a colon in its user name; the fake keeps only what `job.get` with
`include: ["request"]` shows (names, counts, the referrer's origin, and a
sign-in's kind and whether `http` is allowed), never a value.

Scenarios (`src/preview/scenario.ts`):

| Scenario | Shows |
| --- | --- |
| `all` | A job in every state, pause reason, and failure kind; each disk-full message; a keychain that was locked and saved cookies that can't be read; running jobs with and without a connection target and host limit; every connection status; four queues, one paused; settings from every layer, including environment and `--set`; a left-over `config.toml`; 200 GB free |
| `integrity` | Checksums in every state on the Integrity tab: unverified, verifying 63% (held there), verified from two origins, mismatch on a failed job, an unsupported plugin algorithm, weak MD5 and SHA-1, and none; two running downloads go on to verify, one matching and one not; two jobs with blocks that failed a Content-Digest, red in the segment map; two jobs whose server digest is ignored under your whole-file checksum, one verified and one not yet; one whose server digest is ignored for covering more than was asked for |
| `category-field` | Sorting by category is on, with a category of your own (Anime, for `mkv`, in `/Volumes/Media/Anime`) and one the engine no longer knows (Retired: choosing it in the add dialog or the editor is refused, as after another window removed it); downloads the rules sorted, one chosen by hand, and a finished one for the editor. In the add dialog a link with `by-type-pdf` or `by-type-video` in it reports that media type, which sorts a name without an extension; a job added with no folder goes to its category's folder |
| `published-checksums` | The `integrity` jobs with **Look for published checksums** on: in the add dialog a link with `published` in it has a `.sha256` file beside it, so the Checksum field offers **Use published checksum** |
| `sign-in` | The Sign in sheet: downloads a server asked a sign-in of, each way the engine reports it: Digest and Basic offered, Bearer and Basic offered (a choice of password or token), Bearer alone (a token), refused once already, asked by another site than the link's (no **Sign in…**: the `sign_in_not_sent` words), an `http` link, an `http` link the same host asks of over `https` (the upgrade the engine sends credentials to), nothing Bitwire answers, a realm that is markup, one that imitates the sheet's own words with a line separator and a zero-width space in it, one that looks like a site's origin with a word joiner, soft hyphen, and byte order mark, one whose joiners join Persian and Devanagari letters and an emoji sequence, with the flag of Scotland and a joiner between Latin letters, credentials that may not go to the site that asked, and a proxy's sign-in. Each realm is reported as the engine reports it, cleaned by the rule for invisible characters, cut, and cleaned again. A password or token of `wrong` is refused again after the retry; any other is taken and the download runs. `needed-retry-refused-once` refuses its first retry once it has credentials (the sheet's saved, not restarted state), and takes the next. `bitwirePreview.engine.askAgain("needed-password.iso")` makes that job report another realm, as a server whose request changed while the sheet is open. Credentials for an `http` link are refused unless sent with `allowUnencrypted`, as the engine does |
| `log` | The Log tab: a job with every entry kind, one with 500 entries over three days, one with earlier entries removed, an empty log, a log with only the removal notice, and a running download gaining an entry a second, its connection failures merging into one entry; the every-kind job has merged failures from yesterday, an interrupted entry, a stopped one between two starts, storage failures, and a locked keychain and unreadable saved cookies, and an entry of a kind no version knows; one job's log refuses to read until `bitwirePreview.engine.repairLogs()` (the tab's alert, then its clearing), and one's first read takes 4 s (the loading line) |
| `log-reconnects` | The `log` scenario with the engine going away after 10 s and answering the first reconnect |
| `categories` | The sidebar's Categories group and the Filter popover's category control: every built-in category has downloads in states of their own, the built-in Audio is renamed Sounds, and the person's Audio and Fonts have downloads too; `bitwirePreview.engine.settingsPatch({ "categories.user": [] })` removes both, which a selected Fonts view falls back from to All |
| `category-settings` | The Settings window's Categories section (`window=settings&section=categories`): the built-in Audio renamed Sounds, the person's Fonts and Audio with downloads in them (a removal says how many), and Anime with a folder of its own; sorting by category on. The fake engine refuses categories as the engine does: a name that cannot be a folder's name or that another category has, an extension that is not letters and digits, a folder that is not a full path or has `missing` or `read-only` in it, a built-in id in the person's list, more than 64 of the person's |
| `category-settings-locked` | The Categories section with the built-in list fixed by a variable, the person's by the managed policy, and sorting by category by a flag |
| `category-settings-user-locked` | The Categories section with the person's list fixed by the managed policy and its Audio sharing the name of the built-in Audio's default, so restoring the built-in list is unavailable |
| `category-settings-unmounted` | The Categories section with Anime's folder on a drive that is not mounted, so a change to the person's list is refused and names Anime |
| `search` | The job list's search field: 1,200 quarterly reports (a search for `report` reads two pages), 6,000 archives (a search for `archive` reads six pages of 0.7 s each, so the pages are seen arriving, with "still reading" until the last), and three running downloads whose rows update in place, names with accents, `ß`, `ł`, a host written in Unicode (`bücher`), and Chinese, Japanese, and Thai text; a search for `slow` answers after 4 s (the list says "Searching…" until then); a query of 17 words or 1,025 bytes is refused with the engine's limit. `bitwirePreview.engine.queryReads` lists the `job.list` calls that carried a query |
| `search-busy` | The `search` scenario with an engine that is never quiet: four downloads change between running and paused ten times a second. A search reads nothing for those state changes, which `bitwirePreview.engine.queryReads` shows |
| `search-filter` | The Filter popover over the busy variant: four downloads flip between running and paused ten times a second, so a state filter lists and drops them at each flip and reads nothing (`bitwirePreview.engine.queryReads`), and three running downloads have no known size, which a size filter leaves out. Queued reports are in the Work queue |
| `search-reconnects` | The `search` scenario with the engine going away after 10 s and answering the first reconnect |
| `file-conflicts` | Name clashes: four failed downloads, one for each way a name stops a job (`report.pdf` skipped, `budget.xlsx` stopped by Fail, `appeared-while-fetching.zip` whose file has gone since, `folder-in-the-way.zip` held by a folder); the finished `report.pdf` and `budget.xlsx` still hold their names, so **Retry** fails them again until one is renamed; `photo.png`, whose file another download replaced (no Reveal, no Open). `annual-report.pdf`, running with Overwrite (its Detail pane says it replaces a file). The setting is Skip, so an add dialog row named `report.pdf` is left out with a toast, and with **Overwrite** it replaces it |
| `proxies` | Settings → Proxies (`window=settings&section=proxies`) at its defaults: Mode is System, which the engine does not read yet, so its line says downloads connect directly. The fake engine refuses as the real one does: Manual with no host or port (the section holds the choice and says what is missing), a host that is not one, a port outside 1 to 65535, a blocked port such as 6000 or 25, a bypass line that is none of the four forms, and more than 256 bypass entries |
| `proxies-manual` | Settings → Proxies with a SOCKS5 proxy set in the window: Type, Host, Port, Resolve DNS through proxy, and a Bypass list of a host, a *.domain, and a range |
| `proxies-policy` | Settings → Proxies with the managed policy fixing the mode, the proxy, and the bypass list: every control is disabled and says the organization's policy sets it |
| `proxies-variable` | Settings → Proxies with a variable setting the mode to None: the other rows are hidden, and Mode says which variable sets it |
| `proxies-variable-manual` | Settings → Proxies with a variable setting the mode to Manual while no host or port is set: Mode is disabled, Host and Port are editable, and the section saves the two together once both are valid |
| `conflict-setting-stored` | Settings → Downloads with **When a file already exists** on Overwrite, set in the window |
| `conflict-setting-variable` | The same setting fixed to Skip by a variable, so the window cannot change it; `policy-locked` fixes it to Fail |
| `conflict-setting-overwrite-variable` | The same setting fixed to Overwrite by a variable: the note shows, and no question is asked |
| `history-retention` | Settings → Downloads with **Keep history** on Forever over 12 finished downloads (1 to 400 days old): 30 days removes 7 and asks first, 5 items removes 7, 500 items removes none and is set at once; `0`, `1.5`, and `36501` days are refused |
| `history-retention-stored` | The same with **Keep history** at 400 days: 399 days removes 1 and asks, 500 days removes none |
| `settings-held` | The `history-retention` scenario with an engine that takes 6 s to answer every settings change, removal, re-download and queue deletion, so a confirmation that waits on it (**Keep history**, any section's **Restore defaults**, **Reset all settings**, **Clear completed**, an overwrite, a skipped certificate check, a category's **Remove**, a download's **Remove** or **Re-download**, a queue's **Delete**) can be seen waiting |
| `history-retention-clock` | The engine still watching the computer's clock: 30 days asks with 7 removed now and 3 more later, 401 days with none now and 3 later |
| `history-retention-variable` | **Keep history** fixed to 30 days by a variable, so the window cannot change it; `policy-locked` fixes it to 90 days |
| `proxy-not-set` | Manual proxy mode with no host or port, set in the window: `proxy-not-set.iso` failed on it (row "Failed · proxy not set", the alert with **Open proxy settings**), and `proxy-not-set-retrying.iso` waits to retry |
| `proxy-refusal` | A manual HTTP proxy set in the window: `refused-403-http.iso` failed with a 403 on an `http` link and its alert adds "Your proxy may be the one refusing."; `refused-403-https.iso` and `gone-410-http.iso` do not; Settings → Proxies at System or None takes the sentence away at once |
| `proxy-not-set-policy` | The same with the mode set by the managed policy: the alert says the organization's settings turned it on |
| `empty` | No downloads, none ever added |
| `welcome` | First run: the welcome flow over a data folder nobody has set up, every setting at its default; step 2 refuses a folder with `missing` or `read-only` in its path; finishing lands on All with its first-run empty state |
| `welcome-engine-stops` | First run, and the engine stops 3 s in and does not come back: the flow stays, with the engine-stopped banner and **Restart engine** over it, until Start failed replaces it about 7 s later |
| `welcome-policy` | First run with the managed policy fixing the download folder and sorting by category, so step 2's controls are disabled with the policy's note |
| `welcome-rerun` | A data folder the flow has been through, with downloads, the folder `/Volumes/Archive/Downloads` and sorting on: **Run setup again** in Settings (`window=settings`) shows the flow in the main window (`window=main`, another tab) from those values, and ending it returns to the view and selection the main window had; the engine's `settingsPatch` rejecting (see the scenario's description) shows the re-run's refused-save alert |
| `welcome-fixed` | First run with the managed policy fixing the welcome mark at 0: Done, Skip and Skip setup close the flow for the run without writing it |
| `empty-cleared` | No downloads left after a cleared history |
| `many-jobs` | 10,000 jobs, 100 of them downloading and reporting progress four times a second, for measuring scrolling |
| `many-links` | The add dialog (`window=add`, or `window=main&add=1`) starts with 10,000 links of each size the fake knows, some failing; the engine takes 5 ms to answer each probe, so rows are seen checked two at a time. For the list's window, its keys, and its long tasks |
| `request-options` | Downloads with saved headers and cookies, a user agent, a referrer, a connection limit, and a speed limit, for the editor: one with all of them (its speed limit 2.5 MB/s), headers only, a cookie only, none, one downloading (its speed limit 750 KB/s, which a save changes at once), four with a sign-in (`options-signed-in`, `options-token-saved`, and two on an `http` link: `options-signed-in-http` with the sign-in allowed over it and `options-http` with none),  and four whose keychain fails reading (`keychain-read-locked`, `keychain-read-lost`) or saving (`keychain-save-locked`, `keychain-save-lost`) the options, as the word in the name says; in the add dialog a link with `limit-capped` in it refuses an own speed limit above 2 MB/s, as an engine with a lower cap would |
| `request` | The Request tab, with these downloads: `options-all-saved` (every option saved), `options-headers-only`, `options-cookie-only`, `options-none`, `options-while-downloading`, `options-signed-in` and `options-token-saved` (a saved sign-in of each kind), `options-signed-in-http` and `options-http` (an `http` link, with a sign-in allowed over it or none), `options-finished` (a referrer, no **Edit…**), `options-slow-read` (every read takes 4 s: the loading line), `options-keychain-read-locked` and `options-keychain-read-lost` (reading the options fails and stays failed), `options-keychain-read-recovers` (a locked keychain: four reads fail, the fifth, **Retry** after the automatic ones, answers), and `options-keychain-save-locked` and `options-keychain-save-lost` (their reads answer; saving in the editor fails). |
| `low-space` | 2 GB free, for the add dialog's warning |
| `space-unreadable` | The engine cannot read the free space |
| `undo-files-gone` | **Undo** brings rows back, but the Trash was emptied of their files |
| `undo-expired` | **Undo** comes too late: the engine has made the removal final |
| `engine-stops` | The engine goes away after 3 s and stays away |
| `engine-reconnects` | The engine goes away after 3 s and answers the second reconnect |
| `counts-retry` | The first three reads of the sidebar's counts fail: no numbers show at first, and they arrive at the third retry, 7 s in (retries at 1, 2 and 4 s) |
| `load-retry` | The first reads of what the list loads fail: the downloads once, the queues and the categories twice, the download history three times, the counts four times. The banner names one failure at a time, and each goes when a read of what it names answers (retries at 1, 2 and 4 s). A failure count is used up by any call of the same engine method, such as the Settings window's `settings.get`, so it holds for the main window opened alone |
| `insecure-hosts-none`, `insecure-hosts-file`, `insecure-hosts-variable` | Settings > Advanced with no host skipping certificate checks, hosts from `config.toml`, and hosts a variable fixes |
| `start-failed`, `start-failed-config`, `start-failed-newer`, `start-failed-policy` | The engine does not start; the second adds the default-settings action; the third says the data is newer, offers only **Check for updates**, and the check finds an update; the fourth says the organization's managed policy cannot be applied and to contact an administrator, with only **Restart engine** |
| `start-failed-config-elsewhere` | As `start-failed-config`, but another window starts the engine just before **Start with default settings** is pressed: the settings are kept, the window joins the engine, and a toast says so (#462) |
| `limit-custom` | The engine's download limit is 3 MB/s, which is no preset: the status bar says so and the speed limit window starts from it |
| `limit-fixed` | A variable fixes the download limit at 2 MB/s, so every change is refused: the speed limit window, the status bar popover, and the palette say the variable sets it |
| `limit-policy` | The managed policy fixes the download limit at 2 MB/s, so every change is refused: the speed limit window, the status bar popover, and the palette say "Set by your organization's policy." |
| `limits-stored`, `limits-file`, `limits-variable` | Settings > Limits with a stored limit and 8 presets (a ninth is refused), a limit and presets from `config.toml`, and ones a variable fixes; the queues Work and Overnight carry speed limits in every scenario |
| `idle-exit-file` | Settings > Advanced with `config.toml` stopping the engine after 2 hours idle, a time **Stop engine when idle** does not offer, shown first in its list; `policy-locked` locks it at Never |
| `clipboard-on` | The clipboard monitor on, with its extension list |
| `clipboard-blocked`, `clipboard-focused-only`, `clipboard-unreadable` | The monitor on where the system refuses every look, shows the clipboard to a focused window only, or can't be asked |
| `notifications-denied`, `notifications-unknown`, `notifications-unreported`, `notifications-screen-only`, `notifications-unreadable` | The Notifications section where the system has turned notifications off, has not been asked, does not say (Linux), answers them only on the screen (Windows, run as administrator), or can't be asked |
| `connection-refused` | The engine refuses the shell's token: the start-failed screen with the engine's reason |
| `plugins` | The engine has plugins, which only this scenario has: GitHub Releases and ntfy between them use every field type, predicate, and effect, with an option source that fails once, a test button that fails once, and a sign-in that finishes after 3 s; Mirror Finder asks `paused-needs-input.bin` a question, and its saved settings, an older version's, hold a region no longer offered and a relay whose user name and password the engine took out; GitHub Releases failed `bitwire-2.3.0-private-symbols.zip` for want of a sign-in, which **Sign in to GitHub Releases** answers; Media Info is turned off; one plugin's text is markup, with joiners that join, a joiner that joins nothing, a right-to-left override, and a flag whose tags spell no subdivision, one's description is refused, one is faulted with an update whose new high-risk permission needs approval, one (Broken Panel) offers an update that says it adds permissions but lists none, one blocked; **Install from file…** offers in turn a verified, an unsigned, and a high-risk package under a hostile name, each in the install review; a plugin's link asks first, naming its host. In the add dialog a `/releases/` link shows GitHub Releases' fields (its assets follow the platform and the link's version) and, unless the row's category is Documents, its signature check, with ntfy's summary once for each call's rows (a duplicate added again or replaced is a call of its own); a link with `release-updated` in it is refused for Linux, which the updated plugin no longer offers; `mediainfo` names Media Info, which the engine turned on after the list was read, so the row says it is off; `hostile` names the markup plugin; `refused-panel` names the one whose description is refused. Every other scenario has none, as the engine does today |

Checksums: the add dialog's Name and Checksum fields and the editor's Checksum
field work against the fake engine, which refuses a text the real engine would
refuse. In the add dialog, `d41d8cd98f00b204e9800998ecf8427e` reads as a
recognized MD5 and `abc` as malformed. A download with a
checksum in an algorithm the fake engine has is hashed for 5 s after it
downloads (reporting `verifiedBytes`) and then completes, unless its digest
ends in `dead`, which never matches: the job fails with `checksum_mismatch`
and shows the computed digest. A checksum in any other algorithm, such as
`xxh3:2d06800538d394c2`, is shown as unsupported and not enforced.

Progress and state changes arrive on a timer: downloads advance and finish, and
two waiting jobs retry when their time comes, run for 8 s, and wait again. The
fake engine answers every RPC method, and changes it is asked for (pause, move,
queue and settings edits, adds, removals and their undo) persist until the page
reloads. The settings
window opens in its own tab with its own engine, so the two do not share state.
Shell calls that would leave the page (reveal, open, update, closing the add
window) are recorded in `bitwirePreview.shellCalls` in the console.
`bitwirePreview.sendToAdd(text)` sends text to the add dialog the way a drop on
the Dock icon does. A drop on the page itself is a real browser drop, or a
`drop` event dispatched with a `DataTransfer`.
`bitwirePreview.desktop` stands for what the real shell runs itself, the
clipboard monitor and the notification center: `copy(text)` copies as another
app does, `setAttended(false)` makes the window count as hidden, so a copy or
a job that finishes or fails posts a notification instead, `shown` lists the
notifications posted, `activate(id, action)` activates one (`default` is the
notification itself), and `failClipboard(cause)` makes the monitor fail.

### How it stays in step and out of the build

`src/preview/engine.ts` implements every method of the generated `EngineApi`,
and its defaults are typed against `SettingsView`, so a schema change that adds
or changes a method or setting fails `pnpm check` until the fake is updated. The
fake shell implements `Shell`.

`preview.html` is a second HTML entry. `vite build` builds only `index.html`,
so nothing under `src/preview/` reaches `dist/`; CI fails the build if the string
`bitwire-preview` appears there. Check locally with
`pnpm build && ! grep -r bitwire-preview dist`.

### Measuring the job list

NFR-P7 asks that a 10,000-job list scrolls while 100 jobs report progress with a
p99 frame of at most 16.7 ms and none over 50 ms. Method:

1. Open `/preview.html?window=main&scenario=many-jobs` in a real browser, with
   the page in front (a hidden tab gets one frame a second).
2. In the console run `await bitwirePreview.measureScroll({ seconds: 10, pixelsPerSecond: 3000 })`.
   It watches the idle page for a second to learn the display's refresh
   interval, then moves `scrollTop` down and up the whole list from each
   `requestAnimationFrame` and times the frames with the same clock.
3. A frame is shown on a refresh, so its time is counted in whole refresh
   intervals. At 120 Hz a 17.4 ms frame is two intervals, the same as a 16.7 ms
   one, and does not count as a miss.

Results so far, Chrome 156 on an Apple-silicon Mac, 120 Hz display, 10 s runs,
all taken while other builds were running on the machine. They do not show the
requirement met:

- 1280 x 800 page at 2x, 3,000 and 20,000 px/s: four of five runs had a p99 of
  16.6 ms (two refreshes) and none had a frame over 50 ms; the fifth had 10
  frames over 16.7 ms and a p99 of 24.9 ms.
- The pane's default size (959 px wide, about 1,150 px high): a p99 of 24 to 25 ms
  in three runs.

NFR-P7 is therefore not yet verified. It needs runs on an otherwise idle machine
at the default window size; record them here and then delete the matching line
in `docs/TODO.md`. The figures are not a CI gate.

The refresh that runs four times a second used to redraw every visible row; it
cost about 5 ms of script in a scrolling page. It now redraws only the rows whose
job changed (`src/jobs/rowSignals.ts`) and costs about 1.7 ms.

## Strings and the catalogue

Every string the person reads is to be a Fluent message in `locales/en-US/` at
the repository root, one `.ftl` file per folder of `src` (`engine.ftl` for
`src/engine`), each id starting with that folder's name. A screen calls
`message(id, args)` from `src/i18n`; never at a module's top level, since the
window's language is set just before the first render. A value put on screen
on its own (a name, path, host, or the engine's reason) goes through `Value`
from the component layer; a value placed in a sentence is an argument. `message(id, args)` is
plain text with no direction mark; a screen that shows a sentence with a value
in it calls `sentence(id, args)` and renders it through `Prose`, which sets each
value in its own direction run with an isolating element (`<bdi>`), so copied
text carries no mark. A sentence a screen still shows through `message` alone is clean but its
values share the sentence's direction run; moving it to `sentence` is the fix. Numbers and dates passed as
arguments format in the system's region; counts use the message's plural
forms. Dates show in the runtime's time zone: `DATETIME()` ignores `timeZone`,
as Fluent's does, and no message uses it today. In development and tests a
missing message or argument throws; a release build falls back to en-US, then
shows the message's id.

### What the checks see

`pnpm test` fails these beyond the counts in `src/i18n/literals.allowlist.json`
(2 files, 25 strings: the `errorDetails.json` and `failureDetails.json` wording, which the desktop shell reads at compile time until it gains its own catalogue) and
`src/i18n/physicalCss.allowlist.json` (2 files, 3 declarations, all `translateX` motions):

- In every non-test `.ts` and `.tsx` file under `src`, inside JSX and outside
  it, three things are counted. Left out are tests (`*.test.ts(x)`),
  `src/testing/`, `src/preview/` (dev-only; two guards keep it out of the release. The real gate is
  `src/testing/previewImports.test.ts`: no non-test file outside `src/preview/`,
  `src/testing/` and `src/request/fakeApi.ts` imports from it, and none outside
  `src/preview/`, `src/testing/` and `src/add/pluginHarness.tsx` imports
  `src/testing/` or `src/request/fakeApi.ts`, which reach it; the finder reads
  `import`, `export ... from`, `import x = require()`, `import()` (also with a
  template), `require()` and `import.meta.glob`, and does not see a specifier
  built from a variable or `new URL(path, import.meta.url)`. The build guard is a backstop:
  `vite.config.ts` fails a release build whose output holds the marker that
  every `FakeEngine` carries, so it catches a bundled fake engine, not a bundled
  `fakeSettings.ts` alone), and by exact path the check
  itself (`src/i18n/literals.ts`, `literalRules.ts`, `literalSources.ts`,
  `literals.fixtures.ts`, `allowlist.ts`), `src/add/pluginHarness.tsx`
  (test support), and `src/design/css.ts`, `src/design/tokens.ts`,
  `src/engine/codegen.ts` and `src/i18n/catalogueModule.ts` (build/data
  files). Which rule found each string is not asserted
  anywhere: a count by rule would change with every extraction.
  - JSX text with a letter, and a string or plain template between braces among
    an element's children (also as a branch of `?:`, `&&`, `||` or `??`).
  - By position (`src/i18n/literalRules.ts`): a string or template that is the
    value of a JSX prop or an object property named in `PERSON_FACING` (`title`,
    `aria-label`, `aria-description`, `placeholder`, `alt`, `label`, `keep`,
    `confirm`, `body`, `legend`, `hint`, `description`, `message`, `text`,
    `defaultName`, `summary`, `emptyText`, `submitLabel`; `label:` counts
    anywhere, inside `action`, `actions`, `alternatives` and `checks` too), or an
    argument of a call that shows text (`notifyAdded`, `toast`, `removedToast`),
    each also as a branch of `?:`, `&&`, `||` or `??`. A template with a
    substitution counts when its fixed parts hold a word of two or more letters.
  - By prose, the catch-all: a string or template, wherever it sits (a
    constant, a helper's return, a ternary in plain code), whose fixed text holds
    two or more words of two or more letters separated by a space, or one
    capitalised word with lowercase letters ("Paused"). Not counted: import and
    export specifiers, `declare module` names, `require()` and `import()`
    arguments, object keys, enum members, class property names, type literals,
    `className`, `class` and `data-testid`, a string that is itself a URL
    (`scheme://...` or a leading `/`, no spaces), values inside a `style` prop,
    arguments of `console` calls (up to the nearest function), and a string
    that is an operand of `===`, `!==`, `==` or `!=` or a `case` label (a
    compared string is never shown itself). An array of key names such as
    `["ArrowUp", "Home"]` is still counted. The prose rule is a heuristic, so
    it also counts some text that is not for a person (such an array, developer
    `Error` text, which can reach a person through a refusal); those sit in the
    same counts and fall when the string is extracted or moved.
- In the JSON that holds wording (every `.json` under `src` except the
  allowlists, `__fixtures__` and `rateLabels.json`): one entry per line that
  gives a key a string with a letter in it. `src/jobs/failureDetails.json`
  (11 entries) and `src/jobs/errorDetails.json` (11) are counted as one file
  each; the desktop shell reads both with `include_str!`, and each leaves the
  list when the shell reads its wording from the catalogue.
- In a stylesheet: a property naming left or right (margins, paddings,
  borders, radii, insets, `left`, `right`); `float`, `clear` or `text-align`
  set to left or right; a four-value `margin`, `padding` or `inset` whose right
  and left differ; a `translateX` by anything but zero (allowlisted where the
  motion is meant to be physical). It does not see `translate()`,
  `translate3d()`, the `translate:` property, or four-value `border-width`,
  `border-style`, `border-color` and `border-radius`; none is used today.

A count may only fall: a file with fewer than its count fails until the count
is lowered, and a file with none leaves the list. A file not on the list has
count 0. A count is not a list of strings, so a file that extracts one string
and writes a new one stays within its count; review catches that, not the test.
When the test fails, the fix is the catalogue (the steps below), never a higher
count or a new entry.

The literal check reads each file with TypeScript 7's compiler API
(`typescript/unstable/sync`). `typescript` is pinned exactly, so an upgrade is
a pull request of its own, and the test fails if a file on disk comes back
unparsed, a `.tsx` not as TSX or a `.ts` not as TS, or if a canary file holding
every failing form passes.

What the checks do not see:

- Text the desktop shell writes in Rust (the tray, the menus, dialogs and
  notifications); the shell gets its own check when it reads the catalogue (P-80).
- A single lowercase word outside a listed position (`"was"` and `"were"` in
  `add/notices.ts`), and the lowercase pieces of a concatenation: `"Saved " +
  name + " files"` is judged piece by piece and `" files"` is not seen.
- `${n} MB`, `${n} items` and `{} of {}` outside a listed position (one
  lowercase word); a record such as `{ video: "video" }` of lowercase words
  that are shown later (`add/model.ts`); words with digits ("MD5") or one letter.
- Props and properties that are not on the shared list (`name`, `heading`,
  `tooltip`, `reason`, `unit`) when their value is a lowercase word, class
  properties and getter or method returns of a lowercase word, and text set
  with `setAttribute`.
- Text computed or received at run time (the engine's replies, plugin text).
- Strings in stylesheets (`content:`), in `index.html`, in JSON other than the
  two named above, and in JSON entries that span lines.
- Everything under `src/preview/` and the files named above as left out.

So an empty allowlist does not by itself finish the
work. Issue #321 is done when all three hold: the literal allowlist is empty;
QA's en-XA pass over every screen and state shows no text outside the brackets,
apart from the values P-80 never translates (names, links, hosts, paths, keys,
ids, versions, log lines); and every count in that pass uses the catalogue's
plural form, with no "(s)". The right-to-left half of NFR-C4 stays with the
mirroring work. Screenshot tests of the test locales are issue #394; until
they land, that pass is done by eye in the preview.

To extract a screen (the Start failed screen, `src/engine/`, is the example to
copy):

1. Move each string into its folder's `.ftl`, with a comment naming each
   argument and what it holds. Counts become plural forms, never code branches.
2. Replace it with `message(id, args)`; a label in a table becomes a function
   that calls `message` when the screen draws.
3. Show values with `Value`, `kind="link"` for hosts and links.
4. Turn the screen's physical sides into logical ones (`margin-inline-start`,
   `inset-inline-end`, `text-align: start`).
5. Lower or remove the files' entries in both allowlists, and move the
   folder's `.ts` strings too, though no check counts them yet.
6. Open the screen in the preview with `&locale=en-XA` and `&locale=ar-XB`, in
   light and dark: in en-XA every word but the values is bracketed and
   accented and nothing clips; in ar-XB the layout mirrors.

The test locales are generated from en-US by the catalogue plugin in
`vite.config.ts` for the dev server and the tests only. `vite build` leaves
them out and fails if their bracket reaches `dist/`.

## Testing components

`pnpm test` runs two vitest projects (`vite.config.ts`). `*.test.ts` files run in
node and test pure code: models, reducers, formatting. `*.dom.test.tsx` files
run in jsdom and render a component with `@solidjs/testing-library`. The split
is by file name, so a pure test never pays for a DOM, and a test that needs one
cannot forget to ask for it.

A UI test proves a bound on work by counting: the calls into a fake gateway, the
rows drawn, the runs of an effect, at two sizes with the exact counts expected,
never by timing, and never by processing 10,000 rows where a few hundred show
the same. No test or config raises vitest's time limit (`timeout` options, a
number after the test function, `testTimeout`, `vi.setConfig`):
`src/testing/testTimeouts.test.ts` fails on one unless the file is in
`ALLOWED_OVERRIDES` in `src/testing/testTimeouts.ts`, with its reason.

A test belongs in the DOM environment when what it checks exists only once a
component is rendered: the order Tab moves focus, where focus goes after a
dialog closes, what a tab unmounts, an effect that reruns when a prop changes.
It does not when the behaviour is a function of its inputs: move that logic out
of the component (as `queueForm.ts` is out of `QueueSheet.tsx`) and test it in
node. jsdom does no layout, so scrolling, sizes, and CSS are not testable there;
render those in the preview.

To write one, name the file `Thing.dom.test.tsx` next to `Thing.tsx`, render a
small host with `render(() => ...)` (give a dialog a trigger button, a tab a
parent holding the signal), and drive it with `person()` from `src/testing/user.ts`,
which is `user-event` set up for the fake clock. Query as a user would: by role,
label, and text, and assert on `document.activeElement` or what is in the
document. What a test rendered is unmounted after it.

Time is fake in every DOM test (`src/testing/dom.ts`). Never wait on the clock:
a component that defers work to the next task (a sheet focusing its first field,
a dialog giving focus back) is run with `settle()`, which advances the fake
clock by nothing more than that task. No `sleep`, no `waitFor`, no real timers.

A component that reads from the engine is given an `EngineApi` over a stub
caller, and `await settleReads()` lets the reads it started answer. jsdom lays
nothing out, so a test of scrolling gives the element its `scrollHeight`,
`clientHeight`, and a `scrollTop` that stays where it is put (`LogTab.dom.test.tsx`).
