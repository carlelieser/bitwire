# The welcome flow

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Preconditions: VM at
`qa-base` with the app installed and never started (no data folder), unless
the scenario says otherwise; Teardown: revert the VM to `qa-base`.
[QA-WEL-01](remove-and-first-run.md) covers **Skip setup** on step 1.

Built in part (#387, #427): FEATURES §F-5.1 Welcome flow says "steps 3
(Browser integration), 4 (Startup) and 5 (Privacy) are not built yet, and
until they are it shows without them." QA-WEL-10 to QA-WEL-13 are written for
the two built steps, and each scenario's "Not built" line names what it
leaves until those steps exist. QA-WEL-15 (the browser step) is NOT BUILT.

Documentation quoted by several scenarios, all from `FEATURES.md` §F-5.1
Welcome flow:

- W1 "Shown on first launch, before the main window's content. Every step has a default and a **Skip**. A step's choices apply when **Continue** (or **Done**, on the last step) is pressed; **Skip** leaves its settings as they were when the step opened, **Back** returns without applying them, and **Skip setup** skips every remaining step, so on a first run each keeps its default. Re-runnable from Settings → General."
- W2 "Run again, it starts from the current values and changes only what is changed in it. Run setup again opens the flow in the main window; Settings stays open behind it and shows what the flow saved. However a re-run ends, the main window returns to the view, selection, and search it had."
- W3 step table, row 1: "Product name, one-line description, **Get started**", default "—".
- W4 step table, row 2: "Folder picker; option to sort into category subfolders (F-3.3)", default "OS Downloads folder; sorting off".
- W5 Step texts: 1: "Welcome to Bitwire", "Downloads that resume, run on schedule, and keep going when the window is closed.", **Get started**, **Skip setup**. 2: "Where should downloads go?", with Settings → General's folder row and sorting switch. Buttons **Back**, **Skip**, **Skip setup**, **Continue**, and **Done** on the last step.
- W6 "Each step shows "Step {n} of {m}" under its title. {m} counts the steps that are built. Focus moves to the step's title when it opens"
- W7 "Only a refusal about the download folder shows under the folder field, never in the alert, and focus moves to the field: … it reads "Choose a folder that exists and that Bitwire can save to."; a path that is not full reads "Enter a full folder path."" and "**Continue** and **Done** wait while a field holds text that fails its check, or the folder the engine refused, with the field's message showing"
- W8 "Finishing the first run lands on the **All** view with its first-run empty state; finishing a re-run returns to the view the person was on."
- W9 Accept: "each step is completable by keyboard alone; choosing **Skip setup** on step 1 leaves every setting at the defaults above; the flow does not appear on the second launch."
- W10 "It shows on the first launch with a new data folder; a data folder in which a download was ever added, or that holds a setting the person changed, a queue they created, or an installed plugin, or that the browser extension has connected to, when this version first opens it, counts as set up." and "A step with nothing to offer is left out, as the browser step is when no browser's extension can be installed yet."
- W11 step table, row 3: "Detected browsers, each with an install link to its extension store page and a status (installed, not installed, needs repair); a browser is listed only when its extension can be installed (in its store, or from Bitwire)", default "Nothing installed".

## QA-WEL-10: Walk every built step and keep the defaults

- Journey: open Bitwire for the first time, read each step, change nothing, and finish.
- Criticality: C1. Tier: MVP.
- Documentation: W1, W3–W6, W8, W9; D1 `FEATURES.md` §F-5.1 Empty states, row "All (no jobs ever)": "No downloads yet".
- Steps:
  1. Start the app — wait: the flow's first step, bound 30 s.
     - Check 1.1 [W1, W5, W6]: "Welcome to Bitwire", the one-line description, "Step 1 of 2", **Get started** and **Skip setup**; no sidebar item or download row beside it; focus on the title.
  2. **Get started** — wait: the folder step, bound 10 s.
     - Check 2.1 [W4, W5, W6]: "Where should downloads go?", "Step 2 of 2", the folder `/home/qa/Downloads`, sorting off, and **Back**, **Skip setup**, **Skip** and **Done**.
  3. **Done** — wait: the flow gone and the window connected, bound 15 s; then the list's content, bound 10 s.
     - Check 3.1 [W8, D1]: the **All** view with "No downloads yet".
     - Check 3.2 [W1, W4]: `storage.default_dir` is `/home/qa/Downloads`, `storage.sort_by_category` is false, `welcome.version` is 1.
  4. Close the app, end the engine, start the app — wait: the main window, bound 30 s.
     - Check 4.1 [W9]: no welcome flow.
- Goal: every built step is reached and the person lands in the main window with the documented defaults.
- Not built: steps 3 to 5 and their defaults; the keyboard-alone variant [W9] is not yet a scenario.

## QA-WEL-11: Choose a folder and sorting in the flow, and folders it refuses

- Journey: set Bitwire up as wanted on the first launch.
- Criticality: C1. Tier: MVP.
- Documentation: W1, W4, W7, W8.
- Preconditions: as common, and a folder `/home/qa/Elsewhere` exists; `/home/qa/NoSuchFolder` does not.
- Steps:
  1. Start the app, **Get started** — wait: the folder step. Type `clips` over the folder (real keyboard) and leave the field with `Tab`.
     - Check 1.1 [W7]: "Enter a full folder path." under the field and **Done** is off.
     - Type `/home/qa/NoSuchFolder`; if **Done** is usable press it and wait 2 s.
     - Check 1.2 [W7]: "Choose a folder that exists and that Bitwire can save to." under the field, with the focus in the field when the engine refused it; the flow stays on the step; no alert about a refused save; `storage.default_dir` unchanged.
  2. Type `/home/qa/Elsewhere`, turn sorting on, **Done** — wait: as QA-WEL-10 step 3.
     - Check 2.1 [W1, W8]: the **All** view with "No downloads yet"; `storage.default_dir` is `/home/qa/Elsewhere` and `storage.sort_by_category` is true.
- Goal: what was chosen in the flow is what the app then stores, and a folder that cannot be used is said where the person is looking.
- Not built: Startup and Privacy choices. Not covered: the system folder dialog behind **Choose…**; a download landing in the chosen folder.

## QA-WEL-12: Back and Skip setup part-way through

- Journey: start the setup, type a folder, then give up.
- Criticality: C2. Tier: MVP.
- Documentation: W1, W8, W9.
- Preconditions: as QA-WEL-11.
- Steps:
  1. Start the app, **Get started**, type `/home/qa/Elsewhere`, **Back** — wait: step 1, bound 10 s.
     - Check 1.1 [W1]: step 1 shows and `storage.default_dir` is still `/home/qa/Downloads`.
  2. **Get started** (what the folder field then reads is recorded, not judged), type `/home/qa/Elsewhere`, **Skip setup** — wait: as QA-WEL-10 step 3.
     - Check 2.1 [W1, W8]: the **All** view with "No downloads yet"; `storage.default_dir` is `/home/qa/Downloads`, sorting false, `welcome.version` 1.
  3. Close the app, end the engine, start the app.
     - Check 3.1 [W9]: no welcome flow.
- Goal: leaving the flow keeps nothing that was not applied, and the flow does not come back.

## QA-WEL-13: Run setup again from Settings, and where the main window returns

- Journey: change the setup later without losing one's place.
- Criticality: C2. Tier: MVP. Added for #427.
- Documentation: W2, W8; D1 `FEATURES.md` §F-5.1 Settings, General table: "Run setup again | Button".
- Preconditions: as QA-WEL-11.
- Steps:
  1. Start the app, **Skip setup**. Add FX-SMALL and wait until it is complete. Choose **Completed** in the sidebar, type `small` in the search field, click the row. Open Settings (`Ctrl+,`) → General and press **Run setup again**.
     - Check 1.1 [W2, D1]: the main window shows the flow's first step and the Settings window is still open.
     - **Get started**.
     - Check 1.2 [W2]: the folder step shows `/home/qa/Downloads` and sorting off (the current values).
  2. Type `/home/qa/Elsewhere`, **Done** — wait: the flow gone, bound 15 s.
     - Check 2.1 [W2, W8]: the main window is on **Completed**, searching `small`, with small.bin selected; `storage.default_dir` is `/home/qa/Elsewhere`.
     - Check 2.2 [W2]: the Settings window, not reopened, shows `/home/qa/Elsewhere` in General (bound 5 s).
  3. **Run setup again**, then **Skip setup** on step 1.
     - Check 3.1 [W2]: the same view, search and selection; `storage.default_dir` still `/home/qa/Elsewhere`.
- Goal: a second pass starts from the current values, changes only what the person changes, and puts them back where they were.
- Not covered: **Run setup again** at Start failed ("Restart the engine first, then run setup again."), pressed before the main window knows whether a first run is due, and "Bitwire couldn't open setup: {reason}."; none has a way to be reached by hand yet.

## QA-WEL-14: A data folder that was already in use

- Journey: update Bitwire and carry on, without being greeted as new.
- Criticality: C1. Tier: MVP.
- Documentation: W10.
- Preconditions: VM at `qa-base` with a build of main from before the welcome flow (`a3b39064`) installed.
- Steps:
  1. With the old build: start the app, add FX-SMALL, let it complete, quit.
  2. Install the build under test over it; start the app — wait: main window content, bound 15 s.
     - Check 2.1 [W10]: no welcome flow; the completed download is in the list.
  3. Revert to `qa-base`; with the old build: start the app, change one setting (Settings → Downloads → **When a file already exists**), add nothing, quit.
  4. Install the build under test; start the app — wait: main window content, bound 15 s.
     - Check 4.1 [W10]: no welcome flow; the changed setting is kept.
  5. Revert to `qa-base`; with the old build: start the app, change nothing, quit. Install the build under test; start the app — wait: bound 15 s.
     - Check 5.1 [W10]: recorded only. The folder holds no downloads and no changed settings, so by W10's wording the flow shows; QA-D1's fix may treat a folder an older version made as set up. Sent to the product owner if the flow does not show (UNCLEAR until ruled).
- Goal: nobody who has used Bitwire is shown the welcome flow.

## QA-WEL-15: The browser step

- Journey: connect a browser during setup.
- Criticality: C2. Tier: MVP.
- Documentation: W10, W11.
- Preconditions: as common. A variant snapshot with a browser the build's table lists (once any extension can be installed).
- Steps:
  1. Without such a browser: walk the flow.
     - Check 1.1 [W10]: no browser step; the step after the folder step is Startup. No empty list and no store link is shown.
  2. With a listed browser detected: walk to the browser step.
     - Check 2.1 [W11]: the browser is listed with status "not installed" and an install link to its extension store page; a browser that is installed but not in the table is not listed.
     - Check 2.2 [W11]: the default is nothing installed: going on installs nothing (no native-host manifest written).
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
