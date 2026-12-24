# The welcome flow

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Preconditions: VM at
`qa-base` with the app installed and never started (no data folder), unless
the scenario says otherwise; Teardown: revert the VM to `qa-base`.
[QA-WEL-01](remove-and-first-run.md) covers **Skip setup** on step 1.

Not built: on main FEATURES §F-5.1 Welcome flow ends "This flow is not built
yet: until it is, the first launch opens on the main window." and
`docs/TODO.md` lists "Welcome flow (FEATURES F-5.1): not built". While that
sentence stands every check here is NOT BUILT, and each scenario's only scored
check is that the first launch opens on the main window (QA-WEL-01 checks 2.1
and 3.1 cover it).

Documentation quoted by several scenarios, all from `FEATURES.md` §F-5.1
Welcome flow:

- W1 "Shown on first launch, before the main window's content. Every step has a default and a **Skip**; **Skip setup** on any step applies the defaults for the remaining steps. Re-runnable from Settings → General."
- W2 "It shows on the first launch with a new data folder; a data folder that already holds downloads or changed settings when this version first opens it counts as set up. Run again, it starts from the current values and changes only what is changed in it. A step with nothing to offer is left out, as the browser step is when no browser's extension can be installed yet."
- W3 step table, row 1: "Product name, one-line description, **Get started**", default "—".
- W4 step table, row 2: "Folder picker; option to sort into category subfolders (F-3.3)", default "OS Downloads folder; sorting off".
- W5 step table, row 3: "Detected browsers, each with an install link to its extension store page and a status (installed, not installed, needs repair); a browser is listed only when its extension can be installed (in its store, or from Bitwire)", default "Nothing installed".
- W6 step table, row 4: "**Launch at login** toggle; explains that the engine keeps scheduled and active downloads running while the window is closed", default "Off".
- W7 step table, row 5: "**Keep crash reports** switch, with a plain description of what a report holds and that nothing is sent (F-7.3)", default "Off".
- W8 "Finishing lands on the **All** view with its first-run empty state."
- W9 Accept: "each step is completable by keyboard alone; choosing **Skip setup** on step 1 leaves every setting at the defaults above; the flow does not appear on the second launch."

## QA-WEL-10: Walk every step and keep the defaults

- Journey: open Bitwire for the first time, read each step, change nothing, and finish.
- Criticality: C1. Tier: MVP.
- Documentation: W1, W2, W3–W8, W9; D1 `FEATURES.md` §F-5.1 Empty states, row "All (no jobs ever)": "No downloads yet".
- Steps:
  1. Start the app — wait: step 1 is visible, bound 10 s.
     - Check 1.1 [W1, W3]: step 1 shows the product name, a one-line description, **Get started** and **Skip setup**; no job list, sidebar or status bar content is shown behind or beside it.
  2. Choose **Get started** — wait: the download folder step, bound 5 s.
     - Check 2.1 [W4]: a folder picker showing the OS Downloads folder, and the sort-into-category-subfolders option, off.
     - Check 2.2 [W1]: the step has a **Skip** and **Skip setup**.
  3. Go on with the step's default — wait: the next step, bound 5 s.
     - Check 3.1 [W2, W5]: in the VM no browser's extension can be installed, so the browser step is left out and the next step is Startup. (When the VM has a browser whose extension can be installed, QA-WEL-15 scores the step.)
     - Check 3.2 [W6]: **Launch at login**, off, with text saying the engine keeps scheduled and active downloads running while the window is closed.
  4. Go on with the default — wait: the privacy step, bound 5 s.
     - Check 4.1 [W7]: **Keep crash reports**, off, with a description of what a report holds and that nothing is sent.
  5. Finish — wait: main window content, bound 5 s.
     - Check 5.1 [W8, D1]: the **All** view is current, with "No downloads yet" and **Add download**.
     - Check 5.2 [W4, W6, W7]: `settings.get` has `storage.default_dir` the OS Downloads folder, `storage.sort_by_category` false, `telemetry.crash_reports` false; no login item for Bitwire exists (Linux: no Bitwire entry in `~/.config/autostart`).
     - Check 5.3 [W7; `FEATURES.md` §F-7.3 "Nothing is sent anywhere."]: the run's connection capture holds only connections to the fixture server's address, and none were needed, so none at all.
  6. Quit and start the app again — wait: main window, bound 10 s.
     - Check 6.1 [W9]: no welcome flow.
- Goal: every step is reached and the person lands in the main window with the documented defaults.
- Keyboard-alone variant [W9]: every step by `Tab`, `Shift+Tab`, `Space` and `Enter` alone; after each step's change of content, focus is on a control inside the new step (DESIGN focus rules), and the focused control is visible in the framebuffer.

## QA-WEL-11: Choose something on every step

- Journey: set Bitwire up as wanted on the first launch.
- Criticality: C1. Tier: MVP.
- Documentation: W1, W4, W6, W7, W8; D1 `FEATURES.md` §F-5.1 Settings, General table: "Download folder | Path, **Choose…** | OS Downloads folder | `storage.default_dir`", "Sort into category folders | Switch | Off | `storage.sort_by_category`", "Launch at login | Switch | Off | client"; D2 `FEATURES.md` §F-7.3: "**Crash reports** are an opt-in, off by default (`telemetry.crash_reports`)."
- Preconditions: as common, and a folder `/home/qa/Elsewhere` exists.
- Steps:
  1. Start the app, **Get started** — wait: the download folder step, bound 15 s.
  2. Set the folder to `/home/qa/Elsewhere` (the system folder dialog, or the path field if the step has one) and turn sorting on; go on — wait: the Startup step, bound 30 s.
     - Check 2.1 [W4]: the step shows `/home/qa/Elsewhere` before going on.
  3. Turn **Launch at login** on; go on — wait: the privacy step, bound 5 s.
  4. Turn **Keep crash reports** on; finish — wait: main window content, bound 5 s.
     - Check 4.1 [W8]: the **All** view with its first-run empty state.
     - Check 4.2 [W4, D1]: `storage.default_dir` is `/home/qa/Elsewhere` and `storage.sort_by_category` is true.
     - Check 4.3 [W6, D1]: a login item for Bitwire exists (Linux: an entry in `~/.config/autostart`).
     - Check 4.4 [W7, D2]: `telemetry.crash_reports` is true.
  5. Open Settings (`Ctrl+,`) → General — wait: the section, bound 5 s.
     - Check 5.1 [D1]: **Download folder** shows `/home/qa/Elsewhere`, **Sort into category folders** is on, **Launch at login** is on.
  6. Add FX-SMALL with the add dialog's defaults — wait: the job is Completed, bound 60 s.
     - Check 6.1 [W4]: the file is in `/home/qa/Elsewhere` or its category subfolder, with the fixture's SHA-256; nothing was written to `/home/qa/Downloads`.
- Goal: what was chosen in the flow is what the app then uses.
- Keyboard-alone variant: steps 2 to 4 by `Tab`, `Space`, `Enter`; the folder typed in the system dialog (`Ctrl+L`, path, `Enter`).

## QA-WEL-12: Skip setup part-way through

- Journey: start the setup, choose a folder, then give up on the rest.
- Criticality: C2. Tier: MVP.
- Documentation: W1, W4, W6, W7, W8.
- Preconditions: as QA-WEL-11.
- Steps:
  1. Start the app, **Get started**, set the folder to `/home/qa/Elsewhere`, go on — wait: the Startup step, bound 30 s.
  2. Turn **Launch at login** on, then choose **Skip setup** without going on — wait: main window content, bound 5 s.
     - Check 2.1 [W8]: the **All** view with its first-run empty state.
     - Check 2.2 [W1]: the finished step is kept: `storage.default_dir` is `/home/qa/Elsewhere`.
     - Check 2.3 [W1, W7]: the remaining steps took their defaults: `telemetry.crash_reports` is false.
     - Check 2.4 [W1]: whether the switch turned on in the step that was skipped from counts as chosen is not stated ("applies the defaults for the remaining steps"); recorded and sent to the product owner before it is scored (UNCLEAR until ruled).
  3. Quit and start the app again — wait: main window, bound 10 s.
     - Check 3.1 [W9]: no welcome flow.
  4. Repeat from `qa-base` using the step's own **Skip** on the folder step — wait: the Startup step, bound 5 s.
     - Check 4.1 [W1]: **Skip** goes to the next step and leaves `storage.default_dir` at the OS Downloads folder.
- Goal: skipping loses nothing already chosen and changes nothing not yet reached.

## QA-WEL-13: Run setup again from Settings

- Journey: change the setup later without starting over.
- Criticality: C2. Tier: MVP.
- Documentation: W1, W2; D1 `FEATURES.md` §F-5.1 Settings, General table: "Run setup again | Button | — | —".
- Preconditions: QA-WEL-11 finished (folder `/home/qa/Elsewhere`, sorting on, launch at login on, crash reports on), one completed download in the list.
- Steps:
  1. Settings → General → **Run setup again** — wait: the welcome flow, bound 5 s.
     - Check 1.1 [W1, D1]: the flow opens.
  2. Walk to the folder step.
     - Check 2.1 [W2]: it shows `/home/qa/Elsewhere` and sorting on, not the defaults.
  3. Go on to Startup and Privacy without changing them.
     - Check 3.1 [W2]: **Launch at login** is on and **Keep crash reports** is on.
  4. On the privacy step turn **Keep crash reports** off; finish — wait: main window content, bound 5 s.
     - Check 4.1 [W2]: `telemetry.crash_reports` is false; `storage.default_dir`, `storage.sort_by_category` and the login item are unchanged.
     - Check 4.2 [W2]: the completed download is still in the list.
  5. Run setup again and choose **Skip setup** on step 1 — wait: main window content, bound 5 s.
     - Check 5.1 [W2]: nothing changes: the four values are as after step 4. (W1's "applies the defaults for the remaining steps" read against W2's "changes only what is changed in it"; if the app resets them to the first-run defaults, the check is UNCLEAR and goes to the product owner.)
- Goal: a second pass starts from the current values and changes only what the person changes.

## QA-WEL-14: A data folder that was already in use

- Journey: update Bitwire and carry on, without being greeted as new.
- Criticality: C1. Tier: MVP.
- Documentation: W2.
- Preconditions: VM at `qa-base` with a build of main from before the welcome flow (`a3b39064`) installed.
- Steps:
  1. With the old build: start the app, add FX-SMALL, let it complete, quit.
  2. Install the build under test over it; start the app — wait: main window content, bound 15 s.
     - Check 2.1 [W2]: no welcome flow; the completed download is in the list.
  3. Revert to `qa-base`; with the old build: start the app, change one setting (Settings → Downloads → **When a file already exists**), add nothing, quit.
  4. Install the build under test; start the app — wait: main window content, bound 15 s.
     - Check 4.1 [W2]: no welcome flow; the changed setting is kept.
  5. Revert to `qa-base`; with the old build: start the app, change nothing, quit. Install the build under test; start the app — wait: bound 15 s.
     - Check 5.1 [W2]: recorded only. The folder holds no downloads and no changed settings, so by W2's wording the flow shows; QA-D1's fix may treat a folder an older version made as set up. Sent to the product owner if the flow does not show (UNCLEAR until ruled).
- Goal: nobody who has used Bitwire is shown the welcome flow.

## QA-WEL-15: The browser step

- Journey: connect a browser during setup.
- Criticality: C2. Tier: MVP.
- Documentation: W2, W5.
- Preconditions: as common. A variant snapshot with a browser the build's table lists (once any extension can be installed).
- Steps:
  1. Without such a browser: walk the flow.
     - Check 1.1 [W2]: no browser step; the step after the folder step is Startup. No empty list and no store link is shown.
  2. With a listed browser detected: walk to the browser step.
     - Check 2.1 [W5]: the browser is listed with status "not installed" and an install link to its extension store page; a browser that is installed but not in the table is not listed.
     - Check 2.2 [W5]: the default is nothing installed: going on installs nothing (no native-host manifest written).
- Goal: the step offers only what can be installed, and installs nothing unasked.
- Not built: check 2.1 and 2.2 wait on the browser extension (TODO "Capture scope for the browser extension … | Browser extension | Phase 3").

## QA-WEL-16: What counts as a data folder already set up (the engine's rule, through the CLI)

- Journey: update Bitwire and not be greeted as new in a folder already used; be greeted in one never used.
- Criticality: C2. Tier: MVP. Added 2026-12-24 with #244 (main 186f6bd0), the engine half of the flow; the flow's window is not built, so the rule is read through `bitwire config`.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Welcome flow: "It shows on the first launch with a new data folder"
  - D2 same: "a data folder in which a download was ever added, or that holds a setting the person changed, a queue they created, or an installed plugin, or that the browser extension has connected to, when this version first opens it, counts as set up."
  - D3 `ARCHITECTURE.md` §12.4: "`welcome.version` | `0` | The welcome flow last finished or skipped (F-5.1)"
  - D4 `ARCHITECTURE.md` §12.4: "It leaves `welcome.version` as it is too, so restoring every setting leaves the welcome flow finished; a reset that names it clears it."
- Preconditions (without `olderBuildDir` in the harness config every check is BLOCKED, with a reason that names the field): the build under test in the guest, and `bitwire` and `bitwired` of a build from before #244 copied beside it (the harness config's `olderBuildDir`; run T2100 used main ff4e8056). Each data folder is new, under `/tmp/qa-welcome`, given with `--data-dir`. After every command the engines in the guest are ended (`pkill -x bitwired`, wait until none runs), so each build opens the folder with its own engine.
- Steps:
  1. This build: `bitwire --data-dir fresh config get welcome.version`.
     - Check 1.1 [D1, D3]: prints `0`, exit 0.
  2. Earlier build: `bitwire --data-dir unused config get connections.per_job` (opens the folder, changes nothing). This build: `config get welcome.version`.
     - Check 2.1 [D1, D2, D3]: the earlier build's command exited 0 and printed `8` (so the folder was opened); this build prints `0`.
  3. Earlier build: `bitwire --data-dir changed config set connections.per_job 4`. This build: `config get welcome.version`.
     - Check 3.1 [D2, the changed setting only]: the earlier build's command exited 0; this build prints `1`.
  4. This build, same folder: `config reset`, then `config get welcome.version` and `config get connections.per_job`.
     - Check 4.1 [D4]: the reset exits 0; `1`, and `8` for the setting.
     `config reset welcome.version`, then `config get welcome.version`.
     - Check 4.2 [D4]: `0`.
- Goal: a folder in which a setting was changed is marked set up by the update, an unused one is not, and restoring settings does not bring the flow back.
- Not covered: a folder in which a download was added, a queue created, a plugin installed, or the extension connected. The earlier build's CLI has only `config`, and QA's reader of the engine is read-only, so those need the earlier build's window (a download, a queue) or are not built (plugins, the extension).
- Seen while building this scenario, outside its verdicts: QA-DB8 (carlelieser/bitwire#385), this build's CLI against a still-running engine of the earlier build.
