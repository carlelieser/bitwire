# The desktop app as a whole, its messages, and the adapter list

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Tier MVP; Preconditions
as in [add.md](add.md); Teardown: revert the VM to `qa-base`.

## QA-APP-01: Themes, density, and the window that comes back as it was left

- Journey: make the window look the way I like and find it that way tomorrow.
- Criticality: C2.
- Documentation (all `FEATURES.md` §F-5.1):
  - D1 "Light/dark/system themes; compact and comfortable densities. Defaults: system theme, comfortable density."
  - D2 "First window is 1200 × 780 pt, centered on the primary display; minimum 880 × 560 pt. Size, position, pane widths, and column layout persist across launches."
  - D3 Settings, **Appearance** (client): "Theme | Segmented: System, Light, Dark | System"; "Density | Segmented: Comfortable, Compact | Comfortable"
- Fixtures: FX-SMALL, FX-CD, completed, so the list has rows.
- Steps:
  1. Fresh profile; start the app with the guest's desktop on its light style — wait: main window, bound 30 s.
     - Check 1.1 [D1]: the window is light (framebuffer; the page's computed background), density comfortable (row height recorded).
  2. Switch the guest's desktop to dark (`gsettings … color-scheme prefer-dark`, the system's own setting) — wait: the window is dark, bound 5 s.
     - Check 2.1 [D1]: the System theme follows the system without a restart.
  3. Settings → Appearance → Theme → Light — wait: the main window is light, bound 2 s.
     - Check 3.1 [D1, D3]: both windows are light while the system is dark.
  4. Density → Compact — wait: the list's row height changes, bound 2 s.
     - Check 4.1 [D1, D3]: rows are shorter than in step 1 (heights recorded, light and dark captures).
  5. Close Settings. Un-maximize the window if the desktop maximized it; resize it to 1000 × 640 and move it to (100, 80) with the window manager's keyboard move and resize; open the detail pane on a row and hide the Size column (the column menu) — wait: each change shown, bound 5 s each.
  6. Quit (tray → Quit, or `Ctrl+Q`) and start the app again — wait: main window, bound 30 s.
     - Check 6.1 [D2]: the window is 1000 × 640 at (100, 80) (WebDriver window rect and the framebuffer).
     - Check 6.2 [D2]: the Size column is still hidden and the detail pane's width is as left.
     - Check 6.3 [D1]: theme Light and density Compact are kept.
  7. Resize toward 600 × 400.
     - Check 7.1 [D2]: the window stops at 880 × 560.
  - Check 1.2 [D2]: the first window's size, 1200 × 780 centered, is BLOCKED in the Linux VM (1440 × 900: GNOME maximizes a window that large), as in QA-WEL-01.
- Goal: appearance choices apply at once and the window's layout survives a restart.

## QA-APP-02: The documented shortcuts

- Journey: drive the main window from the keyboard.
- Criticality: C1 (keyboard access to F-3.2's actions).
- Documentation: D1 `FEATURES.md` §F-5.1: "Keyboard: `⌘/Ctrl+N` add, `Space` pause/resume, `Delete` remove, `⌘/Ctrl+F` search, `⌘/Ctrl+K` command palette."; D2 same, Accept: "every action in F-3.2 is reachable by keyboard alone"; D3 Settings, Window: "opened by `⌘,` / `Ctrl+,`".
- Fixtures: FX-LARGE (downloading), FX-SMALL (completed).
- Steps: each key is pressed on the real keyboard with the focus where the step says, and nothing is clicked after step 1.
  1. Click the main window's title bar once (OS focus). `Ctrl+N` — wait: the add dialog, bound 5 s; `Esc`.
     - Check 1.1 [D1]: the add dialog opens with its links field focused, and `Esc` closes it.
  2. `Tab` to the list; arrow to `large.bin`; `Space` — wait: Paused, bound 5 s; `Space` — wait: Downloading, bound 10 s.
     - Check 2.1 [D1]: `Space` pauses, then resumes, the selected download.
  3. `Ctrl+F` — wait: the search field focused, bound 2 s.
     - Check 3.1 [D1]: focus is in the search field.
  4. `Ctrl+K` — wait: the palette, bound 2 s; `Esc`.
     - Check 4.1 [D1]: the palette opens.
  5. `Ctrl+,` — wait: the settings window, bound 10 s.
     - Check 5.1 [D3]: the settings window opens.
  6. Back in the main window, arrow to `small.bin`; `Delete` — wait: the row is gone or a confirmation shows, bound 5 s.
     - Check 6.1 [D1]: `Delete` removes the completed download as QA-REM-01 documents (no question for a finished job whose file is kept; Undo offered).
  7. With `large.bin` selected, open its context menu from the keyboard (`Shift+F10`, the focus confirmed on the row first) and read it.
     - Check 7.1 [D2]: every F-3.2 action offered for a running job is in the menu and can be chosen with arrows and `Enter` (the list recorded against F-3.2's table).
- Goal: the five shortcuts do what the documentation says.

## QA-FBK-01: Messages appear where the documentation puts them

- Journey: understand what went wrong, or what just happened, from where the app says it.
- Criticality: C2.
- Documentation (all `FEATURES.md` §F-5.1 Feedback components):
  - D1 Field message: "Directly under one input, 12 pt, severity color"; "`aria-describedby` on the field; errors set `aria-invalid` and are `role="alert"`"
  - D2 Inline alert: "Full-width box inside the surface it concerns: icon, text, at most one action; never overlays content"; "`role="alert"` for errors, `role="status"` for warnings and info"
  - D3 Toast: "Bottom-center of the main window; at most 3 stacked"; "5 s, paused while hovered or focused; at most one action"; "`role="status"`"
  - D4 Row status: "Status column of a list row and a second line under the row's name"; "Part of the row's accessible name"
  - D5 "A surface's own content never reports through a toast or OS notification."
  - D6 "Modal alert dialogs are reserved for destructive confirmations (Cancel, Remove with the delete-file question, F-3.2)."
- Fixtures: FX-SMALL, FX-404, FX-LARGE.
- Steps:
  1. Settings → Connections → Per download: `99`, `Enter` — wait: a message under the field, bound 2 s.
     - Check 1.1 [D1]: the message is directly under the field, in 12 px type and the danger colour (light and dark); the field has `aria-invalid="true"` and `aria-describedby` naming the message, which has `role="alert"`.
  2. Add dialog: enter the FX-404 link — wait: the row's probe result, bound 15 s.
     - Check 2.1 [D5]: the failure is said inside the dialog (its row), and no toast appears.
  3. Download FX-404 anyway if the dialog allows, or add FX-500 — wait: Failed, bound 60 s.
     - Check 3.1 [D4]: the row's Status column and a second line under its name say why; the row's accessible name includes it.
  4. Remove a completed FX-SMALL with `Delete` — wait: a toast, bound 3 s.
     - Check 4.1 [D3]: one toast, bottom-centre of the main window (its box against the window's, framebuffer), `role="status"`, with at most one action (**Undo**).
     - Check 4.2 [D3]: left alone it is gone between 5 s and 6 s after it appeared; with the pointer resting on it, it is still there after 8 s and goes within 6 s of the pointer leaving.
  5. Complete and remove four more downloads quickly (four `Delete` presses within 2 s).
     - Check 5.1 [D3]: never more than 3 toasts are shown at once (sampled every 100 ms for 3 s).
  6. Stop the engine and hold it down (as QA-SET-42) — wait: the banner, bound 15 s.
     - Check 6.1 [D2]: the banner is a full-width box above the job list that pushes the list down and covers none of it, with an icon, text and at most one action; its role is `status` or `alert` as its severity gives.
  7. Review every dialog met in steps 1–6.
     - Check 7.1 [D6]: no modal alert dialog appeared except a destructive confirmation.
- Goal: each kind of message appears in its documented place and form.

## QA-ADP-01: Adapters are not shown as such

- Journey: look for the engine's inner parts in Settings and find none.
- Criticality: C3.
- Documentation: D1 `FEATURES.md` §F-6.1: "All built-in protocols, storage, and post-steps are adapters behind core ports. The person never meets adapters as such: they see the protocols of F-2, and a plugin's adapters under that plugin in Settings → Plugins (F-6.2)."; D2 same, Accept: "`xtask check-layers` passes; every built-in adapter passes its port's contract suite." (a build check, not observable in the window: not scored by QA).
- Changed 2026-12-24: D1 used to say adapters were "Visible to users only as a list under Settings → Advanced → Adapters", and the checks looked for that list. P-51 (QA-QB3) dropped the list and #232 rewrote the sentence; the checks follow it. The plugin half of D1 is scored with Settings → Plugins (QA-SET-30) when that section is built.
- Steps:
  1. Settings → Advanced — wait: the section, bound 5 s.
     - Check 1.1 [D1]: no list of adapters is shown.
     - Check 1.2 [D1]: the settings search for "adapter" finds no section.
- Goal: nothing in Settings names an adapter.

## QA-APP-10: Opening Bitwire again brings its window forward

- Journey: Bitwire is running behind another app; open it again and get its window, or at least a call for attention.
- Platform: Linux (GNOME on Wayland). Criticality C2. Added 2026-12-24 for #251 (branch head 64e8aca0, not on `main` yet).
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Settings, Window (#251): "opening it while it is open brings it to the front with focus, by the system's activation request where focus is guarded (Wayland's `xdg-activation`), and asks for attention if even that is refused. The same holds for the main window and the standalone add window."
  - D2 `ARCHITECTURE.md` §10.1 (#251): "A second start reads `XDG_ACTIVATION_TOKEN`, else `DESKTOP_STARTUP_ID`, once."
  - D3 same: "A request from outside the app with no token (the tray, …; a notification; a start without one) also sets the window's urgency hint, which the window's gaining focus clears."
  - D4 same: "Each attempt writes one line to the shell's stderr, `bitwire: debug window.raise` followed by `window` …, `trigger` …, `token` (whether one came, never its value), `active` …, `urgency_hint` and `transient_for` …, and `outcome`"
  - D5 P-67: starting Bitwire again (launcher, terminal, or `--open`), the tray and a notification click each bring the window to the front, or ask for attention where the desktop gives no token, and both pass.
- Setup the guest needs, which a package would bring: two launcher entries QA writes, "Bitwire QA" without `StartupNotify` and "Bitwire QN" with `StartupNotify=true`, both running a start script that notes whether each token variable is set (never its value) and then becomes the app.
- Before each trigger: a new Files window is opened and the main window has been without the keyboard focus for 2 s; the raise line must read `active=main:false`, or the check proves nothing.
- Steps and checks (wait after each trigger: the main window has the keyboard focus, bound 5 s):
  1. `bitwire-desktop` started again from a shell (SSH, no token). Check 1.1 [D1, D3, D4, D5]: in front, or the line reads `token=false outcome=ok` and GNOME's notice shows in the picture; `trigger=second_instance`.
  2. The same with `--open <FX-SMALL's link>`. Check 2.1: as 1.1.
  3. Super, the entry's name, Enter, for "Bitwire QA". Check 3.1 [D1, D2, D4, D5]: if the launcher set a token variable, in front and `token=true`; if not, as 1.1.
     The same for "Bitwire QN". Check 3.2: as 3.1.
  4. The tray menu's **Open Bitwire**, sent as the menu's "clicked" message. Check 4.1: as 1.1 with `trigger=tray`.
- The notice ("… is ready") is read from the framebuffer picture by the person scoring; the harness cannot read GNOME Shell's window list.
- Not covered: a notification click; KDE; X11.

## QA-APP-11: Started from the launcher, a second start hands its activation token on

- Platform: Linux (GNOME on Wayland). Criticality C3. Added 2026-12-24 for #251. Not under WebDriver: the app is started by the launcher itself.
- Documentation: D1, D2 of QA-APP-10; D6 `ARCHITECTURE.md` §10.1 (#251): "From outside, on Linux, it calls GTK's `present` on the window, after `set_startup_id` with the activation token of the input that asked when there is one; GTK turns that into an `xdg-activation` request on Wayland".
- Setup: a launcher entry "Bitwire QT" with `StartupNotify=true` whose start script runs the app with `WAYLAND_DEBUG=1` and its stderr in a file.
- Steps:
  1. Start it from the launcher — wait: the engine process runs, bound 60 s.
     - Check 1.1 [D2]: the engine process's environment (`/proc/<pid>/environ`) holds neither `XDG_ACTIVATION_TOKEN` nor `DESKTOP_STARTUP_ID`. The shell's own environment is reported too.
  2. Open a Files window; start the entry again — wait: a new `window.raise` line, bound 10 s.
     - Check 2.1 [D1, D6]: the line reads `trigger=second_instance token=true`, and the protocol trace holds a new `xdg_activation_v1 … activate` request. Token values are cut from the report.

## QA-APP-12: A link or file handed to a second start reaches the add dialog

- Platform: Linux. Criticality C2. Added 2026-12-24. Evidence for issue #286; to be rewritten through **Open with** when P-70's feature is built (a bare program argument is not a documented case).
- Documentation: P-70 (to be FEATURES §F-1.3): "Opening a link, a text file of links, or a file an installed adapter accepts with Bitwire, from the file manager's **Open with** or a double-click where Bitwire is that type's app, acts as a drop on the Dock icon on every system … the add dialog opens where F-5.1 says, and an open window comes to the front."
- Setup: the app running with its main window open; a 2 KiB file `/home/qa/qa-notes.bin`.
- Steps: for each of a link (FX-SMALL) and the file, with Bitwire behind a new Files window and with Bitwire in front, start `bitwire-desktop <argument>` from a shell in the desktop session — wait: a web view shows the argument's name, bound 10 s.
  - Checks 1.1, 1.2 (link, behind and in front), 2.1, 2.2 (file): the add dialog holding it is shown. Each records every web view's title, dialog count and text, the second start's exit status, the fixture server's request count, and the `window.raise` lines.
- Goal: every case shows the dialog.

## QA-APP-13: A first start with a link opens the add dialog

- Platform: Linux. Criticality C2. Added 2026-12-24. Evidence for issue #286, as QA-APP-12. Not under WebDriver.
- Steps: with Bitwire not running, start `bitwire-desktop <FX-SMALL link>` from a shell — wait: the fixture server sees the link, bound 30 s, then 3 s.
  - Check 1.1: the server saw the link probed; the add dialog is read from the framebuffer picture.

## QA-APP-14: Clicking a notification brings Bitwire forward

- Platform: Linux (GNOME on Wayland). Criticality C3. Added 2026-12-24 for #251.
- Documentation: P-67 (FEATURES §F-5.1 Settings, Window, with #251): an open window comes to the front "starting Bitwire again (from the app launcher or a terminal), from the tray, or by clicking a Bitwire notification", or asks for attention where the desktop gives no token.
- Steps:
  1. Add FX-LARGE through the add dialog; open a Files window — wait: the main window loses the focus, bound 20 s; then the download completes, bound 120 s. Picture the screen (the banner).
  2. Click the banner's body with the real pointer (752, 92). Picture the screen 1 s and 2.5 s later — wait: the main window has the focus, bound 5 s.
     - Check 1.1: a `window.raise` line with `trigger=notification` is written, and the main window took the focus or the line's outcome is `ok`. GNOME's notice `"Bitwire" is ready` is read from the two pictures; the harness cannot read it itself.

## QA-APP-15: Repeated starts with no token each ask for attention

- Platform: Linux (GNOME on Wayland). Criticality C3. Added 2026-12-24 for #251's fix round.
- Documentation: P-67, as QA-APP-14.
- Steps: with Files in front, start `bitwire-desktop` from a shell three times, 8 s apart; picture the screen 1.5 s after each.
  - Check 1.1: each start writes a line with `token=false` and `outcome=ok`. Whether the notice shows each time is read from the pictures.

## QA-APP-16: Programs the shell starts do not inherit its activation token

- Platform: Linux. Criticality C3. Added 2026-12-24 for #251's fix round.
- Documentation: `ARCHITECTURE.md` §10.1 (#251): the token is read once; Lead B, 2026-12-24: "the token is gone from the engine child's environment and from a browser opened from the app".
- Setup: the harness writes `XDG_ACTIVATION_TOKEN` and `DESKTOP_STARTUP_ID` with a made-up value into `/tmp/qa-app-env` before the first launch, so the shell starts holding both (GNOME did not issue them).
- Steps:
  1. Launch — wait: the engine runs, bound 60 s.
     - Check 1.1: the engine's `/proc/<pid>/environ` holds neither variable.
  2. Add FX-CD, wait for it to complete (bound 60 s), click its row, press Enter; wait 8 s.
     - Check 2.1: at least one new program started, and none holds either variable. Each one's parent chain is recorded, since a program started through a portal is not the shell's child.
- Stated gaps: Reveal, the settings-file and data-folder openers, a web link, the notification-settings link, an .html file to a browser.

## QA-APP-17, QA-APP-18 and QA-APP-19: Which second start loses its token

- Platform: Linux (GNOME on Wayland). Criticality C3. Added 2026-12-24 for #251's fix round (QA-APP-11 2.1 failed on 6259e92e). Not under WebDriver.
- Documentation: D6 of QA-APP-11.
- Setup: launcher entries with `StartupNotify=true` and no protocol trace: "Bitwire QU" (a space in its name) and "BitwireQV" (none). The start script notes, for each start, whether each token variable is set, its length, and the hex of any byte outside 0x21–0x7E (never the token); each process's stderr goes to its own file, and a watcher notes how long each process lived.
- Steps: QA-APP-17 starts the first instance from "Bitwire QU"; QA-APP-18 from a shell with neither variable; QA-APP-19 from "BitwireQV". Then each: open a Files window, start the entry from the launcher — wait: a new `window.raise` line, bound 10 s; 10 s later read every process's stderr.
  - Check 1.1 (each): the line reads `trigger=second_instance token=true`.
- Found on 6259e92e: once GNOME has matched the running window to the entry, a second start's token carries the entry's name; with a space in it (QA-APP-17) the app logs `token=false`.

## QA-APP-20: A token's shape, and which process refuses it

- Platform: Linux (GNOME on Wayland). Criticality C3. Added 2026-12-24 for #251 (A-114); checks 1.1 and 1.4 follow #251's fourth round, where a start reads its own variable. Applies from the build that includes #251; on an earlier build its verdict is NOT BUILT, not FAIL.
- Documentation: A-114 (`ARCHITECTURE.md` §10.1): an activation token is opaque, 1 to 1,024 bytes of UTF-8 with no control characters. "Only the process that refused a token says `rejected`. A start whose own variable holds a refused token writes `bitwire: debug window.start token=rejected` to stderr before it hands over … It hands nothing over, so the running instance's line for it says `token=false`". The running instance's line says `rejected` "when the arguments carried one that this process refused". A variable set but empty means none given: `token=false`.
- Setup: the app running under WebDriver, Files in front. The tokens are made up by the harness, not issued by GNOME, so the window is not expected to come forward; only the lines are judged. Each second start's own stderr is kept in a file of its own.
- Steps: start `bitwire-desktop` from a shell four times: with `XDG_ACTIVATION_TOKEN` holding a tab; holding a space and "é"; set and empty; then with neither variable and a typed `--activation-token=` argument holding a tab — wait: a new `window.raise` line from the running app, bound 10 s each; then read the second start's stderr.
  - Check 1.1 (a tab in the variable): the running app's line reads `token=false`, and the second start's stderr holds `bitwire: debug window.start token=rejected`.
  - Check 1.2 (a space and "é"): `token=true`; the second start writes no `window.start` line.
  - Check 1.3 (empty): `token=false`; no `window.start` line.
  - Check 1.4 (a tab in a typed argument): the running app's line reads `token=rejected`; no `window.start` line.
- Stated gaps: a token over 1,024 bytes; bytes that are not UTF-8.

## QA-APP-21: A first start from the launcher comes in front and takes the keyboard

- Platform: Linux (GNOME on Wayland). Criticality C3. Added 2026-12-24 for #251's fourth round, in which the start takes both token variables out of its environment before GTK starts. Not under WebDriver. Applies from the build that includes #251.
- Documentation:
  - D1: `ARCHITECTURE.md` §10.1: "On Linux the first statement of `run` … reads `XDG_ACTIVATION_TOKEN`, else `DESKTOP_STARTUP_ID`, and removes each that is set … GTK 3.24 … copies `DESKTOP_STARTUP_ID` in the library constructor … so the copy goes with the window's first map"; "Linux debug builds assert `/proc/self/task` has one entry".
  - D2: `FEATURES.md` §F-5.1 *Settings*, Window: "brings it to the front with focus … The same holds for the main window".
- Setup: a launcher entry "Bitwire QW" with `StartupNotify=true`, started through the start script of QA-APP-17, which notes whether each token variable is set (never its value) and keeps the process's stderr. No Bitwire process runs.
- Steps:
  1. Open a Files window; 5 s later start "Bitwire QW" from GNOME's launcher (Super, its name, Enter) — wait: the engine runs, bound 60 s; then 10 s.
     - Check 1.1 [D1]: a `bitwire-desktop` process runs, and its stderr holds no panic and no `window.start` line. On a debug build this is the one-thread assertion passing in the real start.
  2. With nothing clicked, press Ctrl+, once — wait: one more WebKit web process, bound 10 s.
     - Check 1.2 [D2]: the key reaches Bitwire, which opens Settings: it has one more web process than before the press (one for each window; a launcher-started app is not under WebDriver, so the window is not read directly). The pictures show Bitwire in front of Files after step 1, and Settings after step 2.
- Stated gaps: a start while the person types in another window (GNOME's focus-stealing guard); KDE; X11; a `.desktop` file installed by a package.

## QA-APP-22: The Start failed screen for three causes, in English

- Platform: Linux. Criticality C2. Added 2026-12-25 for #391, which moved the screen's text to the string catalogue. Under WebDriver, on the real engine: each cause is made in the data or config folder, never by a stand-in engine.
- Documentation:
  - D1: `FEATURES.md` §F-5.1 *Engine connection*: "Start failed | Full-window error: cause in one sentence …, **Restart engine**, **View log**, **Save diagnostics…** … and the cause's action below"; "until it is, the Start failed screen has neither **Save diagnostics…** nor **Report a problem**".
  - D2: the same section: "Invalid configuration | **Start with default settings**: renames `config.toml` to `config.toml.broken-{date}` and starts; then a toast "Started with default settings. Your previous settings were saved as {file}." with **Reveal**".
  - D3: the same section: "Database newer than this engine | Message "This version is older than your data. Update Bitwire." with **Check for updates**; no restart offered"; "the message is the heading … **Check for updates** shows its result under the message as **Check now** does".
  - D4: #391 (Lead B): nothing a person sees differs in English, `<html lang>` is `en`, and a release build never shows a message id.
- Setup: start the app once so the data folder exists, then end the window and the engine (`pkill -x bitwired` in the guest; the window leaves the engine running). Before each later step the same.
- Steps:
  1. Write `config.toml` in the config folder with `connections.per_job = 99`; start the app — wait: the Start failed screen, bound 60 s.
     - Check 1.1 [D1, D2, D4]: the heading is "Bitwire couldn't start the engine.", the cause starts "Your settings are invalid:", the buttons are exactly **Restart engine** and **Start with default settings**, `<html lang>` is `en`, and no message id shows.
     - Click **Start with default settings** — wait: a toast, bound 30 s; the main window connected, bound 30 s.
     - Check 1.2 [D2]: the toast starts "Started with default settings. Your previous settings were saved as config.toml.broken-" and has **Reveal**; the config folder holds that file and no `config.toml`. The catalogue puts invisible direction marks (U+2068, U+2069) around the file name; they are counted in the report and left out of the comparison.
  2. Add a row for one schema version more to the database's `refinery_schema_history`; start the app — wait: the screen, bound 60 s.
     - Check 2.1 [D3, D4]: the heading is "This version is older than your data. Update Bitwire.", the only button is **Check for updates**, and no message id shows.
     - Check 2.2 [D3]: **Check for updates** is off, or clicking it shows a result under the message within 8 s. On a build that gets no updates it is off, with "This build doesn't get updates.", as Settings → General's **Check now** is.
     - Remove the row.
  3. Set the database file's permissions to 000; start the app — wait: the screen, bound 60 s.
     - Check 3.1 [D1, D4]: the heading is "Bitwire couldn't start the engine.", a cause is shown, the only button is **Restart engine**, and no message id shows.
     - Set the permissions back to 600 and click **Restart engine** — wait: the main window connected, bound 30 s.
     - Check 3.2 [D1]: it connects.
- Stated gaps: **View log** (D1 names it; the screen has none and FEATURES does not say it is unbuilt: see the report); a found update and **Restart to update**; **Restore backup**, the managed policy, **Reveal data folder**, **Reinstall Bitwire**; three failed restarts in a row; the pseudo locales, which only a dev build has; macOS and Windows.

