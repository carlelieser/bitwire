# QA defects and open questions

Each defect names the scored run that shows it, the check, the doc sentence it
violates, and its severity ([criteria](criteria.md)). Evidence lives in the run
folder under `qa-runs/` (outside git). Defects go to the Engineering Lead;
questions go to the product owner (behaviour) or the architect (mechanism) and
leave their check unscored until ruled.

## Defects

| Id | Severity | Platforms seen | Run · check | Summary | Status |
| --- | --- | --- | --- | --- | --- |
| QA-D1 | S2 | Linux | 2026-12-24T0558 · QA-WEL-01 1.1 | No welcome flow: the first launch opens straight on the main window | Sent to lead |
| QA-D2 | S2 | Linux | 2026-12-24T0558 · QA-WEL-01 2.2 | Privacy settings (usage statistics, crash reports) do not exist: absent from `settings.get`, and nowhere in the engine, desktop or UI code | Sent to lead |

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

## Open questions

| Id | To | Run · check | Question | Status |
| --- | --- | --- | --- | --- |
| QA-Q1 | Product | 2026-12-24T0558 · QA-RTY-01 1.1 | With `retry.max_attempts` 2, FEATURES §F-2.3 says the source gets "at most" 3 requests. A segmented job had 8 connections failing at once; the server saw 9 requests after the failure began, while the engine logged exactly 2 job retries before Failed. Do the limit and the request count apply per job or per connection? | Asked |
| QA-Q2 | Product | 2026-12-24T0558 · QA-ADD-03 2.1 | The duplicate row reads "Already in downloads (completed)". FEATURES gives "Already in downloads ({state})" without saying how `{state}` is written: the sidebar's name ("Completed") or the lower-case word? | Asked |
| QA-Q3 | Product | 2026-12-24T0558 · QA-ADD-03 step 3 | With every row set to **Skip**, **Download** is disabled, so the dialog can only be closed. The docs are silent; is that the intended behaviour? (Scored as Esc for now.) | Asked |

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
