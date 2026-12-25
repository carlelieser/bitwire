# QA defects and open questions

Each defect names the scored run that shows it, the check, the doc sentence it
violates, and its severity ([criteria](criteria.md)). Evidence lives in the run
folder under `qa-runs/` (outside git). Defects go to the Engineering Lead;
questions go to the product owner (behaviour) or the architect (mechanism) and
leave their check unscored until ruled.

## Defects

| Id | Severity | Platforms seen | Run · check | Summary | Status |
| --- | --- | --- | --- | --- | --- |
| QA-D1 | S2 | Linux | 2026-12-24T0558 · QA-WEL-01 1.1 | No welcome flow: the first launch opens straight on the main window | NOT BUILT under P-68 (#244 carries the clause); tracked as issue #256 |
| QA-D2 | S2 | Linux | 2026-12-24T0558 · QA-WEL-01 2.2 | The crash reports setting (`telemetry.crash_reports`) does not exist: absent from `settings.get`, and nowhere in the engine, desktop or UI code. Usage statistics are out of scope: F-7.3 says Bitwire collects none and shows no switch | PM: MVP feature to build |
| QA-D3 | S3 | Linux | 2026-12-24T0623 · QA-ADD-03 3.2 | With every row a skipped duplicate, **Download** is disabled with no line saying why | Fixed: #409 (main 65184a34) closed #255; QA-ADD-03 3.2 passes in 2026-12-25T0136 |
| QA-D4 | S2 | Linux | 2026-12-24T1131 · QA-CLI-01 2.1–5.2, 7.1 | The CLI has only `config`: `add`, `ls`, `pause`, `resume`, `rm` and `limit` are unknown subcommands | Closed: #225 merged the F-5.2 status clause; under P-42 its checks score NOT BUILT |
| QA-DB1 | S3 | Linux | 2026-12-24T1241 · QA-SET-00 1.1 | Settings lists Categories between Downloads and Connections; FEATURES lists it after Limits | Fixed in #238: QA-SET-00 3/3 on main 60c83a1c (run 2026-12-24T1407) |
| QA-DB2 | S3 | Linux | 2026-12-24T1303 · QA-SET-03 2.1 | The Remove category dialog says a finished download's file "moves to the folder of the category it gets"; it stays, which P-52 rules is right, so the sentence is wrong | Fixed in #237: QA-SET-03 5/5 on main 60c83a1c (run 2026-12-24T1407) |
| QA-DB3 | S3 | Linux (GNOME Wayland) | 2026-12-24T1421 · QA-SET-43 3.1 (also T1245, T1249, T1313) | With the main window in front, a click on its title bar followed at once by `Ctrl+,` leaves an open Settings window behind; in the other sequences tried it comes forward | Open: carlelieser/bitwire#261. Since #251 it is seen less often, not gone: QA-SET-43 3.1 passed on main 1ae97d66 (T2355) and failed once in two runs on main 9117abac (T0042 failed, T0046 passed). #251 covers the triggers from outside the app; this in-app case is NOT BUILT until slice 2 once #251 merges (P-67) |
| QA-DB5 | S3 | Linux | 2026-12-24T1757 on main ff4e8056 · QA-LSU-02 2.2 | With several downloads selected the detail pane offers only Pause, Resume, Retry and Re-download, not every applicable action; above 1,000 selected it shows neither the capped actions disabled nor "Select at most 1,000 downloads for these."; its heading is the bare count ("1001 selected"). FEATURES §F-5.1: "buttons for every applicable action", "the multi-selection pane shows the same line under its actions" (P-74) | Fixed: #545 (main 628c7def) closed #299; QA-LSU-02 passes in 2026-12-25T1236 |
| QA-DB6 | S3 | Linux | 2026-12-24T2023 (first seen T1941) on main ff4e8056 · QA-PAL-01 1.4 | With 9 results the command palette shows 6 whole rows and a 7th cut by the list's edge, with nothing showing there is more; P-76 rules up to 8 whole result rows, headings not counted, ending on a whole row with a shadow | Open: carlelieser/bitwire#307 |
| QA-DB7 | S3 | Linux | 2026-12-24T2023 (first seen T2000) on main ff4e8056 · QA-PAL-03 1.2 | After typing `sma` in the command palette the Downloads group arrives above the command rows and the highlight stays on the second row, so `Enter` opens the Disk images view and not the download listed first; P-96 rules the first row that can be chosen is highlighted | Open: carlelieser/bitwire#377 |
| QA-DB8 | S3 | Linux | 2026-12-24T2059 on main d2fd7b26 with an engine of main ff4e8056 · QA-WEL-16, an early form that left the earlier engine running (not a scored check) | This build's `bitwire config get`, `set` and `reset` fail with "bad reply from engine: missing field `welcome.version`" when the engine running for the data folder is from the earlier build. ARCHITECTURE, Updates: "Clients of a different version keep working through `api.hello` negotiation." Not known: whether two commits of one unreleased version count as a different version | Open: carlelieser/bitwire#385 |
| QA-DB9 | S3 | Linux | 2026-12-25T0038 on main 9117abac · QA-APP-22 (beside checks 1.1, 2.1, 3.1) | The Start failed screen has no **View log**, for any of three causes; no file of the UI holds the words. FEATURES §F-5.1 Engine connection lists it for the screen and for the slow-start banner, and names only **Save diagnostics…** and **Report a problem** as not built. Not known: whether it waits on the log file (#260) | Open: carlelieser/bitwire#412 |
| QA-D5 | S3 | Linux | 2026-12-25T0508 on main 65184a34 (also T0442–T0529) · QA-LIM-01 3.2, 3.3 | After a limit is chosen in the tray's Speed limit ▸, the menu has both the old and the new limit checked until about 0.3–0.8 s later; after the Custom… window sets a limit none of the presets is, the old preset stays checked for up to about 1 s. The status bar changes within 20 ms. FEATURES §F-5.1 Tray and menu bar: the menu follows `engine.limits` "so a limit set elsewhere shows at once"; P-123: within 100 ms, never two checked. Not known: the menu as GNOME draws it (read over D-Bus) | Fixed: #475 closed; QA-LIM-01 3.2–3.4 pass on screen in 2026-12-25T1250 (main b603bf04) |
| QA-D6 | S3 | Linux | 2026-12-25T0627 on main 8ebf371d (also T0625) · QA-DET-01 2.3 | The detail pane's Overview Details list has no Category row, and its Folder row has no Reveal button (FEATURES §5 Detail pane, Overview 5) | Fixed: #545 (main 628c7def) closed #485; QA-DET-01 2.3 passes in 2026-12-25T1236 |
| QA-D7 | S4 | Linux | 2026-12-25T0640 on main 8ebf371d (also T0639) · QA-QUE-01 1.2 | The queue sheet's name-clash refusal repeats the name as typed ("A queue named default already exists.") instead of the existing queue's name, which P-127 rules it should give | carlelieser/bitwire#487 |
| QA-D8 | S2 | Linux | 2026-12-25T0714 on main 8ebf371d (also T0705, T0712) · QA-REQ-02 1.3 | In the add dialog, ticking Allow sending it unencrypted after the sign-in of an `http` link was refused leaves the row at "Options refused" with the refusal under a ticked box; no Sign in, Download disabled (FEATURES §5 Add dialog: a refusal "stands until its field is edited") | Fixed: #524 (main eb7af41e) closed #493; QA-REQ-02 1.3 passes in 2026-12-25T1215 |
| QA-D9 | S3 | Linux | 2026-12-25T0714 on main 8ebf371d (also T0652, T0705, T0712) · QA-REQ-02 1.2 | A sign-in-required row's second line reads "sign-in needed" instead of the server's answer, "401 Unauthorized" (FEATURES §5 Add dialog, messages) | Fixed: #524 (main eb7af41e) closed #494; QA-REQ-02 1.2 passes in 2026-12-25T1215 |
| QA-D10 | S3 | Linux | 2026-12-25T1250 on main b603bf04 · probe QA-TMP-TRAY550 1.1 | A single left click on the tray icon does not show or hide the main window (16 of 16); a double click toggles it once. The Architect on #552: "a single left click shows and hides the main window, after no more than the system double-click delay" | carlelieser/bitwire#567 |

### QA-D1: no welcome flow on first launch

- Doc: FEATURES §F-5.1 Welcome flow: "Shown on first launch, before the main
  window's content." Not listed as pending in `docs/TODO.md`, so a FAIL by
  criteria §2.
- Reproduce: fresh profile (no `~/.local/share/bitwire`, no
  `~/.config/bitwire`); start `bitwire-desktop`.
- Expected: step 1 with the product name, a one-line description,
  **Get started** and **Skip setup**.
- Observed: the main window with the All view's first-run empty state ("No
  downloads yet"); no welcome step within 10 s, nor on the second launch.
- Evidence: `QA-WEL-01/step1-first-launch.{frame,window}.png`, `.text.txt`.

### QA-D2: privacy controls missing

- Doc: FEATURES §F-7.3 Privacy controls (MVP): "**Crash reports** are an
  opt-in, off by default (`telemetry.crash_reports`)." The same section says
  "Bitwire collects no usage statistics and shows no switch for them", so no
  usage statistics key is expected (the earlier wording of §F-5.1 step 5 asked
  for one).
- Reproduce: fresh profile; start the app; read the engine's settings
  (`settings.get`) or open Settings → Privacy.
- Expected: `telemetry.crash_reports`, off. Lead B's PR #245 registers it.
- Observed: no `telemetry.crash_reports` in `settings.get` (other defaults present:
  `storage.default_dir` = the Downloads folder, `storage.sort_by_category` =
  false); no `telemetry` setting anywhere in `crates/`, `apps/desktop` or
  `apps/ui` at a3b39064.
- Evidence: `QA-WEL-01` check 2.2 in `report.md`; `guest-state.tgz`.

### QA-D4: the CLI's job commands do not exist

- Doc: FEATURES §F-5.2 CLI (MVP, current), Commands table: `add`, `ls`,
  `pause`, `resume`, `rm`, `limit` and the others. FEATURES has no status
  clause for them and `docs/TODO.md` has no line, so a FAIL by criteria §2.
  ROADMAP places "CLI, completions" in phase 4.
- Reproduce: Linux build of main 4e95327a; `bitwire add --help` (or `ls`,
  `pause`, `resume`, `rm`, `limit`).
- Expected: each command exists; `bitwire add <url>` prints `Added <id>
  <name>  <size> → <folder>`.
- Observed: `error: unrecognized subcommand 'add'`, the usage line, exit 2,
  for each of the six. `config show|get|set|reset` work, and so does
  `--no-spawn` with no engine (exit 3, the two documented lines).
- Evidence: `QA-CLI-01/commands.txt` and the report's check 2.1.


### QA-D3: disabled Download with no reason given

- Doc: P-32 (FEATURES F-5.1 Add dialog messages, new row "Nothing to add"):
  **Download** disabled, with "Nothing to add: these links are already in
  downloads." beside it when every checked row is a skipped duplicate.
  Severity S3 per P-32: **Cancel** and `Esc` still close the dialog.
- Reproduce: add FX-SMALL and let it complete; open the add dialog and enter
  the same URL; leave the duplicate row on **Skip**.
- Observed: **Download** disabled; no line beside it (the row shows only
  "Already in downloads (completed)").
- Evidence: run 2026-12-24T0623, `QA-ADD-03/step2-duplicate.{frame,window}.png`
  and `.text.txt`.

### QA-DB1: Settings sections in another order than documented

- Doc: FEATURES §F-5.1 table, Settings: "General, appearance, notifications,
  downloads, connections, limits, proxies, browser integration, categories,
  privacy, plugins (v0.2+), advanced".
- Observed (main 216b7b73, Linux): General, Appearance, Notifications,
  Downloads, Categories, Connections, Limits, Advanced. Categories comes
  before Connections and Limits; the docs put it after them.
- Steps: launch, `Ctrl+,`, read the section list.
- Evidence: run 2026-12-24T1241 (QA B), `QA-SET-00/step1-settings.{frame,window}.png`
  and `.text.txt`.
- Either the list or the sentence is to change; nothing else depends on it.

### QA-DB2: the Remove category dialog promises a move that does not happen

- Doc: P-52 (QA-QB5), the text FEATURES §F-5.1 Confirmation dialogs takes for
  Remove category: "A file already saved stays where it is; if it hasn't
  started and sorting put it in this folder, it goes to the folder of the
  category it gets." FEATURES §F-3.3: "A finished job takes a new category,
  and no other change."
- Observed (main 216b7b73): the dialog reads "…and if sorting put it in its
  folder, it moves to the folder of the category it gets." After **Remove**
  the job's category is `other` and `/home/qa/Bins/small.bin` is where it
  was. The engine is right; the sentence is not. Nothing is lost.
- Steps: sorting on; add a category "Raw data" (bin, `/home/qa/Bins`);
  download `small.bin`; **Remove** on Raw data; **Remove**.
- Severity S3 by criteria §4: wording that misstates what happened.
- Evidence: run 2026-12-24T1257, `QA-SET-03/step2-remove-dialog.*` and
  `step3-removed.*`. Run 2026-12-24T1303 scored the changed scenario: 2.1 FAIL on
  the sentence, 3.1 PASS with the file left in place.

### QA-DB3: an open Settings window is not always brought forward

- Doc: P-52 (QA-QB4), to be FEATURES §F-5.1 Settings, Window: "opening it
  while it is open brings it to the front with focus, by the system's
  activation request where focus is guarded (Wayland's `xdg-activation`), and
  asks for attention if even that is refused."
- Observed (main 60c83a1c and 216b7b73; Ubuntu 26.04.1, GNOME Shell 50.1 on
  Wayland, libgtk-3-0t64 3.24.52, WebKitGTK 2.52.6): Settings is open behind
  the main window, which is in front and has the focus. A real click on the
  main window's title bar followed at once by `Ctrl+,` changes nothing:
  Settings stays behind and the main window keeps the focus.
- Steps: `Ctrl+,`; add a download in the main window; click the main
  window's title bar, then inside its list; click the title bar again and
  press `Ctrl+,` straight after.
- It comes forward in every other sequence tried: `Ctrl+,` with no click
  after the add dialog closes (QA-SET-43 1.1), after a click on the title bar
  and in the list (2.1), and from an empty main window just raised by a
  title-bar click (QA-SET-40 1.2). How long after the title-bar click the key
  must come for it to fail is not measured.
- Evidence: run 2026-12-24T1421, `QA-SET-43/step3-after-title-bar-and-shortcut.*`;
  runs T1245, T1249 and T1313 (`failure.frame.png`,
  `step1-settings-raised.frame.png`) are the same sequence on 216b7b73. Each
  web view's focus before and after the key is in the report. GNOME Shell
  refuses its window list to a script, and the urgency hint and transient
  parent cannot be read from outside: those wait for the build with the
  shell's `window.raise` log line. Tray and menu triggers are not exercised.

## Open questions

| Id | To | Run · check | Question | Status |
| --- | --- | --- | --- | --- |
| QA-Q1 | Product | 2026-12-24T0558 · QA-RTY-01 1.1 | With `retry.max_attempts` 2, FEATURES §F-2.3 says the source gets "at most" 3 requests. A segmented job had 8 connections failing at once; the server saw 9 requests after the failure began, while the engine logged exactly 2 job retries before Failed. Do the limit and the request count apply per job or per connection? | Ruled in P-32 |
| QA-Q2 | Product | 2026-12-24T0558 · QA-ADD-03 2.1 | The duplicate row reads "Already in downloads (completed)". FEATURES gives "Already in downloads ({state})" without saying how `{state}` is written: the sidebar's name ("Completed") or the lower-case word? | Ruled in P-32 |
| QA-Q3 | Product | 2026-12-24T0558 · QA-ADD-03 step 3 | With every row set to **Skip**, **Download** is disabled, so the dialog can only be closed. The docs are silent; is that the intended behaviour? (Scored as Esc for now.) | Ruled in P-32 |
| QA-QB1 | Architect | — · QA-CRH-02 | How can QA make the engine and the desktop shell crash on purpose, and what proves that nothing was sent? | Ruled in A-100 |
| QA-QB2 | Product | 2026-12-24T1229 · QA-SET-40 2.6, 3.1 | Settings → Limits has no "Yield to other apps" and `settings.get` no `limits.auto`, while F-2.12, which it belongs to, is `v1`. MVP or v1? | Ruled in P-51: v1, left out until built (#232) |
| QA-QB3 | Product | 2026-12-24T1235 · QA-ADP-01 | F-6.1 said adapters are "Visible to users only as a list under Settings → Advanced → Adapters"; main has no such list. MVP, or drop the sentence? | Ruled in P-51: no list; sentence rewritten (#232) |
| QA-QB4 | Product | 2026-12-24T1245, T1249 · QA-SET-03 setup | With Settings open behind the main window, `Ctrl+,` in the main window brings nothing forward on GNOME Wayland. FEATURES says only "single instance; opened by `⌘,` / `Ctrl+,`, the tray, or the app menu". Should it come to the front? | Ruled in P-52: yes, on every platform; QA-DB3 |
| QA-QB5 | Product | 2026-12-24T1257 · QA-SET-03 3.1 | Removing a category with a finished download that sorting put in its folder: the dialog says the file "moves to the folder of the category it gets"; the job's category changes and the file stays. F-3.3 Folder reads as if a named file never moves. Which is intended? | Ruled in P-52: the file stays, the dialog\'s sentence changes; QA-DB2 |
| QA-QB6 | Architect (asked by Lead B) | 2026-12-24T1720 on main ca1d9324, T1646 on #251's 64e8aca0 · QA-APP-12, QA-APP-13 | On Linux a link or file path given to `bitwire-desktop` as an argument opens no add dialog, on a first start or a second one, with the window in front or behind. FEATURES F-1.3 names only drops onto the window, the macOS menu-bar icon and the Dock icon; the shell reads no arguments. Should an argument reach the add flow on Linux and Windows? (Was QA-DB4, S2, withdrawn: `--open` is not a documented argument and no document promises this.) | Ruled in P-70: specified in F-1.3 (MVP) on every system, not built; carlelieser/bitwire#286 (`enhancement`), ranked by the PM |
| QA-QB7 | Product | 2026-12-24T1757 on main ff4e8056 · QA-LSU-02 2.2 | With 1,001 downloads selected (none failed), the detail pane reads "1001 selected" and offers one button, **Pause**; it shows no "Select at most 1,000 downloads for these." line, while the context menu for the same selection lists Open, Reveal, Copy URL and Edit… disabled with that line. FEATURES says the pane has "buttons for every applicable action" and "shows the same line under its actions". The pane only ever offers Pause, Resume, Retry and Re-download. Should it offer the others (and so the line), or should the two sentences be narrowed? Scored FAIL S3 until ruled. | Ruled in P-74: FEATURES is right, main is wrong; now defect QA-DB5 |
| QA-QB8 | Product | 2026-12-24T1941 on main ff4e8056 · QA-PAL-01 1.4 | With 9 results under one heading, the command palette shows 6 whole rows and a 7th cut through by the list's lower edge. FEATURES §F-5.1 Command palette, Form, says "search field and up to 8 visible result rows": must 8 rows be wholly visible when there are 8 or more, and may a row be cut off? | Ruled in P-76: up to 8 whole rows, headings not counted, never a cut row; now defect QA-DB6 |
| QA-QB9 | Product | 2026-12-24T2023 (first seen T2000) on main ff4e8056 · QA-PAL-03 2.1 | With three downloads, typing `sma` in the command palette lists small.bin first (Downloads), then "Go to Disk images" and "Density: Compact"; the highlight is on the second row, so `Enter` opens the Disk images view and does not select the download. FEATURES says "`Enter` runs and closes" and heads the input table "Top result", and does not say which row is highlighted after typing: is it the first row whenever the query changes or results arrive? | Ruled in P-96: the first row that can be chosen is highlighted after each change of the query, also when a group arrives later; now defect QA-DB7 |
| QA-QB10 | Product | 2026-12-24T2050 on main d2fd7b26 · QA-SET-45 3.1, 5.1, 6.1 (recorded beside the checks) | Keep history's question, three things FEATURES has no sentence for. (a) While a confirmed change waits on the engine both buttons are off and no control has the focus (it is on the page body); where should it be? (b) `Enter` then `Tab` at once opens the question with the focus on **Remove from history**, because the `Tab` lands in the dialog; "The safe button is the default" holds at opening only. Should a key pressed just after the one that opened the question be let through? (c) After typing 1 over a saved 6 and clicking **+**, the question asks about 1 while the field behind it shows 2. Which number should the field show? | Ruled in P-101, all three defects: (a) the pressed button keeps the focus and reads "Removing…"; (b) a confirmation takes no key but Esc in its first 250 ms; (c) the field shows the number asked about. Scored as QA-SET-45 3.2, 5.2 and 6.1, S3 each; open as carlelieser/bitwire#380 |

## Not defects (checked against the docs)

- The job list without the **Added** column while the detail pane is open:
  FEATURES §F-5.1 Columns, "When the list is too narrow for every shown column,
  Added goes first".
- Sizes in binary units on Linux ("1.4 MB" for 1,500,000 B): FEATURES §F-5.1
  Columns, "decimal on macOS, binary on Windows and Linux".

## Watching (seen while building the harness, not yet scored)

- GNOME's top-bar indicator did not open Bitwire's tray menu for a QMP
  right-click, nor show or hide the window for a left-click; the menu itself is
  published correctly over `com.canonical.dbusmenu`. To be scored by a tray
  scenario before it is reported; it may be the indicator extension in the VM.
- After a confirmation dialog closes, focus goes to the page body rather than
  back to the row, so a second `Delete` does nothing until the row is clicked.
  To be checked against DESIGN's focus rules by a keyboard scenario.
- In run 2026-12-24T1057 (QA-INT-01 step 2), `Shift+F10` meant for the job
  list's header opened the web view's own menu (**Back**, **Forward**,
  **Stop**, **Reload**) at the window's top left instead of the header
  menu; the next run passed. The harness did not then confirm the header
  title had the focus, and now does. Whether the web view's own menu should
  ever show is a question for product if it is seen again.
- (QA B) In run 2026-12-24T1227, one framebuffer frame taken as Settings
  opened showed both windows blank; every later frame was drawn. Seen once.
- (QA B) Just after a download completes, its row and the detail pane show a
  pause-shaped button (runs 2026-12-24T1245 to T1313, `failure.frame.png`);
  moments later it is the folder button (run T1407). To be checked against
  FEATURES §F-5.1 Job list by a list scenario before it is reported.
- (from QA B) Settings windows on GNOME Wayland: product ruled both in
  P-52; `Ctrl+,` not raising an open Settings window is defect QA-DB3 (QA
  B's list). A WebDriver closeWindow on Settings is not used by the
  harness; real `Alt+F4` closes it.
