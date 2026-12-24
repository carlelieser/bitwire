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
