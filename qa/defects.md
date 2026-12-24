# QA defects and open questions

Each defect names the scored run that shows it, the check, the doc sentence it
violates, and its severity ([criteria](criteria.md)). Evidence lives in the run
folder under `qa-runs/` (outside git). Defects go to the Engineering Lead;
questions go to the product owner (behaviour) or the architect (mechanism) and
leave their check unscored until ruled.

## Defects

| Id | Severity | Platforms seen | Run · check | Summary | Status |
| --- | --- | --- | --- | --- | --- |
| QA-D1 | S2 | Linux | 2026-12-24T0558 · QA-WEL-01 1.1 | No welcome flow: the first launch opens straight on the main window | Closed: P-68 gives F-5.1 a status clause (#244); QA-WEL-01 1.1 and 3.1 score NOT BUILT |
| QA-D2 | S2 | Linux | 2026-12-24T0558 · QA-WEL-01 2.2 | The crash reports setting (`telemetry.crash_reports`) does not exist: absent from `settings.get`, and nowhere in the engine, desktop or UI code. Usage statistics are out of scope: F-7.3 says Bitwire collects none and shows no switch | PM: MVP feature to build |
| QA-D3 | S3 | Linux | 2026-12-24T0623 · QA-ADD-03 3.2 | With every row a skipped duplicate, **Download** is disabled with no line saying why | Issue #255 |
| QA-D4 | S2 | Linux | 2026-12-24T1131 · QA-CLI-01 2.1–5.2, 7.1 | The CLI has only `config`: `add`, `ls`, `pause`, `resume`, `rm` and `limit` are unknown subcommands | Closed: #225 merged the F-5.2 status clause; under P-42 its checks score NOT BUILT |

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

## Open questions

| Id | To | Run · check | Question | Status |
| --- | --- | --- | --- | --- |
| QA-Q1 | Product | 2026-12-24T0558 · QA-RTY-01 1.1 | With `retry.max_attempts` 2, FEATURES §F-2.3 says the source gets "at most" 3 requests. A segmented job had 8 connections failing at once; the server saw 9 requests after the failure began, while the engine logged exactly 2 job retries before Failed. Do the limit and the request count apply per job or per connection? | Ruled in P-32 |
| QA-Q2 | Product | 2026-12-24T0558 · QA-ADD-03 2.1 | The duplicate row reads "Already in downloads (completed)". FEATURES gives "Already in downloads ({state})" without saying how `{state}` is written: the sidebar's name ("Completed") or the lower-case word? | Ruled in P-32 |
| QA-Q3 | Product | 2026-12-24T0558 · QA-ADD-03 step 3 | With every row set to **Skip**, **Download** is disabled, so the dialog can only be closed. The docs are silent; is that the intended behaviour? (Scored as Esc for now.) | Ruled in P-32 |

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
- (from QA B) Settings windows on GNOME Wayland: product ruled both in
  P-52; `Ctrl+,` not raising an open Settings window is defect QA-DB3 (QA
  B's list). A WebDriver closeWindow on Settings is not used by the
  harness; real `Alt+F4` closes it.
