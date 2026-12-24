# QA defects and open questions

Each defect names the scored run that shows it, the check, the doc sentence it
violates, and its severity ([criteria](criteria.md)). Evidence lives in the run
folder under `qa-runs/` (outside git). Defects go to the Engineering Lead;
questions go to the product owner (behaviour) or the architect (mechanism) and
leave their check unscored until ruled.

## Defects

| Id | Severity | Platforms seen | Run · check | Summary | Status |
| --- | --- | --- | --- | --- | --- |
| QA-D1 | S2 | Linux | 2026-12-24T0558 · QA-WEL-01 1.1 | No welcome flow: the first launch opens straight on the main window | PM: MVP feature to build |
| QA-D2 | S2 | Linux | 2026-12-24T0558 · QA-WEL-01 2.2 | Privacy settings (usage statistics, crash reports) do not exist: absent from `settings.get`, and nowhere in the engine, desktop or UI code | PM: MVP feature to build |
| QA-D3 | S3 | Linux | 2026-12-24T0623 · QA-ADD-03 3.2 | With every row a skipped duplicate, **Download** is disabled with no line saying why | Sent to lead |
| QA-D4 | S2 | Linux | 2026-12-24T1131 · QA-CLI-01 2.1–5.2, 7.1 | The CLI has only `config`: `add`, `ls`, `pause`, `resume`, `rm` and `limit` are unknown subcommands | P-42: closes when the F-5.2 status clause merges; its checks then score NOT BUILT |
| QA-DB1 | S3 | Linux | 2026-12-24T1241 · QA-SET-00 1.1 | Settings lists Categories between Downloads and Connections; FEATURES lists it after Limits | Lead B: accepted, the list changes (`fix/settings-section-order`) |
| QA-DB2 | S3 | Linux | 2026-12-24T1303 · QA-SET-03 2.1 | The Remove category dialog says a finished download's file "moves to the folder of the category it gets"; it stays, which P-52 rules is right, so the sentence is wrong | Lead B: `fix/remove-category-wording` |
| QA-DB3 | S3 | Linux (GNOME Wayland) | 2026-12-24T1245, T1249 · QA-SET-03 setup; not seen in T1303 · QA-SET-40 1.2 | `Ctrl+,` with Settings open behind the main window brought nothing forward after downloads were added in the main window; from an empty main window it does come forward | Unconfirmed: QA-SET-43 narrows it; Lead B told |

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

- Doc: FEATURES §F-7.3 Privacy controls (MVP, current) and §F-5.1 Welcome flow
  step 5: "Separate toggles for usage statistics and crash reports … Both off".
- Reproduce: fresh profile; start the app; read the engine's settings
  (`settings.get`) or open Settings → Privacy.
- Expected: `telemetry.usage` and `telemetry.crash_reports`, both off.
- Observed: neither key in `settings.get` (other defaults present:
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

### QA-DB3: an open Settings window is not brought forward

- Doc: P-52 (QA-QB4), to be FEATURES §F-5.1 Settings, Window: "opening it
  while it is open brings it to the front with focus, by the system's
  activation request where focus is guarded (Wayland's `xdg-activation`), and
  asks for attention if even that is refused."
- Observed (main 216b7b73, Ubuntu 26.04.1, GNOME on Wayland): with Settings
  open and the main window in front of it, `Ctrl+,` in the main window
  changes nothing on screen; Settings stays behind.
- Steps: `Ctrl+,`; click the main window so it covers Settings; `Ctrl+,`.
- Evidence: runs 2026-12-24T1245 and T1249 (both harness-blocked for this
  reason), `QA-SET-03/failure.frame.png`: two downloads had been added through
  the add dialog and both rows were selected.
- Not seen in run 2026-12-24T1303, QA-SET-40 check 1.2: from an empty main
  window Settings came forward with focus (`step1-settings-behind` and
  `step1-settings-raised` frames). Guest: libgtk-3-0t64 3.24.52, WebKitGTK
  2.52.6, gnome-shell 50.1. QA-SET-43 repeats the failing case; until it has
  run this is unconfirmed. Tray and menu triggers are not yet exercised.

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
- (QA B) A completed row shows a pause-shaped button at its right edge (runs
  2026-12-24T1245 to T1257, `failure.frame.png`); to be checked against
  FEATURES §F-5.1 Job list by a list scenario before it is reported.
- (from QA B) On GNOME Wayland, `Ctrl+,` does not bring an open Settings
  window to the front from behind the main window, and closing Settings
  with WebDriver's closeWindow leaves the app unable to open it again; a
  real `Alt+F4` closes it cleanly. Harness facts for now; to be scored
  against DESIGN or FEATURES by a Settings scenario before either is
  reported.
